#!/usr/bin/env bash
# D1 smoke: start only a private Xvfb display and the synthetic desktop app.
set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
binary=$(realpath -- "${1:-$root/target/debug/pap-desktop}")
evidence=$(realpath -m -- "${2:-$root/target/d1-evidence}")
mkdir -p "$evidence"
test -x "$binary"
for tool in Xvfb xvfb-run xdotool import convert identify compare; do
    command -v "$tool" >/dev/null
done

# Test both supported package layouts before starting any window.
# shellcheck source=lavapipe.sh
source "$root/scripts/lavapipe.sh"
test_lavapipe_resolution
icd=$(resolve_lavapipe_icd /usr/share/vulkan/icd.d "$(uname -m)")
printf '%s\n' "$icd" > "$evidence/lavapipe-icd.txt"

# No external display, network listener, real account or service is used.
xvfb-run -a -s '-screen 0 1440x1000x24 -nolisten tcp' bash -s -- "$binary" "$evidence" "$icd" <<'SMOKE'
set -euo pipefail
binary=$1
evidence=$2
runtime=$(mktemp -d)
chmod 700 "$runtime"
export XDG_RUNTIME_DIR="$runtime"
unset WAYLAND_DISPLAY
export WGPU_BACKEND=vulkan
unset VK_ICD_FILENAMES
export VK_DRIVER_FILES="$3"
[[ -f "$VK_DRIVER_FILES" && -r "$VK_DRIVER_FILES" ]]
"$binary" >"$evidence/window.log" 2>&1 &
pid=$!
cleanup() {
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    rmdir "$runtime" 2>/dev/null || true
}
trap cleanup EXIT

win=""
for _ in $(seq 1 60); do
    if ! kill -0 "$pid" 2>/dev/null; then
        cat "$evidence/window.log"
        exit 1
    fi
    win=$(xdotool search --onlyvisible --name '^Personal Agent Platform - Synthetic Demo$' 2>/dev/null | head -n 1 || true)
    if test -n "$win"; then
        break
    fi
    sleep .25
done
test -n "$win" || { cat "$evidence/window.log"; exit 1; }
sleep 1
xdotool getwindowgeometry --shell "$win" > "$evidence/window-geometry.txt"
grep -qx WIDTH=1100 "$evidence/window-geometry.txt"
grep -qx HEIGHT=760 "$evidence/window-geometry.txt"

capture() {
    local page=$1
    import -window "$win" "$evidence/$page.png"
    # Ignore the sidebar hover state when comparing rendered page content.
    convert "$evidence/$page.png" -crop 888x760+212+0 +repage "RGB:$evidence/$page.rgb"
}

capture overview
# These coordinates match the fixed 1100x760 D1 window and six navigation rows.
for entry in agents:182 tasks:222 system:262 events:302 settings:342 overview-return:142; do
    page=${entry%%:*}
    y=${entry##*:}
    xdotool mousemove --window "$win" 104 "$y" click 1
    sleep .6
    capture "$page"
    kill -0 "$pid"
done

# Each page must produce a distinct body; navigating back must restore it.
for page in agents tasks system events settings; do
    if cmp -s "$evidence/overview.rgb" "$evidence/$page.rgb"; then
        echo "Navigation did not change the body: $page" >&2
        exit 1
    fi
done
test "$(sha256sum "$evidence/overview.rgb" "$evidence/agents.rgb" "$evidence/tasks.rgb" "$evidence/system.rgb" "$evidence/events.rgb" "$evidence/settings.rgb" | awk '{print $1}' | sort -u | wc -l)" -eq 6
cmp "$evidence/overview.rgb" "$evidence/overview-return.rgb"
rm -- "$evidence/"{overview,agents,tasks,system,events,settings,overview-return}.rgb
identify -format '%f %wx%h\n' "$evidence/"{overview,agents,tasks,system,events,settings,overview-return}.png
printf 'D1_NATIVE_WINDOW_NAVIGATION=PASS\n' | tee "$evidence/smoke-result.txt"

# D2 uses the same owned window. Move the pointer out of the content before
# captures so hover styling is not confused with a successful state change.
capture_d2() {
    local name=$1
    xdotool mousemove --window "$win" 100 680
    sleep .12
    import -window "$win" "$evidence/$name.png"
    convert "$evidence/$name.png" -crop 888x510+212+250 +repage "RGB:$evidence/$name.rgb"
    convert "$evidence/$name.png" -crop 285x452+791+308 +repage "RGB:$evidence/$name-detail.rgb"
    kill -0 "$pid"
}

click_at() {
    xdotool mousemove --window "$win" "$1" "$2" click 1
}

different() {
    if cmp -s "$1" "$2"; then
        printf 'Expected a visible state change: %s vs %s\n' "$1" "$2" >&2
        exit 1
    fi
}

# Task details, exact-state filtering, deselection and the no-match state.
click_at 104 222
sleep .4
capture_d2 d2-tasks-all
click_at 500 410
capture_d2 d2-task-detail
different "$evidence/d2-tasks-all-detail.rgb" "$evidence/d2-task-detail-detail.rgb"
click_at 320 276
capture_d2 d2-queued
different "$evidence/d2-tasks-all.rgb" "$evidence/d2-queued.rgb"
cmp "$evidence/d2-tasks-all-detail.rgb" "$evidence/d2-queued-detail.rgb"
click_at 500 410
capture_d2 d2-queued-selected
different "$evidence/d2-queued-detail.rgb" "$evidence/d2-queued-selected-detail.rgb"
click_at 640 276
capture_d2 d2-no-match
different "$evidence/d2-queued.rgb" "$evidence/d2-no-match.rgb"
cmp "$evidence/d2-tasks-all-detail.rgb" "$evidence/d2-no-match-detail.rgb"
click_at 255 276
capture_d2 d2-filter-reset
cmp "$evidence/d2-tasks-all.rgb" "$evidence/d2-filter-reset.rgb"

# Agent selection changes the right-hand detail panel.
click_at 104 182
sleep .4
capture_d2 d2-agents-all
click_at 500 318
capture_d2 d2-agent-detail
different "$evidence/d2-agents-all-detail.rgb" "$evidence/d2-agent-detail-detail.rgb"

# The asynchronous refresh must display an intermediate state, remove the
# previous snapshot, support empty/error fixtures and recover to the original
# task body. The clock label is outside the compared body.
click_at 104 222
sleep .4
click_at 430 185
# The first capture can race the native repaint. Retry only while the
# rendered body is still exactly the old task list. Never accept the
# settled empty state as Loading: the distinct-state assertion below
# remains mandatory. Keep the retry bounded; a missing transition fails.
loading_observed=0
for _ in 1 2 3 4; do
    capture_d2 d2-loading
    if ! cmp -s "$evidence/d2-tasks-all.rgb" "$evidence/d2-loading.rgb"; then
        loading_observed=1
        break
    fi
done
test "$loading_observed" -eq 1 || {
    printf 'Loading repaint not observed within four captures\n' >&2
    exit 1
}
sleep 1
capture_d2 d2-empty
different "$evidence/d2-tasks-all.rgb" "$evidence/d2-loading.rgb"
different "$evidence/d2-loading.rgb" "$evidence/d2-empty.rgb"
different "$evidence/d2-no-match.rgb" "$evidence/d2-empty.rgb"

click_at 545 185
sleep 1
capture_d2 d2-error
different "$evidence/d2-empty.rgb" "$evidence/d2-error.rgb"
different "$evidence/d2-loading.rgb" "$evidence/d2-error.rgb"
click_at 300 185
sleep 1
capture_d2 d2-recovered
cmp "$evidence/d2-tasks-all.rgb" "$evidence/d2-recovered.rgb"

# Two rapidly superseding refresh requests: the newest error must win.
click_at 430 185
click_at 545 185
sleep 1
capture_d2 d2-latest-error
cmp "$evidence/d2-error.rgb" "$evidence/d2-latest-error.rgb"
click_at 300 185
sleep 1
capture_d2 d2-final
cmp "$evidence/d2-tasks-all.rgb" "$evidence/d2-final.rgb"
rm -- "$evidence"/d2-*.rgb
identify -format '%f %wx%h\n' "$evidence"/d2-*.png
printf 'D2_NATIVE_INTERACTION=PASS\n' | tee -a "$evidence/smoke-result.txt"
SMOKE
