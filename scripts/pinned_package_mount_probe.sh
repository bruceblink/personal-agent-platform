#!/usr/bin/env bash
# Trusted, disposable Linux CI only. No Harness launch or host mount fallback.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077

if [[ $# != 2 || $(id -u) != 0 ]]; then
    printf 'Usage (trusted disposable CI): sudo %s VERIFIED_ARCHIVE COMPILED_PROBE\n' "$0" >&2
    exit 2
fi
archive=$(realpath -- "$1")
binary=$(realpath -- "$2")
[[ -f "$archive" && -x "$binary" ]]
# Only an empty private directory is created in the outer namespace.
# All mount operations occur in the fresh, non-propagating namespace below.
state=$(mktemp -d /tmp/pap-mount-acceptance.XXXXXXXX)
mkdir -m 0700 "$state/package"
trap 'rmdir -- "$state/package" "$state"' EXIT
parent_ns=$(readlink /proc/self/ns/mnt)
for scenario in staged minimal-layout; do
    timeout --signal=TERM --kill-after=5s 180s \
        env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 \
        unshare --mount --propagation private --fork --kill-child=KILL \
        /bin/bash -ceu '
            archive=$1
            binary=$2
            root=$3/package
            parent_ns=$4
            scenario=$5
            [[ $(id -u) == 0 && $(readlink /proc/self/ns/mnt) != "$parent_ns" ]]
            [[ -d "$root" && ! -L "$root" && -z $(ls -A -- "$root") ]]
            mount -t tmpfs -o mode=0700,size=768m,nr_inodes=128,nosuid,nodev,noexec tmpfs "$root"
            trap '\''umount -- "$root"'\'' EXIT
            case "$scenario" in
                staged) "$binary" "$archive" "$root" "$parent_ns" ;;
                minimal-layout) "$binary" "$archive" "$root" "$parent_ns" --minimal-layout ;;
                *) exit 2 ;;
            esac
            umount -- "$root"
            trap - EXIT
        ' _ "$archive" "$binary" "$state" "$parent_ns" "$scenario"
    # Unmount must have returned to the original empty directory.
    [[ -z $(ls -A -- "$state/package") ]]
done
