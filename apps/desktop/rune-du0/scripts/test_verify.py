#!/usr/bin/env python3
"""Reject tampered copies of the actual headless evidence; does not test native UI."""
import copy
import json
import os
from pathlib import Path
import unittest

from verify import OUT, ROWS, verify_tree

# CI calls this after verify.py has produced fresh evidence. An alternative path
# is useful for read-only rechecking downloaded artifacts.
evidence = Path(os.environ.get("PAP_DU0_EVIDENCE_DIR", str(OUT)))


def load(page):
    return json.loads((evidence / f"{page}.json").read_text())


def remove_ax(node, label):
    node["children"] = [child for child in node.get("children", []) if child.get("name") != label]
    for child in node["children"]:
        remove_ax(child, label)


class ProjectionEvidenceTests(unittest.TestCase):
    def test_missing_refresh_control(self):
        data = load("overview")
        remove_ax(data["accessibility"], "Refresh demo")
        with self.assertRaisesRegex(AssertionError, "accessible buttons"):
            verify_tree("missing-refresh-control", "overview", data)

    def test_deleted_agent_in_both_trees(self):
        data = load("agents")
        key, label = ROWS["agents"][-1]
        data["elements"] = [node for node in data["elements"] if node.get("key") != key]
        remove_ax(data["accessibility"], label)
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("missing-agent", "agents", data)

    def test_duplicate_task_row(self):
        data = load("tasks")
        row = next(node for node in data["elements"] if node.get("key") == ROWS["tasks"][-1][0])
        data["elements"].append(copy.deepcopy(row))
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("duplicate-task", "tasks", data)

    def test_reordered_events(self):
        data = load("events")
        indices = [i for i, node in enumerate(data["elements"]) if node.get("key") in ("event-1", "event-2")]
        data["elements"][indices[0]], data["elements"][indices[1]] = (
            data["elements"][indices[1]], data["elements"][indices[0]]
        )
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("event-order", "events", data)

    def test_missing_accessible_metric(self):
        data = load("system")
        remove_ax(data["accessibility"], ROWS["system"][-1][1])
        with self.assertRaisesRegex(AssertionError, "accessible projection"):
            verify_tree("missing-metric-ax", "system", data)

    def test_stale_unkeyed_label(self):
        data = load("settings")
        label = ROWS["tasks"][-1][1]
        data["elements"].append({"key": None, "text": label, "path": "#0/page-settings/stale-label",
                                 "focused": False, "inert": False, "opacity": 1.0})
        with self.assertRaisesRegex(AssertionError, "render labels"):
            verify_tree("stale-unkeyed-label", "settings", data)


    def test_selected_filter_wrong_toggle(self):
        data = load("select-2-filter-succeeded")
        def change(node):
            if node.get("key") == "filter-succeeded":
                node["states"] = ["unchecked"]
            for child in node.get("children", []):
                change(child)
        change(data["accessibility"])
        with self.assertRaisesRegex(AssertionError, "toggle"):
            verify_tree("wrong-toggle", "tasks", data, "filter-succeeded",
                        "task-demo-report", "filter-succeeded")

    def test_filtered_row_injected(self):
        data = load("select-3-filter-running")
        row = next(node for node in load("tasks")["elements"]
                   if node.get("key") == "task-demo-report")
        data["elements"].append(copy.deepcopy(row))
        with self.assertRaisesRegex(AssertionError, "render projection"):
            verify_tree("stale-result", "tasks", data, "filter-running", None, "filter-running")

    def test_wrong_selected_detail(self):
        data = load("select-1-agent-demo-system")
        node = next(node for node in data["elements"] if node.get("key") == "detail-id")
        node["text"] = "Agent ID: demo-brief"
        with self.assertRaisesRegex(AssertionError, "detail projection"):
            verify_tree("wrong-agent", "agents", data, selected="agent-demo-system",
                        focus="agent-demo-system")


if __name__ == "__main__":
    unittest.main()
