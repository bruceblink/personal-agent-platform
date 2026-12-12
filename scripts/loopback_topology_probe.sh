#!/usr/bin/env bash
# Fixed read-only topology probe and synthetic mutations ONLY inside a fresh
# private network namespace. No host network changes, egress, or Harness.
set -euo pipefail
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
[[ $# == 1 ]] || { printf 'Usage: %s COMPILED_LOOPBACK_PROBE\n' "$0" >&2; exit 2; }
binary=$(realpath -- "$1")
[[ -f "$binary" && -x "$binary" ]]
parent=$(readlink /proc/self/ns/net)
options=(--net)
# Non-root Sprite uses an independently created user namespace. Root CI
# uses its authorized private net namespace. No fallback if either fails.
if [[ $(id -u) != 0 ]]; then options=(--user --map-root-user --net); fi
timeout --signal=TERM --kill-after=2s 20s \
  env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin LANG=C.UTF-8 \
  unshare "${options[@]}" /bin/bash -ceu '
    bin=$1
    [[ $(readlink /proc/self/ns/net) != "$2" ]]
    reject() {
        local result
        if result=$("$bin" 2>&1); then
            printf "unexpected accepted topology\n" >&2; exit 1
        fi
        printf "%s\n" "$result"
        [[ "$result" == "loopback topology rejected: $1" ]]
    }
    reject UnexpectedInterface
    ip link set lo up
    initial=$("$bin")
    printf "%s\n" "$initial"
    [[ "$initial" == "PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true" ]]

    # Both veth endpoints exist only in this disposable private netns.
    # No endpoint is moved into the outer namespace or connected to it.
    ip link add papfixture0 type veth peer name papfixture1
    reject UnexpectedInterface
    ip link del papfixture0
    "$bin"

    # Exercise the optional IPv6 address profile on real kernel data.
    ip -6 addr del ::1/128 dev lo
    v4only=$("$bin")
    printf "%s\n" "$v4only"
    [[ "$v4only" == "PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=false" ]]
    # Manual IPv6 re-add creates a noncanonical main-table route on the
    # supported Linux fixture. Reject rather than accepting extra routing.
    ip -6 addr add ::1/128 dev lo
    reject UnexpectedRoute
    # Restore the kernel default local route within this private fixture.
    ip link set lo down
    ip link set lo up
    restored=$("$bin")
    printf "%s\n" "$restored"
    [[ "$restored" == "PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6=true" ]]
    printf "PAP_LOOPBACK_INTERFACE_AND_IPV4_ONLY=PASS extra_interface_rejected=true ipv4_only_verified=true manual_ipv6_route_rejected=true ipv6_restored=true\n"
    ip addr add 192.0.2.1/32 dev lo
    reject UnexpectedAddress
    ip addr del 192.0.2.1/32 dev lo
    ip route add blackhole 198.51.100.0/24 table 123
    reject UnexpectedRoute
    ip route del blackhole 198.51.100.0/24 table 123
    # The fresh loopback device has no automatically installed ff00::/8
    # route. Even a manually added local-table multicast route carrying
    # the kernel protocol label must be refused in this fixed profile.
    ip -6 route add multicast ff00::/8 dev lo table local proto kernel metric 256
    reject UnexpectedRoute
    ip -6 route del multicast ff00::/8 dev lo table local metric 256
    "$bin"
    printf "PAP_LOOPBACK_MULTICAST_ROUTE=PASS explicit_multicast_rejected=true recovery_verified=true\n"
    # Empty lookup table: no additional route exists for the older check
    # to detect. Only the actual rule dump can reject this policy change.
    ip -4 rule add priority 100 lookup 123
    reject UnexpectedRule
    ip -4 rule del priority 100 lookup 123
    "$bin"
    ip -6 rule add priority 100 lookup 123
    reject UnexpectedRule
    ip -6 rule del priority 100 lookup 123
    "$bin"
    printf "PAP_LOOPBACK_POLICY_RULES=PASS ipv4_extra_rejected=true ipv6_extra_rejected=true recovery_verified=true\n"

    /usr/bin/python3 -I -S - <<'"'"'PY'"'"'
import socket
def receive_exact(sock, size):
    result = bytearray()
    while len(result) < size:
        chunk = sock.recv(size - len(result))
        if not chunk:
            raise RuntimeError("fixture EOF")
        result.extend(chunk)
    return bytes(result)
with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
    listener.settimeout(2)
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    with socket.create_connection(listener.getsockname(), timeout=2) as client:
        with listener.accept()[0] as accepted:
            accepted.settimeout(2)
            client.sendall(b"pap-loopback-fixture")
            assert receive_exact(accepted, 20) == b"pap-loopback-fixture"
            accepted.sendall(b"ok")
            assert receive_exact(client, 2) == b"ok"
print("PAP_LOOPBACK_TCP_FIXTURE=PASS")
PY
    "$bin"
  ' _ "$binary" "$parent"
[[ $(readlink /proc/self/ns/net) == "$parent" ]]
printf 'PAP_OUTER_NETNS_UNCHANGED=PASS\n'
