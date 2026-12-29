#!/usr/bin/env python3
"""Verify the synthetic workbench's headless render and accessibility trees."""
import hashlib
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "evidence"
PAGES = ("overview", "agents", "tasks", "system", "events", "settings")
AGENTS = (
    ("demo-brief", "Daily Brief", "Work preparation", "Ready"),
    ("demo-assistant", "Task Assistant", "Task summary", "Ready"),
    ("demo-system", "System Observer", "System overview", "Idle"),
)
TASKS = (
    ("demo-report", "Morning preparation report", "demo-brief", "Succeeded",
     "Illustrative summary; no report was generated."),
    ("demo-backlog", "Summarize the task backlog", "demo-assistant", "Running",
     "Synthetic running state; no executor is running."),
    ("demo-system-overview", "Check system overview", "demo-system", "Queued",
     "Example queued request; no system collection scheduled."),
    ("demo-priorities", "Review today's priorities", "demo-brief", "Queued",
     "Example queued task; no private account is connected."),
    ("demo-notes", "Collect example notes", "demo-assistant", "Succeeded",
     "Illustrative completion; no files were read."),
)
EVENTS = (
    (1, "demo-system-overview", "Example task queued"),
    (2, "demo-backlog", "Example task running"),
    (3, "demo-report", "Example task succeeded"),
)
METRICS = (("CPU", "24%"), ("Memory", "58%"), ("Disk", "37%"))
FILTERS = (
    ("filter-all", "All"), ("filter-queued", "Queued"),
    ("filter-running", "Running"), ("filter-succeeded", "Succeeded"),
    ("filter-outcome-unknown", "Outcome unknown"),
)
REFRESH = (("demo-refresh", "Refresh demo"), ("demo-empty", "Empty demo"), ("demo-error", "Error demo"))
ROWS = {
    "agents": tuple(("agent-" + a[0], f"{a[1]}, {a[2]}, {a[3]}") for a in AGENTS),
    "tasks": tuple(("task-" + t[0], f"{t[1]}, {dict((a[0], a[1]) for a in AGENTS)[t[2]]}, {t[3]}") for t in TASKS),
    "overview": tuple(("overview-task-" + t[0], f"{t[1]}, {dict((a[0], a[1]) for a in AGENTS)[t[2]]}, {t[3]}") for t in TASKS),
    "events": tuple((f"event-{n}", f"Event #{n}, {dict((t[0], t[1]) for t in TASKS)[task]}, {desc}")
                    for n, task, desc in EVENTS),
}


def require(condition, detail):
    # Keep all checks active when Python runs with -O.
    if not condition:
        raise AssertionError(detail)


def ax_nodes(node):
    yield node
    for child in node.get("children", []):
        yield from ax_nodes(child)


def within(node, parent):
    return node["path"].startswith(parent["path"] + "/")


def texts_below(elements, parent):
    return [n["text"] for n in elements if within(n, parent) and n.get("text")]


def bounds_ok(name, node):
    for bounds in [node.get("rect")] + ([node["inkBounds"]] if "inkBounds" in node else []):
        require(isinstance(bounds, list) and len(bounds) == 4, (name, "missing bounds", bounds))
        x, y, w, h = bounds
        require(0 <= x and 0 <= y and x + w <= 1000 and y + h <= 720, (name, "outside viewport", bounds))


def visible_tasks(selected_filter):
    state = dict(FILTERS)[selected_filter]
    return [t for t in TASKS if state == "All" or t[3] == state]


def row_projection(page, selected_filter):
    if page == "overview":
        return [(key, name, [t[1], dict((a[0], a[1]) for a in AGENTS)[t[2]], t[3]])
                for (key, name), t in zip(ROWS[page], TASKS)]
    if page == "tasks":
        return [(key, name, [t[1], t[3]]) for key, name in ROWS[page]
                for t in visible_tasks(selected_filter) if key == "task-" + t[0]]
    if page == "agents":
        return [(key, name, list(a[1:])) for (key, name), a in zip(ROWS[page], AGENTS)]
    if page == "events":
        titles = dict((t[0], t[1]) for t in TASKS)
        return [(key, name, [f"#{n}", desc, titles[task]])
                for (key, name), (n, task, desc) in zip(ROWS[page], EVENTS)]
    return []


def detail_projection(page, selected):
    if page == "agents":
        result = [("detail-heading", "Agent details")]
        if not selected:
            return result + [("detail-placeholder", "Select an example agent to inspect its details.")]
        a = next(a for a in AGENTS if "agent-" + a[0] == selected)
        return result + [
            ("detail-name", a[1]), ("detail-id", f"Agent ID: {a[0]}"),
            ("detail-role", a[2]), ("detail-availability", f"Example availability: {a[3]}"),
            ("detail-count", f"Example tasks: {sum(t[2] == a[0] for t in TASKS)}"),
        ]
    if page == "tasks":
        result = [("detail-heading", "Task details")]
        if not selected:
            return result + [("detail-placeholder", "Select an example task to inspect its details.")]
        t = next(t for t in TASKS if "task-" + t[0] == selected)
        result += [
            ("detail-name", t[1]), ("detail-id", f"Task ID: {t[0]}"),
            ("detail-agent", f"Agent ID: {t[2]}"), ("detail-state", t[3]),
            ("detail-summary", t[4]), ("detail-source", "Synthetic fixture only; no task was executed."),
            ("related-heading", "Related events"),
        ]
        related = [(f"related-event-{n}", f"#{n} · {desc}") for n, task, desc in EVENTS if task == t[0]]
        return result + (related or [("related-events-empty", "No related example events.")])
    return []


def verify_tree(name, page, data, selected_filter="filter-all", selected=None, focus=None):
    elements = data["elements"]
    ax = list(ax_nodes(data["accessibility"]))
    by_key = lambda key: [n for n in elements if n.get("key") == key]
    ax_key = lambda key: [n for n in ax if n.get("key") == key]
    for key in ("navigation", "source-notice", "connection-disconnected", "real-operations-disabled", f"page-{page}"):
        require(len(by_key(key)) == 1, (name, "missing or duplicate", key))
    require(not any(by_key(f"page-{p}") for p in PAGES if p != page), (name, "stale page"))
    require([n.get("key") for n in elements if n["focused"]] == [focus or f"nav-{page}"], (name, "focus"))
    for key, value, role in (
        ("source-notice", "SYNTHETIC DEMO", "status"),
        ("connection-disconnected", "Manager not connected", "label"),
        ("real-operations-disabled", "Real operations unavailable", "label"),
    ):
        nodes = ax_key(key)
        require(len(nodes) == 1 and nodes[0].get("name") == value and nodes[0].get("role") == role,
                (name, "source", key, nodes))
    require("live-polite" in ax_key("source-notice")[0].get("states", []), (name, "source live"))
    root = by_key(f"page-{page}")[0]
    content = [n for n in elements if n is root or within(n, root)]
    require(all(not n["inert"] and not n.get("exiting", False) and n["opacity"] == 1.0 for n in content),
            (name, "stale or inert page"))
    if page == "overview":
        for node in content:
            if node.get("text"):
                require("inkBounds" in node, (name, "missing ink bounds", node["text"]))
                bounds_ok((name, node["text"]), node)
    rows = row_projection(page, selected_filter)
    row_key = re.compile(r"^(?:overview-task-demo-|agent-demo-|task-demo-|event-\d+$)")
    actual = [n for n in elements if isinstance(n.get("key"), str) and row_key.match(n["key"])]
    require([n["key"] for n in actual] == [r[0] for r in rows], (name, "render projection", actual))
    for node, (key, label, text_values) in zip(actual, rows):
        require(within(node, root), (name, "row outside active page", key))
        require(node.get("role") == "button" and node.get("focusable") and node.get("label") == label,
                (name, "row identity", key, node))
        require(texts_below(elements, node) == text_values, (name, "row text", key, texts_below(elements, node)))
        nodes = ax_key(key)
        require(len(nodes) == 1 and nodes[0].get("name") == label and nodes[0].get("role") == "button"
                and set(nodes[0].get("actions", [])) >= {"click", "focus"}, (name, "accessible row", key, nodes))
        bounds_ok((name, key), node)
        for child in elements:
            if within(child, node) and child.get("text"):
                if page == "overview":
                    require("inkBounds" in child, (name, key, "missing ink bounds"))
                bounds_ok((name, key, child["text"]), child)

    buttons = [(f"nav-{p}", p.capitalize()) for p in PAGES] + list(REFRESH)
    if page == "tasks":
        buttons += list(FILTERS)
    buttons += [(k, label) for k, label, _ in rows]
    actual_buttons = [(n.get("key"), n.get("name")) for n in ax if n.get("role") == "button"]
    require(actual_buttons == buttons, (name, "accessible buttons", actual_buttons, buttons))
    for key, _ in buttons:
        nodes = ax_key(key)
        require(len(nodes) == 1, (name, "duplicate button", key))
        if key.startswith(("nav-", "filter-", "agent-demo-", "task-demo-")):
            active = key == f"nav-{page}" or (page == "tasks" and key == selected_filter) or key == selected
            require(set(nodes[0].get("states", [])) & {"selected", "unselected"} ==
                    ({"selected"} if active else {"unselected"}), (name, key, "selection", nodes))

    details = detail_projection(page, selected)
    detail_prefixes = ("detail-", "related-")
    actual_details = [(n["key"], n.get("text")) for n in content
                      if isinstance(n.get("key"), str) and n["key"].startswith(detail_prefixes)]
    require(actual_details == details, (name, "detail projection", actual_details, details))
    for key, value in details:
        nodes = ax_key(key)
        require(len(nodes) == 1 and nodes[0].get("role") == "label" and nodes[0].get("name") == value,
                (name, "accessible detail", key, nodes))
    if page == "tasks":
        count = f"{len(visible_tasks(selected_filter))} shown / {len(TASKS)} total"
        require(by_key("results-count")[0].get("text") == count, (name, "count"))
        require(bool(by_key("results-empty")) == (not visible_tasks(selected_filter)), (name, "empty filter"))
    if page == "overview":
        require(by_key("fixture-time")[0].get("text") == "Source updated: 2026-12-09 08:00 UTC", (name, "source time"))
        local = by_key("local-load-time")[0].get("text")
        require(isinstance(local, str) and re.fullmatch(r"Local load: (?:unavailable|\d\d:\d\d:\d\d UTC)", local),
                (name, "local time", local))
        counts = by_key("overview-counts")[0]
        require(texts_below(elements, counts) == ["5", "Tasks", "3", "Agents", "3", "Events", "2", "Queued", "1", "Running", "2", "Succeeded"],
                (name, "counts"))
    if page in ("overview", "system"):
        for metric, value in METRICS:
            nodes = by_key("metric-" + metric)
            require(len(nodes) == 1 and texts_below(elements, nodes[0]) == [metric, value],
                    (name, "metric", metric))
            accessible = ax_key("metric-" + metric)
            require(len(accessible) == 1 and
                    [n.get("name") for n in ax_nodes(accessible[0]) if n.get("role") == "label"] == [metric, value],
                    (name, "accessible metric", metric))
    # Check all visible page text, including unkeyed labels, against the
    # fixed fixture. This rejects stale text even when it has no row key.
    expected_text = page_text(page, selected_filter, details)
    actual_text = [n["text"] for n in content if n.get("text")]
    if page == "overview":
        actual_text = [re.sub(r"^Local load: .*$", "Local load", s) for s in actual_text]
    require(actual_text == expected_text, (name, "render labels", actual_text, expected_text))
    ax_root = ax_key(f"page-{page}")[0]
    accessible_labels = [n.get("name") for n in ax_nodes(ax_root) if n.get("role") == "label"]
    plain_text = [n["text"] for n in content if n.get("text") and
                  not any(within(n, button) for button in content if button.get("role") == "button")]
    require(accessible_labels == plain_text, (name, "accessible labels", accessible_labels, plain_text))
    sidebar_labels = ["P", "PAP", "Workspace", "Manager not connected", "Real operations unavailable", "Demo controls"]
    all_labels = [n.get("name") for n in ax if n.get("role") == "label"]
    require(all_labels == sidebar_labels + plain_text, (name, "global accessible labels", all_labels))
    sidebar_text = ["P", "PAP", "Workspace"] + [p.capitalize() for p in PAGES] + [
        "SYNTHETIC DEMO", "Manager not connected", "Real operations unavailable", "Demo controls",
        *[label for _, label in REFRESH],
    ]
    require([n["text"] for n in elements if n.get("text") and not within(n, root)] == sidebar_text,
            (name, "global render labels"))


def page_text(page, selected_filter, details):
    result = [page.capitalize()]
    if page == "overview":
        result += ["5", "Tasks", "3", "Agents", "3", "Events", "2", "Queued", "1", "Running", "2", "Succeeded",
                   "Tasks", "Name", "Agent", "Status"]
    if page == "tasks":
        result += [label for _, label in FILTERS]
        result += [f"{len(visible_tasks(selected_filter))} shown / {len(TASKS)} total"]
        if not visible_tasks(selected_filter):
            result += ["No example tasks match this filter."]
    for _, _, labels in row_projection(page, selected_filter):
        result += labels
    if page in ("agents", "tasks"):
        result += [value for _, value in details]
    if page in ("overview", "system"):
        if page == "overview":
            result += ["Resources"]
        else:
            result += ["Synthetic resources", "Illustrative values · not device measurements"]
        result += [value for pair in METRICS for value in pair]
    if page == "overview":
        result += ["Source updated: 2026-12-09 08:00 UTC", "Local load"]
    if page == "events":
        result.insert(1, "Synthetic event stream")
    if page == "settings":
        result += ["Connection", "Manager not connected", "Real connection and execution controls are unavailable."]
    return result


def verify_case(name, page, actions, capture_at, selected_filter="filter-all", selected=None, focus=None):
    binary = ROOT / "target" / "debug" / "pap-rune-du0"
    script, tree, png = (OUT / f"{name}{suffix}" for suffix in ("-script.json", ".json", ".png"))
    script.write_text(json.dumps(actions))
    tree.unlink(missing_ok=True)
    png.unlink(missing_ok=True)
    run = subprocess.run(
        [str(binary), "--size", "1000x720", "--scale", "1", "--snap", str(png),
         "--tree", str(tree), "--script", str(script), "--at", str(capture_at)],
        cwd=ROOT, capture_output=True, text=True, timeout=60, check=False,
    )
    (OUT / f"{name}.log").write_text(run.stdout + run.stderr)
    require(run.returncode == 0, (name, run.returncode))
    verify_tree(name, page, json.loads(tree.read_text()), selected_filter, selected, focus)
    require(png.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"), (name, "PNG signature"))
    return {"status": "PASS", "tree_sha256": hashlib.sha256(tree.read_bytes()).hexdigest(),
            "png_sha256": hashlib.sha256(png.read_bytes()).hexdigest()}


def tap(key, time):
    return {"t": time, "type": "tap", "key": key, "hold": 0.03}


def main():
    OUT.mkdir(exist_ok=True)
    for receipt in ("navigation-result.json", "selection-result.json", "cross-link-result.json"):
        (OUT / receipt).unlink(missing_ok=True)
    results = {}
    for page in PAGES:
        results[page] = verify_case(page, page, [tap(f"nav-{page}", 0.1)], 0.4)
    actions = []
    for index, page in enumerate(("agents", "tasks", "system", "events", "settings", "overview"), 1):
        when = round(index * 0.1, 2)
        actions.append(tap(f"nav-{page}", when))
        results[f"rapid-{index}-{page}"] = verify_case(f"rapid-{index}-{page}", page, actions, round(when + 0.08, 2))
    (OUT / "navigation-result.json").write_text(json.dumps(results, indent=2) + "\n")
    print("DU0_SYNTHETIC_SIX_PAGE_HEADLESS=PASS")
    print("DU0_RAPID_NAVIGATION_AX_FOCUS=PASS")
    selections = {}
    for page, sequence in (
        ("agents", (("agent-demo-system", "filter-all", "agent-demo-system"),
                    ("agent-demo-brief", "filter-all", "agent-demo-brief"))),
        ("tasks", (("task-demo-report", "filter-all", "task-demo-report"),
                   ("filter-succeeded", "filter-succeeded", "task-demo-report"),
                   ("filter-running", "filter-running", None),
                   ("task-demo-backlog", "filter-running", "task-demo-backlog"),
                   ("filter-outcome-unknown", "filter-outcome-unknown", None),
                   ("filter-queued", "filter-queued", None), ("filter-all", "filter-all", None))),
    ):
        actions = [tap(f"nav-{page}", 0.1)]
        for index, (key, selected_filter, selected) in enumerate(sequence, 1):
            when = round(0.1 + index * 0.3, 2)
            actions.append(tap(key, when))
            name = f"select-{index}-{key}"
            selections[name] = verify_case(name, page, actions, round(when + 0.25, 2), selected_filter, selected, key)
    (OUT / "selection-result.json").write_text(json.dumps(selections, indent=2) + "\n")
    print("DU1_SELECTION_FILTER_HEADLESS=PASS")
    links = {}
    for name, actions, selected, selected_filter in (
        ("overview-link", [tap("nav-tasks", 0.1), tap("filter-running", 0.4), tap("nav-overview", 0.7),
                           tap("overview-task-demo-report", 1.0)], "task-demo-report", "filter-all"),
        ("event-link", [tap("nav-events", 0.1), tap("event-2", 0.4)], "task-demo-backlog", "filter-all"),
        ("matching-filter-link", [tap("nav-tasks", 0.1), tap("filter-succeeded", 0.4),
                                  tap("nav-overview", 0.7), tap("overview-task-demo-report", 1.0)],
         "task-demo-report", "filter-succeeded"),
    ):
        links[name] = verify_case(name, "tasks", actions, 1.3 if len(actions) > 2 else 0.7,
                                  selected_filter, selected, selected)
    (OUT / "cross-link-result.json").write_text(json.dumps(links, indent=2) + "\n")
    print("WORKBENCH_TASK_LINKS_HEADLESS=PASS")


if __name__ == "__main__":
    main()
