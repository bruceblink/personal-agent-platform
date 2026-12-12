#!/usr/bin/env bash
# Reviewed main, disposable runner only. Fixed synthetic executable; no
# package program or production launcher. The /usr bind is the existing
# synthetic test setup for trusted prlimit/setpriv, not a production policy.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
if [[ $# != 3 || $(id -u) != 0 || $(uname -m) != x86_64 ]]; then
    printf 'Usage (trusted disposable CI): sudo %s NAMESPACE_PROBE ENTRY_PROBE REVIEWED_FIXTURE\n' "$0" >&2
    exit 2
fi
scope=$(realpath -- "$1")
probe=$(realpath -- "$2")
fixture=$(realpath -- "$3")
[[ -x "$scope" && -f "$scope" && -x "$probe" && -f "$probe" && -x "$fixture" && -f "$fixture" ]]
[[ $(stat -c %s "$fixture") -le 65536 ]]
baseline=$("$scope" --capture)
outer=$("$scope" --capture-root)
digest=$(sha256sum "$fixture" | cut -d ' ' -f 1)
parent_mount=$(readlink /proc/self/ns/mnt)
parent_net=$(readlink /proc/self/ns/net)
[[ "$baseline" == pap-ns-v1\ * && "$outer" == pap-root-v1\ * && "$digest" =~ ^[0-9a-f]{64}$ ]]
state=$(mktemp -d /tmp/pap-synthetic-entry.XXXXXXXX)
mkdir -m 0700 "$state/root"
trap 'rmdir -- "$state/root" "$state"' EXIT
timeout --signal=TERM --kill-after=5s 45s \
    env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 \
    unshare --mount --propagation private --net --pid --ipc --uts --fork --kill-child=KILL \
    /bin/bash -ceu '
        probe=$1
        fixture=$2
        root=$3/root
        baseline=$4
        outer=$5
        parent_mount=$6
        digest=$7
        parent_net=$8
        [[ $(id -u) == 0 && $(readlink /proc/self/ns/mnt) != "$parent_mount" ]]
        [[ -d "$root" && ! -L "$root" && -z $(ls -A -- "$root") ]]
        [[ $(readlink /proc/self/ns/net) != "$parent_net" ]]
        ip link set lo up
        mount -t tmpfs -o mode=0755,size=128m,nr_inodes=256,nosuid,nodev tmpfs "$root"
        mkdir -m 0755 "$root/usr" "$root/proc" "$root/old-root"
        mkdir -m 0700 "$root/work"
        chown 65534:65534 "$root/work"
        mount --bind /usr "$root/usr"
        mount -o remount,bind,ro,nosuid,nodev "$root/usr"
        for name in bin sbin lib lib64; do
            target="usr/$name"
            [[ -L "/$name" && $(readlink "/$name") == "$target" ]]
            ln -s "$target" "$root/$name"
        done
        install -m 0555 "$probe" "$root/probe"
        install -m 0555 "$fixture" "$root/entry-fixture"
        # A fixed identical-byte copy is solely the negative identity fixture.
        install -m 0555 "$fixture" "$root/entry-fixture-copy"
        cmp "$root/entry-fixture" "$root/entry-fixture-copy"
        [[ $(stat -c %i "$root/entry-fixture") != $(stat -c %i "$root/entry-fixture-copy") ]]
        mount -t proc -o nosuid,nodev,noexec proc "$root/proc"
        cd "$root"
        pivot_root . old-root
        cd /
        umount -l /old-root
        rmdir /old-root
        # Superblock freeze, not merely a read-only bind alias.
        mount -t tmpfs -o remount,ro,nosuid,nodev tmpfs /
        cd /work
        exec /probe "$baseline" "$outer" "$digest"
    ' _ "$probe" "$fixture" "$state" "$baseline" "$outer" "$parent_mount" "$digest" "$parent_net"
[[ -z $(ls -A -- "$state/root") ]]
[[ $(readlink /proc/self/ns/mnt) == "$parent_mount" && $(readlink /proc/self/ns/net) == "$parent_net" ]]
[[ $("$scope" --capture) == "$baseline" && $("$scope" --capture-root) == "$outer" ]]
[[ $(sha256sum "$fixture" | cut -d ' ' -f 1) == "$digest" ]]
printf 'PAP_SYNTHETIC_ENTRY_OUTER_UNCHANGED=PASS\n'
