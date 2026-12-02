#!/usr/bin/env bash
# Linux-only integration harness. Run on a disposable CI runner as root.
# The real Codex process runs as uid 65534 with no capabilities, in a private
# filesystem and network/PID/mount namespaces. Never fall back to host execution.
set -euo pipefail
# Setup tools such as pivot_root and ip live in sbin on Ubuntu. This search path
# is used only by the trusted namespace setup; the probe receives its own env.
export PATH=/usr/sbin:/usr/bin:/sbin:/bin

if [[ "${1:-}" == "--enter" ]]; then
  pap_state="$2"
  pap_package="$3"
  pap_probe="$4"
  pap_artifacts="$5"
  pap_root="$pap_state/rootfs"

  mount --make-rprivate /
  ip link set lo up
  mkdir -p "$pap_root"
  mount --bind "$pap_root" "$pap_root"
  mkdir -p "$pap_root"/{usr,proc,dev/pts,tmp,work,artifacts,fixtures,opt,etc,root,home/pap-probe}
  mount --bind /usr "$pap_root/usr"
  mount -o remount,bind,ro "$pap_root/usr"
  for pap_name in bin sbin lib lib64; do
    if [[ -L "/$pap_name" ]]; then
      ln -s "$(readlink "/$pap_name")" "$pap_root/$pap_name"
    elif [[ -d "/$pap_name" ]]; then
      mkdir "$pap_root/$pap_name"
      mount --bind "/$pap_name" "$pap_root/$pap_name"
      mount -o remount,bind,ro "$pap_root/$pap_name"
    fi
  done
  mount -t proc -o nosuid,nodev,noexec proc "$pap_root/proc"
  mount -t tmpfs -o mode=1777,nosuid,nodev tmpfs "$pap_root/tmp"
  mount -t tmpfs -o mode=755,nosuid tmpfs "$pap_root/dev"
  mkdir "$pap_root/dev/pts"
  mount -t devpts -o newinstance,ptmxmode=0666,mode=0620,gid=5 devpts "$pap_root/dev/pts"
  ln -s pts/ptmx "$pap_root/dev/ptmx"
  ln -s /proc/self/fd "$pap_root/dev/fd"
  ln -s /proc/self/fd/0 "$pap_root/dev/stdin"
  ln -s /proc/self/fd/1 "$pap_root/dev/stdout"
  ln -s /proc/self/fd/2 "$pap_root/dev/stderr"
  for pap_device in null zero full random urandom tty; do
    touch "$pap_root/dev/$pap_device"
    mount --bind "/dev/$pap_device" "$pap_root/dev/$pap_device"
  done
  # Preserve the official package layout. Codex locates its verified bwrap and
  # exec-server companions relative to bin/codex and codex-package.json.
  mkdir "$pap_root/opt/codex-package"
  mount --bind "$pap_package" "$pap_root/opt/codex-package"
  mount -o remount,bind,ro "$pap_root/opt/codex-package"
  touch "$pap_root/opt/probe.py"
  mount --bind "$pap_probe" "$pap_root/opt/probe.py"
  mount -o remount,bind,ro "$pap_root/opt/probe.py"
  mount --bind "$pap_artifacts" "$pap_root/artifacts"
  mount --bind "$pap_state/fixtures" "$pap_root/fixtures"
  mount -o remount,bind,ro "$pap_root/fixtures"
  printf 'root:x:0:0:isolated root:/root:/bin/sh\npap-probe:x:65534:65534:synthetic probe:/home/pap-probe:/bin/sh\n' > "$pap_root/etc/passwd"
  printf 'root:x:0:\npap-probe:x:65534:\ntty:x:5:\n' > "$pap_root/etc/group"
  printf '127.0.0.1 localhost\n::1 localhost\n' > "$pap_root/etc/hosts"
  touch "$pap_root/etc/resolv.conf"
  chown 65534:65534 "$pap_root/home/pap-probe" "$pap_root/work" "$pap_artifacts"
  chmod 755 "$pap_root/root"

  # pivot_root is required instead of chroot: Linux rejects CLONE_NEWUSER from
  # a chroot, which would prevent Codex from constructing its own inner sandbox.
  # Detach the old root before dropping privileges or starting any tested code.
  mkdir "$pap_root/old-root"
  cd "$pap_root"
  pivot_root . old-root
  cd /
  umount -l /old-root
  rmdir /old-root

  # No inherited home, credentials, CI tokens, proxy configuration or agent env.
  exec /usr/bin/setpriv \
    --reuid=65534 --regid=65534 --clear-groups \
    --bounding-set=-all --inh-caps=-all --ambient-caps=-all --no-new-privs \
    /usr/bin/env -i PATH=/usr/bin:/bin LANG=C.UTF-8 \
    /usr/bin/python3 /opt/probe.py
fi

if [[ "$#" != 3 ]]; then
  printf 'Usage: sudo %s CODEX_PACKAGE_DIRECTORY ARTIFACT_DIRECTORY VERIFIED_ARCHIVE_SHA256\n' "$0" >&2
  exit 2
fi
if [[ "$(id -u)" != 0 ]]; then
  printf 'This harness requires a disposable Linux runner with namespace setup permission. It will not run Codex on the host.\n' >&2
  exit 2
fi
pap_package="$(realpath "$1")"
pap_artifacts="$(realpath -m "$2")"
pap_archive_sha="$3"
pap_script="$(realpath "$0")"
pap_probe="$(dirname "$pap_script")/codex_protocol_probe.py"
[[ -x "$pap_package/bin/codex" && -x "$pap_package/bin/codex-exec-server" ]]
[[ -x "$pap_package/codex-resources/bwrap" && -f "$pap_package/codex-package.json" && -f "$pap_probe" ]]
[[ "$pap_archive_sha" == "3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e" ]]
mkdir -p "$pap_artifacts"
[[ -z "$(ls -A "$pap_artifacts")" ]] || { printf 'Artifact directory must initially be empty.\n' >&2; exit 2; }
pap_state="$(mktemp -d /tmp/pap-codex-isolated.XXXXXXXX)"
trap 'rm -rf -- "$pap_state"' EXIT
mkdir -p "$pap_state/fixtures"
python3 - "$pap_state/fixtures/isolation.json" "$pap_archive_sha" <<'PY'
import json, os, sys
from pathlib import Path
Path(sys.argv[1]).write_text(json.dumps({
    "parent_namespaces": {key: os.readlink("/proc/self/ns/" + key) for key in ("net", "pid", "mnt")},
    "release_archive_sha256": sys.argv[2],
}))
PY
cat > "$pap_state/fixtures/cancel_child.py" <<'PY'
import os
import subprocess
import time
child = subprocess.Popen(["python3", "-c", "import time; time.sleep(90)", "PAP_PHASE0_CANCEL_CHILD"])
print("PAP_CANCEL_READY", os.getpid(), child.pid, flush=True)
time.sleep(90)
PY
chmod 644 "$pap_state/fixtures/"*

# Namespace destruction is the final containment boundary, even on failure.
timeout --signal=TERM --kill-after=5s 180s \
  env -i PATH=/usr/bin:/bin LANG=C.UTF-8 \
  unshare --mount --net --pid --ipc --uts --fork --kill-child=KILL \
  /bin/bash "$pap_script" --enter "$pap_state" "$pap_package" "$pap_probe" "$pap_artifacts"
