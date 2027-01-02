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
for tool in Xvfb xvfb-run xdpyinfo timeout xdotool import convert identify sha256sum; do command -v "$tool" >/dev/null; done
source "$root/scripts/lavapipe.sh"
icd=$(resolve_lavapipe_icd /usr/share/vulkan/icd.d "$(uname -m)")
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
"$generator" "$scratch/data" | tee "$evidence/fixture-preflight.log"
grep -q '^D3_WAL_FIXTURE_PREFLIGHT=PASS header=2,2 sidecar_header=1,1 wal_bytes=[0-9][0-9]*$' "$evidence/fixture-preflight.log"
# The generator verifies 128 + 2 event IDs through the read-only backend.
"$generator" --full-page "$scratch/full" > "$evidence/full-preflight.log"
mv "$scratch/full/image.sqlite3" "$scratch/data/full.sqlite3"
# Verify the actual bytes again outside the fixture generator. WAL header and
# rollback image with a genuine nonempty WAL sidecar exercise separate gates.
test "$(od -An -tu1 -j18 -N2 "$scratch/data/wal-header.sqlite3" | xargs)" = "2 2"
test "$(od -An -tu1 -j18 -N2 "$scratch/data/wal-sidecar.sqlite3" | xargs)" = "1 1"
test "$(stat -c %s "$scratch/data/wal-sidecar.sqlite3-wal")" -gt 32
for suffix in -wal -shm -journal; do test ! -e "$scratch/data/wal-header.sqlite3$suffix"; done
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
# This suite repeatedly disconnects the last X client. Keep our private
# X server alive without a reset between independent application processes.
# Record Xvfb diagnostics; never retry a failed app or suppress assertions.
xvfb-run -a -e "$evidence/xvfb.log" -s '-screen 0 1440x1000x24 -nolisten tcp -noreset' bash -s -- "$binary" "$scratch/data" "$evidence" "$icd" <<'SMOKE'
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

wait_display() {
    local scenario=$1
    for _ in $(seq 1 20); do
        if timeout 2s xdpyinfo > /dev/null 2>> "$evidence/x11-readiness.log"; then
            printf 'D3_X11_READY=%s\n' "$scenario" | tee -a "$evidence/x11-readiness.log"
            return 0
        fi
        sleep .1
    done
    printf 'Private X server not ready for %s\n' "$scenario" >&2
    return 1
}

start() {
    local name=$1
    shift
    stop
    # Readiness is checked before the only launch attempt for this scenario.
    # If the app later exits or cannot create its window, fail the entire suite.
    wait_display "$name"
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

# Completion evidence is emitted only after HistorySession accepts the result.
# Pixel changes alone cannot prove that a negative input was rejected.
outcome() {
    local name=$1 expected=$2 count=$3 actual
    for _ in $(seq 1 20); do
        actual=$(grep -c '^PAP_HISTORY_READ=' "$evidence/$name.log" || true)
        if [[ "$actual" -ge "$count" ]]; then
            test "$actual" -eq "$count"
            test "$(grep '^PAP_HISTORY_READ=' "$evidence/$name.log" | tail -1)" = "PAP_HISTORY_READ=$expected"
            return
        fi
        sleep .1
    done
    printf 'Missing completion %s #%s in %s.log\n' "$expected" "$count" "$name" >&2
    cat "$evidence/$name.log" >&2
    exit 1
}

start valid --snapshot "$data/image.sqlite3" --task task-1 --limit 2
click 104 222
sleep .4
capture task-idle
click 305 185
outcome valid READY 1
changed task-idle task-1
click 104 302
sleep .5
capture events-first
different task-1 events-first
click 445 185
outcome valid READY 2
changed events-first events-next
# Page two refers to task-2. Inspecting its event navigates to the task detail.
click 300 390
outcome valid READY 3
changed events-next task-2
different task-1 task-2
click 104 302
sleep .5
capture events-after-detail
cmp "$evidence/events-next.rgb" "$evidence/events-after-detail.rgb"
click 575 185
outcome valid READY 4
changed events-next events-reset
cmp "$evidence/events-first.rgb" "$evidence/events-reset.rgb"
# Source switching must be explicit and preserve the separate historical state.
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

# Same synthetic DU2 corpus as the Rune comparison. Check the GPUI window,
# including disabled next-page behavior at the terminal cursor.
start full --snapshot "$data/full.sqlite3" --task task-1 --limit 128
click 104 302
sleep .5
capture full-idle
click 305 185
outcome full READY 1
changed full-idle full-first
click 445 185
outcome full READY 2
changed full-first full-last
click 445 185
sleep .5
capture full-end
cmp "$evidence/full-last.rgb" "$evidence/full-end.rgb"
click 575 185
outcome full READY 3
changed full-last full-reset
cmp "$evidence/full-first.rgb" "$evidence/full-reset.rgb"
test "$(grep -c '^PAP_HISTORY_READ=' "$evidence/full.log")" -eq 3

start missing --snapshot "$data/absent.sqlite3"
capture missing-idle
click 305 185
outcome missing FAILED:SnapshotMissing 1
changed missing-idle missing-error
cmp "$evidence/events-reset-source.rgb" "$evidence/missing-error-source.rgb"
different demo-overview missing-error
test ! -e "$data/absent.sqlite3"
# Retry must retain the explicit source and produce the same stable error body.
click 305 185
sleep .8
outcome missing FAILED:SnapshotMissing 2
capture missing-retry
cmp "$evidence/missing-error.rgb" "$evidence/missing-retry.rgb"

start bad-task --snapshot "$data/image.sqlite3" --task missing --limit 2
click 104 302
sleep .4
capture bad-task-idle
click 305 185
outcome bad-task FAILED:TaskMissing 1
changed bad-task-idle bad-task-error
click 575 185
outcome bad-task READY 2
changed bad-task-error bad-task-recovered
cmp "$evidence/events-first.rgb" "$evidence/bad-task-recovered.rgb"

start empty --snapshot "$data/empty.sqlite3" --limit 2
click 104 302
sleep .4
capture empty-idle
click 305 185
outcome empty READY 1
changed empty-idle empty-page
different events-first empty-page
different missing-error empty-page
# Next-page control is disabled when there is no next cursor.
click 445 185
sleep .5
capture empty-next-disabled
cmp "$evidence/empty-page.rgb" "$evidence/empty-next-disabled.rgb"
test "$(grep -c '^PAP_HISTORY_READ=' "$evidence/empty.log")" -eq 1

start corrupt --snapshot "$data/corrupt.sqlite3"
capture corrupt-idle
click 305 185
outcome corrupt FAILED:SnapshotCorrupt 1
changed corrupt-idle corrupt-error
different missing-error corrupt-error
cmp "$evidence/missing-error-source.rgb" "$evidence/corrupt-error-source.rgb"

start wal-header --snapshot "$data/wal-header.sqlite3"
capture wal-idle
click 305 185
outcome wal-header FAILED:SnapshotUnsupported 1
changed wal-idle wal-error
different corrupt-error wal-error
cmp "$evidence/missing-error-source.rgb" "$evidence/wal-error-source.rgb"

start wal-sidecar --snapshot "$data/wal-sidecar.sqlite3"
capture sidecar-idle
click 305 185
outcome wal-sidecar FAILED:SnapshotUnsupported 1
changed sidecar-idle sidecar-error
cmp "$evidence/wal-error.rgb" "$evidence/sidecar-error.rgb"
cmp "$evidence/wal-error-source.rgb" "$evidence/sidecar-error-source.rgb"
printf 'D3_WAL_HEADER_REJECTED=PASS\nD3_WAL_SIDECAR_REJECTED=PASS\n' > "$evidence/wal-result.txt"

start unconfigured --history
capture no-config
click 305 185
sleep .5
capture no-config-disabled
cmp "$evidence/no-config.rgb" "$evidence/no-config-disabled.rgb"
! grep -q '^PAP_HISTORY_READ=' "$evidence/unconfigured.log"
different missing-error no-config
cmp "$evidence/events-reset-source.rgb" "$evidence/no-config-source.rgb"
stop
wait_display final-disconnect
printf 'D3_X11_REPEATED_LAUNCH=PASS\n' > "$evidence/x11-result.txt"
rm -- "$evidence"/*.rgb
SMOKE
hashes > "$evidence/fixture-after.sha256"
cmp "$evidence/fixture-before.sha256" "$evidence/fixture-after.sha256"
cat "$evidence/wal-result.txt" "$evidence/x11-result.txt"
printf 'D3_NATIVE_HISTORY_INTERACTION=PASS\nD3_FIXTURE_BYTES_UNCHANGED=PASS\n' | tee "$evidence/smoke-result.txt"
