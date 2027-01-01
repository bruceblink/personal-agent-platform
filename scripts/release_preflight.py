"""Read-only release preflight. This script never publishes or signs anything."""
import argparse
import json
import re
import subprocess
import sys
import tomllib
from datetime import date
from pathlib import Path


class GateError(Exception):
    pass


def require(condition, message):
    if not condition:
        raise GateError(message)


def version_ok(version):
    if not isinstance(version, str):
        return False
    m = re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?", version)
    return bool(m and all(not (p.isdigit() and len(p) > 1 and p[0] == "0")
                          for p in (m[4] or "").split(".")))


MEMBERS = {
    "apps/cli": "pap-cli",
    "crates/pap-domain": "pap-domain",
    "crates/pap-runtime": "pap-runtime",
    "crates/pap-storage": "pap-storage",
}
SHARED = {"pap-domain", "pap-runtime", "pap-storage"}
DESKTOP = SHARED | {"pap-desktop"}
RUNE = SHARED | {"pap-rune-du0"}


def check_versions(root, requested=None):
    def load(path):
        return tomllib.loads((root / path).read_text(encoding="utf-8"))

    workspace = load("Cargo.toml")["workspace"]
    version = workspace["package"]["version"]
    require(version_ok(version), "invalid SemVer; build metadata unsupported")
    require(requested is None or requested == version, "requested version differs from root")
    require(set(workspace["members"]) == set(MEMBERS), "workspace membership changed; review gate")
    for path, name in MEMBERS.items():
        package = load(path + "/Cargo.toml")["package"]
        require(package["name"] == name and package["version"] == {"workspace": True},
                f"{path}: package must inherit workspace version")
    desktop = load("apps/desktop/Cargo.toml")["package"]
    require(desktop["name"] == "pap-desktop" and desktop["version"] == version,
            "desktop package version differs")
    rune = load("apps/desktop/rune-du0/Cargo.toml")["package"]
    require(rune["name"] == "pap-rune-du0" and rune["version"] == version,
            "Rune candidate package version differs")
    for path, expected in (("Cargo.lock", set(MEMBERS.values())),
                           ("apps/desktop/Cargo.lock", DESKTOP),
                           ("apps/desktop/rune-du0/Cargo.lock", RUNE)):
        entries = [p for p in load(path)["package"] if p["name"].startswith("pap-")]
        require(len(entries) == len(expected) and {p["name"] for p in entries} == expected,
                f"{path}: package set changed; review gate")
        for p in entries:
            require(p["version"] == version and "source" not in p,
                    f"{path}: unexpected version or source for {p['name']}")
    markers = {
        "README.md": r"工程版本为 \x60([^\x60\n]+)\x60",
        "CHANGELOG.md": r"当前 Cargo 工程版本：([^。\n]+)。",
        "docs/DEPLOYMENT.md": r"工程版本 ([^；\n]+)；",
        "docs/RELEASE.md": r"现行工程版本为 ([^，\n]+)，",
    }
    for path, pattern in markers.items():
        matches = re.findall(pattern, (root / path).read_text(encoding="utf-8"))
        require(matches == [version], f"{path}: missing, duplicate or mismatched version marker")
    return version


def check_candidate(root, version):
    changelog = (root / "CHANGELOG.md").read_text(encoding="utf-8")
    require(len(re.findall(r"^## Unreleased[ \t]*$", changelog, re.M)) == 1,
            "CHANGELOG must retain exactly one Unreleased heading")
    headings = re.findall(r"^## \[" + re.escape(version) + r"\] - (\d{4}-\d{2}-\d{2}) \(待发布\)[ \t]*$",
                          changelog, re.M)
    require(len(headings) == 1, "missing or duplicate dated release candidate heading")
    try:
        date.fromisoformat(headings[0])
    except ValueError as exc:
        raise GateError("invalid candidate date") from exc


RUST_BASE = {"Fetch locked dependencies", "Clippy", "Test"}
RUST_JOBS = {f"Rust checks ({os})": set(RUST_BASE)
             for os in ("ubuntu-latest", "macos-latest", "windows-latest")}
RUST_JOBS["Rust checks (ubuntu-latest)"].update({
    "Formatting", "Check protocol fixture syntax", "Test mount acceptance parser",
    "Verify fixed synthetic entry without privileges",
})
RUST_JOBS["Pinned Codex protocol / synthetic local model"] = {
    "Download and verify pinned official release", "Run isolated protocol acceptance",
    "Upload synthetic protocol evidence",
}
RUST_JOBS["Pinned package / trusted App Server launch acceptance"] = {
    "Build reviewed probe without privileges", "Download and independently verify pinned archive",
    "Verify actual isolated read-only non-executable mount",
    "Verify actual private supervisor and direct-child namespace identities",
    "Verify actual isolated filesystem root and work directory",
    "Verify fixed frozen package inside private root",
    "Verify actual private loopback-only network topology",
    "Verify actual fixed synthetic executable entry",
}
DESKTOP_BASE = {"Fetch locked dependencies", "Clippy", "Test", "Build native application"}
DESKTOP_JOBS = {f"Desktop checks ({os})": set(DESKTOP_BASE)
                for os in ("ubuntu-latest", "macos-latest")}
DESKTOP_JOBS["Desktop checks (ubuntu-latest)"].update({
    "Formatting", "Install Linux GUI prerequisites", "Native Linux window and navigation",
    "Build historical snapshot test fixture", "Native Linux historical snapshot interaction",
    "Upload Linux window evidence",
})
WORKFLOWS = {"ci.yml": RUST_JOBS, "desktop-ci.yml": DESKTOP_JOBS}


def validate_run(run, repo, sha, workflow, run_id):
    require(run["id"] == run_id and run["path"] == ".github/workflows/" + workflow,
            f"{workflow}: wrong run/workflow")
    require(run["repository"]["full_name"] == repo and run["head_repository"]["full_name"] == repo,
            f"{workflow}: wrong repository")
    require(run["head_sha"] == sha and run["head_branch"] == "main"
            and run["event"] in ("push", "workflow_dispatch"), f"{workflow}: wrong SHA/ref/event")
    require(run["status"] == "completed" and run["conclusion"] == "success",
            f"{workflow}: run not successful")
    attempt = run["run_attempt"]
    require(type(attempt) is int and attempt >= 1, f"{workflow}: invalid run attempt")
    return attempt


def validate_jobs(payload, workflow):
    jobs = payload["jobs"]
    require(payload["total_count"] == len(jobs) and len(jobs) <= 100,
            f"{workflow}: incomplete job listing")
    indexed = {j["name"]: j for j in jobs}
    required = WORKFLOWS[workflow]
    require(len(indexed) == len(jobs) and set(indexed) == set(required),
            f"{workflow}: missing, duplicate or changed job set; review gate")
    for name, steps in required.items():
        job = indexed[name]
        require(job["status"] == "completed" and job["conclusion"] == "success",
                f"{name}: required job not successful")
        actual = {s["name"]: s for s in job["steps"]}
        require(len(actual) == len(job["steps"]), f"{name}: ambiguous step names")
        for step in sorted(steps):
            s = actual.get(step)
            require(s and s["status"] == "completed" and s["conclusion"] == "success",
                    f"{name}: missing or unsuccessful step {step}")


def check_ci(get, repo, sha, rust_run, desktop_run, version):
    require(re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo), "invalid repository")
    require(re.fullmatch(r"[0-9a-f]{40}", sha), "full lowercase commit SHA required")
    require(version_ok(version), "invalid candidate version")
    require(rust_run > 0 and desktop_run > 0 and rust_run != desktop_run, "invalid run IDs")
    prefix = f"repos/{repo}/"

    def check_main():
        require(get(prefix + "git/ref/heads/main")["object"]["sha"] == sha,
                "main changed or candidate not current main")

    def check_tag():
        tag = "v" + version
        refs = get(prefix + "git/matching-refs/tags/" + tag)
        require(isinstance(refs, list), "invalid tag listing")
        require(not any(r["ref"] == "refs/tags/" + tag for r in refs), "release tag already exists")

    check_main()
    check_tag()
    checked = []
    for workflow, run_id in (("ci.yml", rust_run), ("desktop-ci.yml", desktop_run)):
        path = prefix + f"actions/runs/{run_id}"
        attempt = validate_run(get(path), repo, sha, workflow, run_id)
        validate_jobs(get(path + f"/attempts/{attempt}/jobs?per_page=100"), workflow)
        checked.append((workflow, run_id, attempt, path))
    for workflow, run_id, attempt, path in checked:
        require(validate_run(get(path), repo, sha, workflow, run_id) == attempt,
                f"{workflow}: run attempt changed during verification")
    check_tag()
    check_main()
    return [(name, run_id, attempt) for name, run_id, attempt, _ in checked]


def gh_get(path):
    result = subprocess.run(["gh", "api", "--hostname", "github.com", "--method", "GET", path],
                            capture_output=True, text=True, timeout=45, check=False)
    require(result.returncode == 0, "GitHub API read failed: " + path)
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path("."))
    parser.add_argument("--version")
    parser.add_argument("--repository")
    parser.add_argument("--sha")
    parser.add_argument("--rust-run-id", type=int)
    parser.add_argument("--desktop-run-id", type=int)
    args = parser.parse_args()
    try:
        version = check_versions(args.root, args.version)
        supplied = (args.repository, args.sha, args.rust_run_id, args.desktop_run_id)
        if any(v is not None for v in supplied):
            require(all(v is not None for v in supplied) and args.version is not None,
                    "candidate requires version, repository, SHA and both CI run IDs")
            check_candidate(args.root, version)
            actual = subprocess.check_output(["git", "-C", str(args.root), "rev-parse", "HEAD"],
                                             text=True, timeout=15).strip()
            require(actual == args.sha, "checkout SHA differs")
            require(not subprocess.check_output(["git", "-C", str(args.root), "status",
                                                 "--porcelain", "--untracked-files=normal"],
                                                text=True, timeout=15).strip(),
                    "candidate checkout is not clean")
            checked = check_ci(gh_get, args.repository, args.sha, args.rust_run_id,
                               args.desktop_run_id, version)
            print(json.dumps({"version": version, "sha": args.sha, "runs": checked,
                              "status": "automated_prerequisites_only"}, ensure_ascii=False))
            print("Manual authorization, review, security evidence, signatures and asset/Release verification remain required.")
        else:
            print(f"Version consistency: {version}")
    except (GateError, OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        print(f"Release check rejected: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
