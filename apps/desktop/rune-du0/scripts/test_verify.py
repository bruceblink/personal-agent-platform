#!/usr/bin/env python3
"""Reject tampered copies of the actual headless evidence."""
import copy
import json
import os
from pathlib import Path
import unittest

from verify import OUT, ROWS, verify_tree

evidence = Path(os.environ.get("PAP_DU0_EVIDENCE_DIR", str(OUT)))


def load(name):
    return json.loads((evidence / f"{name}.json").read_text())


def remove_ax(node, key):
    node["children"] = [child for child in node.get("children", []) if child.get("key") != key]
    for child in node["children"]:
        remove_ax(child, key)


def find(nodes, key):
    return next(n for n in nodes if n.get("key") == key)


class ProjectionEvidenceTests(unittest.TestCase):
    def test_missing_refresh_control(self):
        data = load("overview")
        remove_ax(data["accessibility"], "demo-refresh")
        with self.assertRaisesRegex(AssertionError, "accessible buttons"):
            verify_tree("missing-refresh", "overview", data)

    def test_deleted_agent_in_both_trees(self):
        data = load("agents")
        key = ROWS["agents"][-1][0]
        data["elements"] = [n for n in data["elements"] if n.get("key") != key]
        remove_ax(data["accessibility"], key)
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("missing-agent", "agents", data)

    def test_duplicate_task_row(self):
        data = load("tasks")
        data["elements"].append(copy.deepcopy(find(data["elements"], ROWS["tasks"][-1][0])))
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("duplicate-task", "tasks", data)

    def test_reordered_events(self):
        data = load("events")
        indices = [i for i, n in enumerate(data["elements"]) if n.get("key") in ("event-1", "event-2")]
        data["elements"][indices[0]], data["elements"][indices[1]] = (
            data["elements"][indices[1]], data["elements"][indices[0]]
        )
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("event-order", "events", data)

    def test_missing_accessible_metric(self):
        data = load("system")
        remove_ax(data["accessibility"], "metric-Disk")
        with self.assertRaisesRegex(AssertionError, "accessible metric"):
            verify_tree("missing-metric", "system", data)

    def test_stale_unkeyed_label(self):
        data = load("settings")
        data["elements"].append({"key": None, "text": "Collect example notes",
                                 "path": "#0/page-settings/stale-label",
                                 "focused": False, "inert": False, "opacity": 1.0})
        with self.assertRaisesRegex(AssertionError, "render labels"):
            verify_tree("stale-label", "settings", data)

    def test_selected_filter_wrong_state(self):
        data = load("select-2-filter-succeeded")
        def change(node):
            if node.get("key") == "filter-succeeded":
                node["states"] = ["unselected"]
            for child in node.get("children", []):
                change(child)
        change(data["accessibility"])
        with self.assertRaisesRegex(AssertionError, "selection"):
            verify_tree("wrong-toggle", "tasks", data, "filter-succeeded",
                        "task-demo-report", "filter-succeeded")

    def test_filtered_row_injected(self):
        data = load("select-3-filter-running")
        data["elements"].append(copy.deepcopy(find(load("tasks")["elements"], "task-demo-report")))
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("stale-result", "tasks", data, "filter-running", None, "filter-running")

    def test_wrong_selected_detail(self):
        data = load("select-1-agent-demo-system")
        find(data["elements"], "detail-id")["text"] = "Agent ID: demo-brief"
        with self.assertRaisesRegex(AssertionError, "detail projection"):
            verify_tree("wrong-agent", "agents", data, selected="agent-demo-system",
                        focus="agent-demo-system")

    def test_wrong_related_event(self):
        data = load("event-link")
        find(data["elements"], "related-event-2")["text"] = "#3 · Example task succeeded"
        with self.assertRaisesRegex(AssertionError, "detail projection"):
            verify_tree("wrong-event", "tasks", data, selected="task-demo-backlog",
                        focus="task-demo-backlog")

    def test_stale_accessible_label(self):
        data = load("settings")
        def inject(node):
            if node.get("key") == "page-settings":
                node.setdefault("children", []).append({"role": "label", "name": "stale"})
            for child in node.get("children", []):
                inject(child)
        inject(data["accessibility"])
        with self.assertRaisesRegex(AssertionError, "accessible labels"):
            verify_tree("stale-ax", "settings", data)


if __name__ == "__main__":
    unittest.main()
