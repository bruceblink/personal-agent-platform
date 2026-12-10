#!/usr/bin/env bash
# D3 actual-window acceptance in a private Xvfb display, using only generated
# synthetic SQLite files. The separately built fixture generator writes a new
# temporary directory; the desktop itself must never change its contents.
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
binary=$(realpath -- "${1:-$root/target/debug/pap-desktop}")
generator=$(realpath -- "${2:-$root/target/debug/examples/history_fixture}")
evidence=$(realpath -m -- "${3:-$root/target/d3-evidence}")
mkdir -p "$evidence"
test -x "$binary" && test -x "$generator"
for tool in Xvfb xvfb-run xdotool import convert identify sha256sum; do command -v "$tool" >/dev/null; done
source "$root/scripts/lavapipe.sh"
icd=$(resolve_lavapipe_icd /usr/share/vulkan/icd.d "$(uname -m)")
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
"$generator" "$scratch/data"
hashes() {
    (cd "$scratch/data"; find . -maxdepth 1 -type f -print0 | sort -z | xargs -0 sha256sum)
}
hashes > "$evidence/fixture-before.sha256"
# Invalid arguments must fail before the GUI is opened or any file is read.
set +e
"$binary" --snapshot "$scratch/data/must-not-exist" --limit 0 > "$evidence/invalid-args.log" 2>&1
status=$?
set -e
test "$status" -eq 2
test ! -e "$scratch/data/must-not-exist"
xvfb-run -a -s '-screen 0 1440x1000x24 -nolisten tcp' bash -s -- "$binary" "$scratch/data" "$evidence" "$icd" <<'SMOKE'
set -euo pipefail
binary=$1
data=$2
evidence=$3
runtime=$(mktemp -d)
chmod 700 "$runtime"
export XDG_RUNTIME_DIR="$runtime"
unset WAYLAND_DISPLAY VK_ICD_FILENAMES
export WGPU_BACKEND=vulkan VK_DRIVER_FILES="$4"
pid=""
win=""
stop() {
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        pid=""
    fi
}
cleanup() { stop; rmdir "$runtime" 2>/dev/null || true; }
trap cleanup EXIT

start() {
    local name=$1
    shift
    stop
    "$binary" "$@" > "$evidence/$name.log" 2>&1 &
    pid=$!
    win=""
    for _ in $(seq 1 60); do
        kill -0 "$pid" || { cat "$evidence/$name.log"; exit 1; }
        win=$(xdotool search --onlyvisible --pid "$pid" --name '^Personal Agent Platform$' 2>/dev/null | head -1 || true)
        [[ -z "$win" ]] || break
        sleep .25
    done
    test -n "$win"
    sleep 1
    xdotool getwindowgeometry --shell "$win" | grep -qx WIDTH=1100
    xdotool getwindowgeometry --shell "$win" | grep -qx HEIGHT=760
}

click() {
    xdotool mousemove --window "$win" "$1" "$2" click 1
    xdotool mousemove --window "$win" 100 680
}

capture() {
    local name=$1
    kill -0 "$pid"
    import -window "$win" "$evidence/$name.png"
    # Exclude the toolbar and source banner; compare actual page body.
    convert "$evidence/$name.png" -crop 888x510+212+250 +repage "RGB:$evidence/$name.rgb"
    # Source label plus disconnected indicator in the top-right and sidebar.
    convert "$evidence/$name.png" -crop 230x42+855+10 +repage "RGB:$evidence/$name-source.rgb"
}
different() {
    if cmp -s "$evidence/$1.rgb" "$evidence/$2.rgb"; then
        printf 'Expected different historical views: %s vs %s\n' "$1" "$2" >&2
        exit 1
    fi
}
# Require a changed body that is stable across two captures, rather than
# pretending a fixed sleep proves the UI read has completed.
changed() {
    local before=$1 name=$2
    for _ in $(seq 1 10); do
        sleep .25
        capture "$name"
        if ! cmp -s "$evidence/$before.rgb" "$evidence/$name.rgb"; then
            sleep .25
            capture "$name-check"
            if cmp -s "$evidence/$name.rgb" "$evidence/$name-check.rgb"; then
                return
            fi
        fi
    done
    printf 'Expected changed, stable view: %s -> %s\n' "$before" "$name" >&2
    exit 1
}

start valid --snapshot "$data/image.sqlite3" --task task-1 --limit 2
click 104 222
sleep .4
capture task-idle
click 305 185
changed task-idle task-1
click 104 302
sleep .5
capture events-first
different task-1 events-first
click 445 185
changed events-first events-next
# Page two refers to task-2. Inspecting its event navigates to the task detail.
click 300 390
changed events-next task-2
different task-1 task-2
click 104 302
sleep .5
capture events-after-detail
cmp "$evidence/events-next.rgb" "$evidence/events-after-detail.rgb"
click 575 185
changed events-next events-reset
cmp "$evidence/events-first.rgb" "$evidence/events-reset.rgb"
# Source switching must not substitute demo data after a historical failure.
click 700 185
sleep .5
capture demo-overview
if cmp -s "$evidence/events-reset-source.rgb" "$evidence/demo-overview-source.rgb"; then
    printf 'Source badge did not change when switching to demo\n' >&2; exit 1
fi
click 104 342
sleep .5
capture demo-settings
# The historical source button is rendered in the Settings panel.
click 650 496
sleep .5
capture history-return
cmp "$evidence/events-reset-source.rgb" "$evidence/history-return-source.rgb"
click 104 302
sleep .5
capture events-return
cmp "$evidence/events-first.rgb" "$evidence/events-return.rgb"

start missing --snapshot "$data/absent.sqlite3"
capture missing-idle
click 305 185
changed missing-idle missing-error
cmp "$evidence/events-reset-source.rgb" "$evidence/missing-error-source.rgb"
different demo-overview missing-error
test ! -e "$data/absent.sqlite3"
# Retry must retain the explicit source and produce the same stable error body.
click 305 185
sleep .8
capture missing-retry
cmp "$evidence/missing-error.rgb" "$evidence/missing-retry.rgb"

start bad-task --snapshot "$data/image.sqlite3" --task missing --limit 2
click 104 302
sleep .4
capture bad-task-idle
click 305 185
changed bad-task-idle bad-task-error
click 575 185
changed bad-task-error bad-task-recovered
cmp "$evidence/events-first.rgb" "$evidence/bad-task-recovered.rgb"

start empty --snapshot "$data/empty.sqlite3" --limit 2
click 104 302
sleep .4
capture empty-idle
click 305 185
changed empty-idle empty-page
different events-first empty-page
different missing-error empty-page
# Next-page control is disabled when there is no next cursor.
click 445 185
sleep .5
capture empty-next-disabled
cmp "$evidence/empty-page.rgb" "$evidence/empty-next-disabled.rgb"

start corrupt --snapshot "$data/corrupt.sqlite3"
capture corrupt-idle
click 305 185
changed corrupt-idle corrupt-error
different missing-error corrupt-error
cmp "$evidence/missing-error-source.rgb" "$evidence/corrupt-error-source.rgb"

start live-wal --snapshot "$data/live.sqlite3"
capture wal-idle
click 305 185
changed wal-idle wal-error
different corrupt-error wal-error
cmp "$evidence/missing-error-source.rgb" "$evidence/wal-error-source.rgb"

start unconfigured --history
capture no-config
click 305 185
sleep .5
capture no-config-disabled
cmp "$evidence/no-config.rgb" "$evidence/no-config-disabled.rgb"
different missing-error no-config
cmp "$evidence/events-reset-source.rgb" "$evidence/no-config-source.rgb"
stop
rm -- "$evidence"/*.rgb
SMOKE
hashes > "$evidence/fixture-after.sha256"
cmp "$evidence/fixture-before.sha256" "$evidence/fixture-after.sha256"
printf 'D3_NATIVE_HISTORY_INTERACTION=PASS\nD3_FIXTURE_BYTES_UNCHANGED=PASS\n' | tee "$evidence/smoke-result.txt"
