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
SMOKE
