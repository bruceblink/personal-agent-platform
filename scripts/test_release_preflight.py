"""Synthetic regressions for the read-only release gate."""
import copy
import json
import re
import tempfile
import unittest
from pathlib import Path

from release_preflight import (GateError, MEMBERS, DESKTOP, WORKFLOWS,
                               check_versions, check_candidate, check_ci, validate_jobs,
                               version_ok)


class VersionTests(unittest.TestCase):
    def test_semver(self):
        for version in ("0.1.0", "1.2.3-rc.1", "0.0.0-alpha-x"):
            self.assertTrue(version_ok(version), version)
        for version in ("01.1.0", "1.2", "1.2.3-01", "1.2.3+", "v1.2.3", "1.2.3-a..b"):
            self.assertFalse(version_ok(version), version)

    def test_versions_and_mismatches(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def write(path, content):
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(content, encoding="utf-8")

            write("Cargo.toml", "[workspace]\nmembers = " + json.dumps(list(MEMBERS))
                  + '\n[workspace.package]\nversion = "0.1.0"\n')
            for path, name in MEMBERS.items():
                write(path + "/Cargo.toml", f'[package]\nname = "{name}"\nversion.workspace = true\n')
            write("apps/desktop/Cargo.toml", '[package]\nname = "pap-desktop"\nversion = "0.1.0"\n')
            write("apps/desktop/rune-du0/Cargo.toml",
                  '[package]\nname = "pap-rune-du0"\nversion = "0.1.0"\n')
            rune_packages = ("pap-rune-du0", "pap-domain", "pap-runtime", "pap-storage")
            for path, names in (("Cargo.lock", MEMBERS.values()),
                                ("apps/desktop/Cargo.lock", DESKTOP),
                                ("apps/desktop/rune-du0/Cargo.lock", rune_packages)):
                write(path, "\n".join(f'[[package]]\nname = "{name}"\nversion = "0.1.0"\n'
                                       for name in names))
            write("README.md", "工程版本为 " + chr(96) + "0.1.0" + chr(96))
            write("docs/DEPLOYMENT.md", "工程版本 0.1.0；")
            write("docs/RELEASE.md", "现行工程版本为 0.1.0，")
            write("CHANGELOG.md", "## Unreleased\n当前 Cargo 工程版本：0.1.0。\n")
            self.assertEqual(check_versions(root), "0.1.0")
            with self.assertRaises(GateError):
                check_versions(root, "0.2.0")
            with self.assertRaises(GateError):
                check_candidate(root, "0.1.0")
            with (root / "CHANGELOG.md").open("a", encoding="utf-8") as f:
                f.write("\n## [0.1.0] - 2026-12-13 (待发布)\n")
            check_candidate(root, "0.1.0")
            for path in ("README.md", "CHANGELOG.md", "docs/DEPLOYMENT.md",
                         "docs/RELEASE.md", "apps/desktop/Cargo.toml",
                         "Cargo.lock", "apps/desktop/Cargo.lock",
                         "apps/desktop/rune-du0/Cargo.toml", "apps/desktop/rune-du0/Cargo.lock"):
                content = (root / path).read_text(encoding="utf-8")
                write(path, content.replace("0.1.0", "0.2.0"))
                with self.subTest(path=path), self.assertRaises(GateError):
                    check_versions(root)
                write(path, content)

            path = "apps/desktop/rune-du0/Cargo.lock"
            lock = (root / path).read_text(encoding="utf-8")
            for replacement in ('name = "pap-desktop"', 'name = "pap-storage"\nsource = "registry+test"'):
                write(path, lock.replace('name = "pap-storage"', replacement))
                with self.subTest(replacement=replacement), self.assertRaises(GateError):
                    check_versions(root)


class EvidenceTests(unittest.TestCase):
    repo = "example/pap"
    sha = "a" * 40

    def setUp(self):
        self.responses = {
            "git/ref/heads/main": {"object": {"sha": self.sha}},
            "git/matching-refs/tags/v0.1.0": [],
        }
        for workflow, run_id in (("ci.yml", 11), ("desktop-ci.yml", 22)):
            path = f"actions/runs/{run_id}"
            self.responses[path] = {
                "id": run_id, "path": ".github/workflows/" + workflow,
                "repository": {"full_name": self.repo}, "head_repository": {"full_name": self.repo},
                "head_sha": self.sha, "head_branch": "main", "event": "push",
                "status": "completed", "conclusion": "success", "run_attempt": 1,
            }
            jobs = [{"name": name, "status": "completed", "conclusion": "success",
                     "steps": [{"name": step, "status": "completed", "conclusion": "success"}
                               for step in sorted(steps)]}
                    for name, steps in WORKFLOWS[workflow].items()]
            self.responses[path + "/attempts/1/jobs?per_page=100"] = {
                "total_count": len(jobs), "jobs": jobs,
            }

    def get(self, path):
        return copy.deepcopy(self.responses[path.removeprefix("repos/" + self.repo + "/")])

    def verify(self):
        return check_ci(self.get, self.repo, self.sha, 11, 22, "0.1.0")

    def test_success(self):
        self.assertEqual(self.verify(), [("ci.yml", 11, 1), ("desktop-ci.yml", 22, 1)])

    def test_reject_run_mismatch(self):
        run = self.responses["actions/runs/11"]
        for field, value in (("head_sha", "b" * 40), ("head_branch", "feature"),
                             ("event", "pull_request"), ("status", "in_progress"),
                             ("conclusion", "cancelled"), ("path", ".github/workflows/other.yml"),
                             ("head_repository", {"full_name": "other/pap"})):
            original = run[field]
            run[field] = value
            with self.subTest(field=field), self.assertRaises(GateError):
                self.verify()
            run[field] = original

    def test_reject_missing_skipped_or_duplicate_job(self):
        payload = self.responses["actions/runs/11/attempts/1/jobs?per_page=100"]
        original = copy.deepcopy(payload)
        payload["jobs"].pop()
        with self.assertRaises(GateError):
            self.verify()
        payload.update(copy.deepcopy(original))
        payload["jobs"][0]["conclusion"] = "skipped"
        with self.assertRaises(GateError):
            self.verify()
        payload.update(copy.deepcopy(original))
        payload["jobs"][1]["name"] = payload["jobs"][0]["name"]
        with self.assertRaises(GateError):
            self.verify()

    def test_reject_missing_or_skipped_required_step(self):
        payload = self.responses["actions/runs/22/attempts/1/jobs?per_page=100"]
        step = payload["jobs"][0]["steps"][0]
        step["conclusion"] = "skipped"
        with self.assertRaises(GateError):
            self.verify()
        payload["jobs"][0]["steps"].pop(0)
        with self.assertRaises(GateError):
            self.verify()

    def test_reject_existing_tag_and_moved_main(self):
        self.responses["git/matching-refs/tags/v0.1.0"] = [{"ref": "refs/tags/v0.1.0"}]
        with self.assertRaises(GateError):
            self.verify()
        self.responses["git/matching-refs/tags/v0.1.0"] = []
        self.responses["git/ref/heads/main"]["object"]["sha"] = "b" * 40
        with self.assertRaises(GateError):
            self.verify()

    def test_reject_changed_attempt(self):
        reads = 0

        def get(path):
            nonlocal reads
            result = self.get(path)
            if path.endswith("/actions/runs/11"):
                reads += 1
                if reads > 1:
                    result["run_attempt"] = 2
            return result

        with self.assertRaises(GateError):
            check_ci(get, self.repo, self.sha, 11, 22, "0.1.0")



class HistoricalRustReceiptTests(unittest.TestCase):
    # Independently authored from GitHub Actions run 51923978678, attempt 2,
    # head 4808af66ba0225041a1329fe85ff165cbae80737. The fixture retains the
    # required successful step names only and is not a release receipt.
    job_name = "Pinned package / trusted App Server launch acceptance"

    def setUp(self):
        rows = (
            ("Rust checks (ubuntu-latest)", (
                "Formatting", "Check protocol fixture syntax", "Fetch locked dependencies",
                "Clippy", "Test", "Test mount acceptance parser",
                "Verify fixed synthetic entry without privileges",
            )),
            ("Rust checks (macos-latest)", ("Fetch locked dependencies", "Clippy", "Test")),
            ("Rust checks (windows-latest)", ("Fetch locked dependencies", "Clippy", "Test")),
            ("Pinned Codex protocol / synthetic local model", (
                "Download and verify pinned official release", "Run isolated protocol acceptance",
                "Upload synthetic protocol evidence",
            )),
            ("Pinned package / trusted App Server launch acceptance", (
                "Build reviewed probe without privileges", "Download and independently verify pinned archive",
                "Verify actual isolated read-only non-executable mount",
                "Verify actual private supervisor and direct-child namespace identities",
                "Verify actual isolated filesystem root and work directory",
                "Verify fixed frozen package inside private root",
                "Verify actual private loopback-only network topology",
                "Verify actual fixed synthetic executable entry",
            )),
        )
        self.payload = {"total_count": len(rows), "jobs": [
            {"name": name, "status": "completed", "conclusion": "success",
             "steps": [{"name": step, "status": "completed", "conclusion": "success"}
                       for step in steps]}
            for name, steps in rows
        ]}

    def verify(self):
        validate_jobs(self.payload, "ci.yml")

    def test_accept_current_job_name(self):
        self.verify()

    def test_reject_old_missing_or_duplicate_job_name(self):
        original = copy.deepcopy(self.payload)
        for mutation in ("old", "missing", "duplicate"):
            self.payload = copy.deepcopy(original)
            jobs = self.payload["jobs"]
            with self.subTest(mutation=mutation):
                if mutation == "old":
                    jobs[-1]["name"] = "Pinned package / read-only mount acceptance"
                elif mutation == "missing":
                    jobs.pop()
                    self.payload["total_count"] -= 1
                else:
                    jobs[-1]["name"] = jobs[0]["name"]
                with self.assertRaises(GateError):
                    self.verify()

    def test_reject_missing_or_skipped_launch_step(self):
        original = copy.deepcopy(self.payload)
        for mutation in ("missing", "skipped"):
            self.payload = copy.deepcopy(original)
            job = next(j for j in self.payload["jobs"] if j["name"] == self.job_name)
            step = next(s for s in job["steps"] if s["name"] == "Verify fixed frozen package inside private root")
            with self.subTest(mutation=mutation):
                if mutation == "missing":
                    job["steps"].remove(step)
                else:
                    step["conclusion"] = "skipped"
                with self.assertRaises(GateError):
                    self.verify()


# These tests exercise the actual path lists in the checked-in workflows.
# Only the simple GitHub glob subset used here is supported, by design.
def matches(pattern, path):
    parts = re.split(r"(\*\*/|\*\*|\*)", pattern)
    converted = {"**/": "(?:.*/)?", "**": ".*", "*": "[^/]*"}
    return re.fullmatch("".join(converted.get(p, re.escape(p)) for p in parts), path) is not None


def read_filters(workflow, event, field):
    root = Path(__file__).resolve().parents[1]
    text = (root / ".github" / "workflows" / workflow).read_text(encoding="utf-8")
    block = re.search(r"^  " + event + r":\n((?:^    .*\n)+)", text, re.M)
    if not block:
        raise AssertionError(f"missing {workflow}: {event}")
    body = block[1]
    if "    branches: [main]\n" not in body:
        raise AssertionError(f"{workflow}: unexpected branch filter")
    lines = re.search(r"^    " + field + r":\n((?:^      - '[^'\n]+'\n)+)", body, re.M)
    if not lines:
        raise AssertionError(f"missing {field} list: {workflow}")
    return re.findall(r"^      - '([^']+)'$", lines[1], re.M)


def triggers(patterns, paths, ignore=False):
    if ignore:
        return any(not any(matches(pattern, path) for pattern in patterns) for path in paths)
    for path in paths:
        included = False
        for pattern in patterns:
            negative = pattern.startswith("!")
            if matches(pattern[1:] if negative else pattern, path):
                included = not negative
        if included:
            return True
    return False


class WorkflowRoutingTests(unittest.TestCase):
    def test_push_and_pr_filters_identical(self):
        for workflow, field in (("ci.yml", "paths-ignore"), ("desktop-ci.yml", "paths"),
                                ("release-preflight.yml", "paths")):
            with self.subTest(workflow=workflow):
                self.assertEqual(read_filters(workflow, "push", field),
                                 read_filters(workflow, "pull_request", field))

    def test_routing(self):
        root = read_filters("ci.yml", "push", "paths-ignore")
        desktop = read_filters("desktop-ci.yml", "push", "paths")
        release = read_filters("release-preflight.yml", "push", "paths")
        cases = [
            (["docs/DEVELOPMENT_PLAN.md", "README.md"], (False, False, False)),
            (["apps/desktop/src/main.rs"], (False, True, False)),
            (["apps/desktop/Cargo.lock"], (False, True, True)),
            (["apps/desktop/README.md"], (False, False, False)),
            ([".github/workflows/desktop-ci.yml"], (False, True, True)),
            (["scripts/release_preflight.py"], (False, False, True)),
            ([".github/workflows/release-preflight.yml"], (False, False, True)),
            (["crates/pap-runtime/examples/verify_synthetic_entry.rs"], (True, False, False)),
            (["crates/pap-storage/tests/something.rs"], (True, False, False)),
            (["crates/pap-storage/examples/recovery.rs"], (True, False, False)),
            (["crates/pap-runtime/src/harness/owned_child.rs"], (True, True, False)),
            (["crates/pap-storage/src/schema.sql"], (True, True, False)),
            (["crates/pap-domain/Cargo.toml"], (True, True, True)),
            (["Cargo.toml"], (True, True, True)),
            (["Cargo.lock"], (True, False, True)),
            ([".cargo/config.toml"], (True, True, False)),
            (["rust-toolchain.toml"], (True, True, False)),
            (["scripts/pinned_package_mount_probe.sh"], (True, False, False)),
            (["unknown-build-input.json"], (True, False, False)),
            (["README.md", "apps/desktop/src/main.rs", "apps/cli/src/main.rs"], (True, True, False)),
            ([".github/workflows/ci.yml", "docs/RELEASE.md"], (True, False, True)),
        ]
        for paths, expected in cases:
            with self.subTest(paths=paths):
                self.assertEqual((triggers(root, paths, ignore=True), triggers(desktop, paths),
                                  triggers(release, paths)), expected)


if __name__ == "__main__":
    unittest.main()
