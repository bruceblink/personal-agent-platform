"""Synthetic regressions for the read-only release gate."""
import copy
import json
import tempfile
import unittest
from pathlib import Path

from release_preflight import (GateError, MEMBERS, DESKTOP, WORKFLOWS,
                               check_versions, check_candidate, check_ci, version_ok)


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
            for path, names in (("Cargo.lock", MEMBERS.values()),
                                ("apps/desktop/Cargo.lock", DESKTOP)):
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
                         "Cargo.lock", "apps/desktop/Cargo.lock"):
                content = (root / path).read_text(encoding="utf-8")
                write(path, content.replace("0.1.0", "0.2.0"))
                with self.subTest(path=path), self.assertRaises(GateError):
                    check_versions(root)
                write(path, content)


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


if __name__ == "__main__":
    unittest.main()
