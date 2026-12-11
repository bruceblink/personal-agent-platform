#!/usr/bin/env bash
# Reviewed main, disposable CI only. Fixed synthetic root/work observation.
# Never starts a package executable or falls back to host execution.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
if [[ $# != 1 || $(id -u) != 0 ]]; then
    printf 'Usage (trusted disposable CI): sudo %s COMPILED_NAMESPACE_PROBE\n' "$0" >&2
    exit 2
fi
binary=$(realpath -- "$1")
[[ -f "$binary" && -x "$binary" ]]
baseline=$("$binary" --capture)
outer=$("$binary" --capture-root)
parent_mount=$(readlink /proc/self/ns/mnt)
[[ "$baseline" == pap-ns-v1\ * && "$outer" == pap-root-v1\ * ]]
state=$(mktemp -d /tmp/pap-root-acceptance.XXXXXXXX)
mkdir -m 0700 "$state/root"
trap 'rmdir -- "$state/root" "$state"' EXIT
# All mount operations occur in this private namespace. The outer directory
# remains empty. No outer mount or production data mutation.
timeout --signal=TERM --kill-after=5s 45s \
    env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 \
    unshare --mount --propagation private --net --pid --ipc --uts --fork --kill-child=KILL \
    /bin/bash -ceu '
        binary=$1
        root=$2/root
        baseline=$3
        outer=$4
        parent_mount=$5
        # Existing procfs is still the outer PID view at this point.
        [[ $(id -u) == 0 && $(readlink /proc/self/ns/mnt) != "$parent_mount" ]]
        [[ -d "$root" && ! -L "$root" && -z $(ls -A -- "$root") ]]
        mount -t tmpfs -o mode=0755,size=128m,nr_inodes=256,nosuid,nodev tmpfs "$root"
        mkdir -m 0755 "$root/usr" "$root/proc" "$root/old-root"
        mkdir -m 0700 "$root/work"
        chown 65534:65534 "$root/work"
        # The synthetic interpreter and its dynamic loader need fixed /usr.
        # Do not bind the full host root, /home, /etc, /dev or /run.
        mount --bind /usr "$root/usr"
        mount -o remount,bind,ro,nosuid,nodev "$root/usr"
        for name in bin sbin lib lib64; do
            target="usr/$name"
            [[ -L "/$name" && $(readlink "/$name") == "$target" ]]
            ln -s "$target" "$root/$name"
        done
        install -m 0555 "$binary" "$root/probe"
        mount -t proc -o nosuid,nodev,noexec proc "$root/proc"
        cd "$root"
        pivot_root . old-root
        cd /
        umount -l /old-root
        rmdir /old-root
        cd /work
        exec /probe --verify-root "$baseline" "$outer"
    ' _ "$binary" "$state" "$baseline" "$outer" "$parent_mount"
[[ -z $(ls -A -- "$state/root") ]]
[[ $(readlink /proc/self/ns/mnt) == "$parent_mount" ]]
[[ "$("$binary" --capture)" == "$baseline" ]]
[[ "$("$binary" --capture-root)" == "$outer" ]]
