#!/usr/bin/env python3
"""Synthetic, headless-only DU0 navigation evidence."""
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "evidence"
PAGES = {
    "overview": ("overview-counts", "overview-states"),
    "agents": ("agent-",),
    "tasks": ("task-",),
    "system": ("metric-",),
    "events": ("event-",),
    "settings": ("settings-unavailable",),
}
TEXT = {
    "overview": ("Agents: 3 | Tasks: 5 | Events: 3", "Queued: 2 | Running: 1 | Succeeded: 2"),
    "agents": ("Daily Brief | Work preparation | Ready",),
    "tasks": ("Morning preparation report | Succeeded",),
    "system": ("CPU: 24% (synthetic)",),
    "events": ("1 | demo-system-overview | Example task queued",),
    "settings": ("No real connection or execution controls in DU0",),
}
COMMON = {"source-notice", "connection-disconnected", "real-operations-disabled", "navigation"}


def ax_nodes(node):
    yield node
    for child in node.get("children", []):
        yield from ax_nodes(child)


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
    assert run.returncode == 0, (name, run.returncode)
    data = json.loads(tree.read_text())
    elements = data["elements"]
    keys = {node["key"] for node in elements if isinstance(node.get("key"), str)}
    assert COMMON | {f"nav-{p}" for p in PAGES} | {f"page-{page}"} <= keys, (name, keys)
    assert not ({f"page-{p}" for p in PAGES if p != page} & keys), (name, keys)
    assert all(any(k.startswith(prefix) for k in keys) for prefix in PAGES[page]), (name, keys)
    texts = {node.get("text") for node in elements if isinstance(node.get("text"), str)}
    assert set(TEXT[page]) <= texts, (name, texts)
    assert {"Manager not connected", "Real operations unavailable"} <= texts
    notice = next(node for node in elements if node.get("key") == "source-notice")
    assert notice.get("label") == "SYNTHETIC DEMO" and notice.get("role") == "status"
    assert png.read_bytes().startswith(b"\x89PNG\r\n\x1a\n")

    # Require exactly one whole, interactive page, no exiting content and focus on
    # the navigation control that performed the switch. Check actual AX semantics too.
    roots = [node for node in elements if node.get("key") in {f"page-{p}" for p in PAGES}]
    assert len(roots) == 1 and roots[0]["key"] == f"page-{page}", (name, roots)
    root = roots[0]
    content = [node for node in elements if node["path"] == root["path"] or
               node["path"].startswith(root["path"] + "/")]
    assert content and all(not node["inert"] and not node.get("exiting", False)
                           and node["opacity"] == 1.0 for node in content), (name, content)
    assert [node.get("key") for node in elements if node["focused"]] == [f"nav-{page}"], name
    ax = list(ax_nodes(data["accessibility"]))
    labels = {node.get("name") for node in ax if node.get("role") == "label"}
    old_text = {text for other in PAGES if other != page for text in TEXT[other]}
    assert set(TEXT[page]) <= labels, (name, labels)
    assert not (old_text & (labels | texts)), (name, labels, texts)
    assert {"Manager not connected", "Real operations unavailable"} <= labels, (name, labels)
    assert any(node.get("role") == "status" and node.get("name") == "SYNTHETIC DEMO"
               for node in ax), name
    assert {node.get("name") for node in ax if node.get("role") == "button"} == {
        p.capitalize() for p in PAGES
    }, name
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
