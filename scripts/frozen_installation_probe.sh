#!/usr/bin/env bash
# Trusted reviewed-main disposable CI only. Starts one fixed no-account App Server smoke probe.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
if [[ $# != 3 || $(id -u) != 0 ]]; then
    printf 'Usage (trusted disposable CI): sudo %s VERIFIED_ARCHIVE COMPILED_NAMESPACE_PROBE COMPILED_INSTALLATION_PROBE\n' "$0" >&2
    exit 2
fi
archive=$(realpath -- "$1")
scope=$(realpath -- "$2")
binary=$(realpath -- "$3")
[[ -f "$archive" && -x "$scope" && -x "$binary" ]]
baseline=$("$scope" --capture)
outer=$("$scope" --capture-root)
[[ "$baseline" == pap-ns-v1\ * && "$outer" == pap-root-v1\ * ]]
state=$(mktemp -d /tmp/pap-frozen-install.XXXXXXXX)
mkdir -m 0700 "$state/root"
trap 'rmdir -- "$state/root" "$state"' EXIT
# Actual namespace creation before mount; no host fallback. The private
# PID view permits the Rust probe to prove PID1 before any pivot/remount.
# Bound both the fixed wrong-gate rejection and normal App Server acceptance.
timeout --signal=TERM --kill-after=5s 420s \
    env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 \
    unshare --mount --propagation private --net --pid --ipc --uts --fork --kill-child=KILL --mount-proc \
    /bin/bash -ceu '
        archive=$1
        binary=$2
        scope=$3
        root=$4/root
        baseline=$5
        outer=$6
        [[ $(id -u) == 0 && "$("$scope" --capture)" != "$baseline" ]]
        [[ -d "$root" && ! -L "$root" && -z $(ls -A -- "$root") ]]
        mount -t tmpfs -o mode=0755,size=128m,nr_inodes=256,nosuid,nodev,noexec tmpfs "$root"
        mkdir -m 0755 "$root/opt" "$root/proc" "$root/old-root"
        mkdir -m 0700 "$root/work" "$root/opt/codex-package"
        chown 65534:65534 "$root/work"
        mount -t tmpfs -o mode=0700,size=768m,nr_inodes=128,nosuid,nodev,noexec tmpfs "$root/opt/codex-package"
        mount -t proc -o nosuid,nodev,noexec proc "$root/proc"
        ip link set lo up
        exec "$binary" "$archive" "$root" "$baseline" "$outer"
    ' _ "$archive" "$binary" "$scope" "$state" "$baseline" "$outer"
[[ -z $(ls -A -- "$state/root") ]]
[[ "$("$scope" --capture)" == "$baseline" && "$("$scope" --capture-root)" == "$outer" ]]
