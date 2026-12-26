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
ROW_PREFIXES = ("fixture-time", "overview-", "agent-", "task-", "metric-", "event-", "settings-")
COMMON = {"source-notice", "connection-disconnected", "real-operations-disabled", "navigation"}


def ax_nodes(node):
    yield node
    for child in node.get("children", []):
        yield from ax_nodes(child)


def require(condition, detail):
    if not condition:
        raise AssertionError(detail)


def verify_projection(name, page, elements, labels):
    """Check the entire fixed fixture in both trees, not only a representative row."""
    actual = tuple(
        (node["key"], node.get("text"))
        for node in elements
        if isinstance(node.get("key"), str) and node["key"].startswith(ROW_PREFIXES)
    )
    expected = ROWS[page]
    require(actual == expected, (name, "render projection", expected, actual))
    all_row_labels = {label for rows in ROWS.values() for _, label in rows}
    expected_labels = tuple(label for _, label in expected)
    rendered_labels = tuple(node.get("text") for node in elements if node.get("text") in all_row_labels)
    require(rendered_labels == expected_labels, (name, "render labels", rendered_labels))
    projected_labels = tuple(label for label in labels if label in all_row_labels)
    require(projected_labels == expected_labels, (name, "accessible projection", projected_labels))


def verify_tree(name, page, data):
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
    require([node.get("key") for node in elements if node["focused"]] == [f"nav-{page}"], name)
    ax = list(ax_nodes(data["accessibility"]))
    labels = [node.get("name") for node in ax if node.get("role") == "label"]
    verify_projection(name, page, elements, labels)
    require(all(node in content for node in elements
                if isinstance(node.get("key"), str) and node["key"].startswith(ROW_PREFIXES)),
            (name, "row outside active page"))
    require({"Manager not connected", "Real operations unavailable"} <= set(labels), (name, labels))
    require(any(node.get("role") == "status" and node.get("name") == "SYNTHETIC DEMO"
                for node in ax), name)
    require(sorted(node.get("name") for node in ax if node.get("role") == "button") ==
            sorted(p.capitalize() for p in PAGES), name)

    local_load = [node.get("text") for node in elements if node.get("key") == "local-load-time"]
    if page == "overview":
        require(len(local_load) == 1 and isinstance(local_load[0], str)
                and re.fullmatch(r"Local load: (?:unavailable|[0-9]+ UTC epoch seconds)", local_load[0])
                and local_load[0] in labels, name)
    else:
        require(not local_load, name)


def verify_case(name, page, actions, capture_at):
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
    verify_tree(name, page, data)
    require(png.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"), (name, "PNG signature"))
    return {
        "status": "PASS",
        "tree_sha256": hashlib.sha256(tree.read_bytes()).hexdigest(),
        "png_sha256": hashlib.sha256(png.read_bytes()).hexdigest(),
    }


def main():
    OUT.mkdir(exist_ok=True)
    (OUT / "navigation-result.json").unlink(missing_ok=True)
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


if __name__ == "__main__":
    main()
