#!/usr/bin/env bash
# Trusted reviewed-main disposable Linux runner only. Fixed synthetic
# children, actual kernel namespace observations; not a complete sandbox.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
if [[ $# != 1 || $(id -u) != 0 ]]; then
    printf 'Usage (trusted disposable CI): sudo %s COMPILED_NAMESPACE_PROBE\n' "$0" >&2
    exit 2
fi
binary=$(realpath -- "$1")
[[ -f "$binary" && -x "$binary" ]]
# The real outer namespace record comes from the reviewed Rust code.
# It is not supplied by a model, job payload or untrusted input.
baseline=$("$binary" --capture)
[[ "$baseline" == pap-ns-v1\ * ]]
# No privileged fallback on failure. Mount proc only inside the private
# mount namespace; the new PID-1 probe owns its fixed fixture children.
timeout --signal=TERM --kill-after=5s 30s \
    env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 \
    unshare --mount --propagation private --net --pid --ipc --uts \
    --fork --kill-child=KILL --mount-proc \
    "$binary" --verify "$baseline"
# Parent namespace identities must not have been modified.
[[ "$("$binary" --capture)" == "$baseline" ]]
