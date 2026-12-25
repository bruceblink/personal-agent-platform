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


def main():
    OUT.mkdir(exist_ok=True)
    binary = ROOT / "target" / "debug" / "pap-rune-du0"
    results = {}
    for page, expected in PAGES.items():
        script = OUT / f"{page}-script.json"
        tree = OUT / f"{page}.json"
        png = OUT / f"{page}.png"
        script.write_text(json.dumps([{"t": 0.1, "type": "tap", "key": f"nav-{page}"}]))
        run = subprocess.run(
            [str(binary), "--size", "1000x720", "--scale", "1", "--snap", str(png),
             "--tree", str(tree), "--script", str(script), "--at", "0.4"],
            cwd=ROOT, capture_output=True, text=True, timeout=60, check=False,
        )
        (OUT / f"{page}.log").write_text(run.stdout + run.stderr)
        assert run.returncode == 0, (page, run.returncode)
        data = json.loads(tree.read_text())
        keys = {node["key"] for node in data.get("elements", []) if isinstance(node.get("key"), str)}
        assert COMMON | {f"nav-{p}" for p in PAGES} | {f"page-{page}"} <= keys, (page, keys)
        assert not ({f"page-{p}" for p in PAGES if p != page} & keys), (page, keys)
        assert all(any(k.startswith(prefix) for k in keys) for prefix in expected), (page, keys)
        elements = data["elements"]
        texts = {node.get("text") for node in elements if isinstance(node.get("text"), str)}
        assert set(TEXT[page]) <= texts, (page, texts)
        assert {"Manager not connected", "Real operations unavailable"} <= texts
        notice = next(node for node in elements if node.get("key") == "source-notice")
        assert notice.get("label") == "SYNTHETIC DEMO" and notice.get("role") == "status"
        assert png.read_bytes().startswith(b"\x89PNG\r\n\x1a\n")
        results[page] = {
            "status": "PASS",
            "tree_sha256": hashlib.sha256(tree.read_bytes()).hexdigest(),
            "png_sha256": hashlib.sha256(png.read_bytes()).hexdigest(),
        }
    (OUT / "navigation-result.json").write_text(json.dumps(results, indent=2) + "\n")
    print("DU0_SYNTHETIC_SIX_PAGE_HEADLESS=PASS")


if __name__ == "__main__":
    main()
