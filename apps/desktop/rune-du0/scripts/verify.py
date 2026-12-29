#!/usr/bin/env python3
"""Synthetic, headless-only DU0 navigation evidence."""
import hashlib
import json
import re
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "evidence"
ROWS = {
    "overview": (
        ("fixture-time", "Fixture timestamp: 2026-12-09 08:00 UTC (fixture)"),
        ("overview-counts", "Agents: 3 | Tasks: 5 | Events: 3"),
        ("overview-states", "Queued: 2 | Running: 1 | Succeeded: 2"),
        ("overview-resources", "Example resources: CPU 24% | Memory 58% | Disk 37%"),
        ("overview-task-demo-report", "Example task: Morning preparation report | Succeeded | Daily Brief"),
        ("overview-task-demo-backlog", "Example task: Summarize the task backlog | Running | Task Assistant"),
        ("overview-task-demo-system-overview", "Example task: Check system overview | Queued | System Observer"),
        ("overview-task-demo-priorities", "Example task: Review today's priorities | Queued | Daily Brief"),
        ("overview-task-demo-notes", "Example task: Collect example notes | Succeeded | Task Assistant"),
    ),
    "agents": (
        ("agent-demo-brief", "Daily Brief | Work preparation | Ready"),
        ("agent-demo-assistant", "Task Assistant | Task summary | Ready"),
        ("agent-demo-system", "System Observer | System overview | Idle"),
    ),
    "tasks": (
        ("task-demo-report", "Morning preparation report | Succeeded"),
        ("task-demo-backlog", "Summarize the task backlog | Running"),
        ("task-demo-system-overview", "Check system overview | Queued"),
        ("task-demo-priorities", "Review today's priorities | Queued"),
        ("task-demo-notes", "Collect example notes | Succeeded"),
    ),
    "system": (
        ("metric-CPU", "CPU: 24% (synthetic)"),
        ("metric-Memory", "Memory: 58% (synthetic)"),
        ("metric-Disk", "Disk: 37% (synthetic)"),
    ),
    "events": (
        ("event-1", "1 | demo-system-overview | Example task queued"),
        ("event-2", "2 | demo-backlog | Example task running"),
        ("event-3", "3 | demo-report | Example task succeeded"),
    ),
    "settings": (("settings-unavailable", "No real connection or execution controls in DU0"),),
}
PAGES = tuple(ROWS)
EMPTY_ROWS = {
    "overview": (
        ("fixture-time", "Fixture timestamp: 2026-12-09 08:00 UTC (fixture)"),
        ("overview-counts", "Agents: 0 | Tasks: 0 | Events: 0"),
        ("overview-states", "Queued: 0 | Running: 0 | Succeeded: 0"),
        ("overview-resources", "No example resource data."),
        ("overview-tasks-empty", "No example tasks."),
    ),
    "system": (("metric-empty", "No example resource data."),),
    "events": (("event-empty", "No example events."),),
}
ROW_PREFIXES = ("fixture-time", "overview-", "agent-", "task-", "metric-", "event-", "settings-")
COMMON = {"source-notice", "connection-disconnected", "real-operations-disabled", "navigation"}
REFRESH_ACTIONS = (
    ("demo-refresh", "Refresh demo"), ("demo-empty", "Empty demo"),
    ("demo-error", "Error demo"),
)
FILTERS = (
    ("filter-all", "All"), ("filter-queued", "Queued"),
    ("filter-running", "Running"), ("filter-succeeded", "Succeeded"),
    ("filter-outcome-unknown", "Outcome unknown"),
)
AGENT_DETAILS = {
    "agent-demo-system": (
        ("detail-name", "System Observer"), ("detail-id", "Agent ID: demo-system"),
        ("detail-role", "System overview"), ("detail-availability", "Example availability: Idle"),
        ("detail-count", "Example tasks: 1"),
    ),
    "agent-demo-brief": (
        ("detail-name", "Daily Brief"), ("detail-id", "Agent ID: demo-brief"),
        ("detail-role", "Work preparation"), ("detail-availability", "Example availability: Ready"),
        ("detail-count", "Example tasks: 2"),
    ),
}
TASK_DETAILS = {
    "task-demo-report": (
        ("detail-name", "Morning preparation report"), ("detail-id", "Task ID: demo-report"),
        ("detail-agent", "Agent ID: demo-brief"), ("detail-state", "Succeeded"),
        ("detail-summary", "Illustrative summary; no report was generated."),
        ("detail-source", "Synthetic fixture only; no task was executed."),
    ),
    "task-demo-backlog": (
        ("detail-name", "Summarize the task backlog"), ("detail-id", "Task ID: demo-backlog"),
        ("detail-agent", "Agent ID: demo-assistant"), ("detail-state", "Running"),
        ("detail-summary", "Synthetic running state; no executor is running."),
        ("detail-source", "Synthetic fixture only; no task was executed."),
    ),
}


def ax_nodes(node):
    yield node
    for child in node.get("children", []):
        yield from ax_nodes(child)


def require(condition, detail):
    if not condition:
        raise AssertionError(detail)


def expected_rows(page, selected_filter):
    if page != "tasks" or selected_filter == "filter-all":
        return ROWS[page]
    state = dict(FILTERS)[selected_filter]
    return tuple(row for row in ROWS[page] if row[1].endswith(" | " + state))


def verify_projection(name, page, elements, ax, expected):
    """Check every fixed fixture row, now a labeled button on the interactive pages."""
    interactive = page in {"agents", "tasks"}
    actual = tuple(
        (node["key"], node.get("label" if interactive else "text"))
        for node in elements
        if isinstance(node.get("key"), str) and node["key"].startswith(ROW_PREFIXES)
    )
    require(actual == expected, (name, "render projection", expected, actual))
    for key, label in expected:
        node = next(node for node in elements if node.get("key") == key)
        require(node.get("role") == ("button" if interactive else "text"), (name, key, node))
        if page == "overview":
            for bounds in (node.get("rect"), node.get("inkBounds")):
                require(isinstance(bounds, list) and len(bounds) == 4,
                        (name, key, "missing bounds", bounds))
                x, y, width, height = bounds
                require(0 <= x and 0 <= y and x + width <= 1000 and y + height <= 720,
                        (name, key, "outside viewport", bounds))
        if interactive:
            rendered = [child.get("text") for child in elements
                        if child["path"].startswith(node["path"] + "/") and child.get("text")]
            require(rendered == [label] and node["focusable"], (name, key, rendered))
    all_row_labels = {label for rows in (*ROWS.values(), *EMPTY_ROWS.values()) for _, label in rows}
    expected_labels = tuple(label for _, label in expected)
    rendered_labels = tuple(node.get("text") for node in elements if node.get("text") in all_row_labels)
    require(rendered_labels == expected_labels, (name, "render labels", rendered_labels))
    projected_labels = tuple(node.get("name") for node in ax if node.get("name") in all_row_labels)
    require(projected_labels == expected_labels, (name, "accessible projection", projected_labels))
    for key, label in expected:
        nodes = [node for node in ax if node.get("key") == key]
        require(len(nodes) == 1 and nodes[0].get("name") == label
                and nodes[0].get("role") == ("button" if interactive else "label"),
                (name, key, "accessible row identity", nodes))


def verify_selection(name, page, elements, ax, expected, selected_filter, selected):
    """Verify exact detail, filter, toggle and count projection; reject stale rows/details."""
    buttons = tuple((f"nav-{p}", p.capitalize()) for p in PAGES) + REFRESH_ACTIONS
    details = ()
    if page in {"agents", "tasks"}:
        buttons += expected
        noun = "agent" if page == "agents" else "task"
        details = (("detail-heading", noun.capitalize() + " details"),)
        if selected:
            expected_details = AGENT_DETAILS if page == "agents" else TASK_DETAILS
            details += expected_details[selected]
        else:
            details += (("detail-placeholder", f"Select an example {noun} to inspect its details."),)
    if page == "tasks":
        buttons += FILTERS
        details += (("results-count", f"{len(expected)} shown / 5 total"),)
        if not expected:
            details += (("results-empty", "No example tasks match this filter."),)
    actual_buttons = [(node.get("key"), node.get("name")) for node in ax
                      if node.get("role") == "button"]
    require(sorted(actual_buttons) == sorted(buttons), (name, "accessible buttons", actual_buttons))
    toggles = {key for key, _ in expected} if page in {"agents", "tasks"} else set()
    if page == "tasks":
        toggles.update(key for key, _ in FILTERS)
    active = {selected, selected_filter if page == "tasks" else None}
    for key, _ in buttons:
        if key in toggles:
            node = next(node for node in ax if node.get("key") == key)
            states = set(node.get("states", []))
            require(states & {"checked", "unchecked"} == ({"checked"} if key in active else {"unchecked"}),
                    (name, key, "toggle", states))
    detail_prefixes = ("detail-", "results-count", "results-empty")
    actual = [(node["key"], node.get("text")) for node in elements
              if isinstance(node.get("key"), str) and node["key"].startswith(detail_prefixes)]
    require(sorted(actual) == sorted(details), (name, "detail projection", actual, details))
    accessible = [(node["key"], node.get("name")) for node in ax
                  if isinstance(node.get("key"), str) and node["key"].startswith(detail_prefixes)]
    require(sorted(accessible) == sorted(details), (name, "accessible detail", accessible, details))

def verify_tree(name, page, data, selected_filter="filter-all", selected=None, focus=None):
    elements = data["elements"]
    keys = {node["key"] for node in elements if isinstance(node.get("key"), str)}
    require(COMMON | {f"nav-{p}" for p in PAGES} | {f"page-{page}"} <= keys, (name, keys))
    require(not ({f"page-{p}" for p in PAGES if p != page} & keys), (name, keys))
    texts = {node.get("text") for node in elements if isinstance(node.get("text"), str)}
    require({"Manager not connected", "Real operations unavailable"} <= texts, (name, texts))
    notice = next(node for node in elements if node.get("key") == "source-notice")
    require(notice.get("label") == "SYNTHETIC DEMO" and notice.get("role") == "status", name)

    roots = [node for node in elements if node.get("key") in {f"page-{p}" for p in PAGES}]
    require(len(roots) == 1 and roots[0]["key"] == f"page-{page}", (name, roots))
    root = roots[0]
    content = [node for node in elements if node["path"] == root["path"] or
               node["path"].startswith(root["path"] + "/")]
    require(content and all(not node["inert"] and not node.get("exiting", False)
                            and node["opacity"] == 1.0 for node in content), (name, content))
    require([node.get("key") for node in elements if node["focused"]] == [focus or f"nav-{page}"], name)
    ax = list(ax_nodes(data["accessibility"]))
    labels = [node.get("name") for node in ax if node.get("role") == "label"]
    expected = expected_rows(page, selected_filter)
    verify_projection(name, page, elements, ax, expected)
    verify_selection(name, page, elements, ax, expected, selected_filter, selected)
    require(all(node in content for node in elements
                if isinstance(node.get("key"), str) and node["key"].startswith(ROW_PREFIXES)),
            (name, "row outside active page"))
    require({"Manager not connected", "Real operations unavailable"} <= set(labels), (name, labels))
    require(any(node.get("role") == "status" and node.get("name") == "SYNTHETIC DEMO"
                for node in ax), name)

    local_load = [node.get("text") for node in elements if node.get("key") == "local-load-time"]
    if page == "overview":
        require(len(local_load) == 1 and isinstance(local_load[0], str)
                and re.fullmatch(r"Local load: (?:unavailable|[0-9]+ UTC epoch seconds)", local_load[0])
                and local_load[0] in labels, name)
    else:
        require(not local_load, name)


def verify_case(name, page, actions, capture_at, selected_filter="filter-all", selected=None, focus=None):
    binary = ROOT / "target" / "debug" / "pap-rune-du0"
    script = OUT / f"{name}-script.json"
    tree = OUT / f"{name}.json"
    png = OUT / f"{name}.png"
    script.write_text(json.dumps(actions))
    # A repeated run must not accept a tree or image left by a prior capture.
    tree.unlink(missing_ok=True)
    png.unlink(missing_ok=True)
    run = subprocess.run(
        [str(binary), "--size", "1000x720", "--scale", "1", "--snap", str(png),
         "--tree", str(tree), "--script", str(script), "--at", str(capture_at)],
        cwd=ROOT, capture_output=True, text=True, timeout=60, check=False,
    )
    (OUT / f"{name}.log").write_text(run.stdout + run.stderr)
    require(run.returncode == 0, (name, run.returncode))
    data = json.loads(tree.read_text())
    verify_tree(name, page, data, selected_filter, selected, focus)
    require(png.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"), (name, "PNG signature"))
    return {
        "status": "PASS",
        "tree_sha256": hashlib.sha256(tree.read_bytes()).hexdigest(),
        "png_sha256": hashlib.sha256(png.read_bytes()).hexdigest(),
    }


def main():
    OUT.mkdir(exist_ok=True)
    (OUT / "navigation-result.json").unlink(missing_ok=True)
    (OUT / "selection-result.json").unlink(missing_ok=True)
    results = {}
    # Preserve the original six snapshots at the exact original capture time.
    for page in PAGES:
        results[page] = verify_case(
            page, page, [{"t": 0.1, "type": "tap", "key": f"nav-{page}"}], 0.4
        )

    # Switch again before the prior default presence fade would complete, including
    # returning to Overview. Capture every prefix before the next navigation action.
    actions = []
    for index, page in enumerate(("agents", "tasks", "system", "events", "settings", "overview")):
        tap_at = round(0.1 * (index + 1), 2)
        actions.append({"t": tap_at, "type": "tap", "key": f"nav-{page}", "hold": 0.03})
        name = f"rapid-{index + 1}-{page}"
        results[name] = verify_case(name, page, actions, round(tap_at + 0.08, 2))

    (OUT / "navigation-result.json").write_text(json.dumps(results, indent=2) + "\n")
    print("DU0_SYNTHETIC_SIX_PAGE_HEADLESS=PASS")
    print("DU0_RAPID_NAVIGATION_AX_FOCUS=PASS")

    selections = {}
    scenarios = (
        ("agents", (
            ("agent-demo-system", "filter-all", "agent-demo-system"),
            ("agent-demo-brief", "filter-all", "agent-demo-brief"),
        )),
        ("tasks", (
            ("task-demo-report", "filter-all", "task-demo-report"),
            ("filter-succeeded", "filter-succeeded", "task-demo-report"),
            ("filter-running", "filter-running", None),
            ("task-demo-backlog", "filter-running", "task-demo-backlog"),
            ("filter-outcome-unknown", "filter-outcome-unknown", None),
            ("filter-queued", "filter-queued", None),
            ("filter-all", "filter-all", None),
        )),
    )
    for page, sequence in scenarios:
        actions = [{"t": 0.1, "type": "tap", "key": f"nav-{page}", "hold": 0.03}]
        for index, (key, selected_filter, selected) in enumerate(sequence, start=1):
            tap_at = round(0.1 + index * 0.3, 2)
            actions.append({"t": tap_at, "type": "tap", "key": key, "hold": 0.03})
            name = f"select-{index}-{key}"
            selections[name] = verify_case(
                name, page, actions, round(tap_at + 0.25, 2), selected_filter, selected, key
            )
    (OUT / "selection-result.json").write_text(json.dumps(selections, indent=2) + "\n")
    print("DU1_SELECTION_FILTER_HEADLESS=PASS")


if __name__ == "__main__":
    main()
