#!/usr/bin/env bash
# Build only the reviewed synthetic source as an unprivileged test fixture.
set -euo pipefail
umask 077
[[ $# == 1 && $(id -u) != 0 && $(uname -m) == x86_64 ]]
source_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
out=$(realpath -m -- "$1")
mkdir -m 0700 -- "$out"
cc -nostdlib -static -no-pie -Wl,--build-id=none,-z,noexecstack \
  "$source_dir/synthetic_entry_fixture.S" -o "$out/entry-fixture"
fixture="$out/entry-fixture"
[[ $(stat -c %s "$fixture") -le 65536 ]]
chmod 0555 -- "$fixture"
readelf -hW "$fixture" > "$out/elf-header.txt"
readelf -lW "$fixture" > "$out/program-headers.txt"
readelf -dW "$fixture" > "$out/dynamic.txt"
grep -Eq 'Class:[[:space:]]+ELF64' "$out/elf-header.txt"
grep -Eq 'Machine:[[:space:]]+Advanced Micro Devices X86-64' "$out/elf-header.txt"
grep -Eq 'Type:[[:space:]]+EXEC' "$out/elf-header.txt"
if grep -Eq 'INTERP|DYNAMIC|GNU_STACK.*RWE|LOAD.*RWE' "$out/program-headers.txt" ||
   grep -q '(NEEDED)' "$out/dynamic.txt"; then exit 1; fi
printf '%s\n' '{"method":"pap/fixtureReady","params":{}}' > "$out/expected"
timeout --signal=TERM --kill-after=1s 3s env -i "$fixture" </dev/null >"$out/actual" 2>"$out/stderr"
cmp "$out/expected" "$out/actual"
test ! -s "$out/stderr"
reject() {
    local status=0
    timeout --signal=TERM --kill-after=1s 3s "$@" </dev/null >"$out/rejected" 2>"$out/stderr" || status=$?
    [[ $status == 2 && ! -s "$out/rejected" && ! -s "$out/stderr" ]]
}
reject env -i "$fixture" unexpected
reject env -i PAP_FIXTURE_TEST=1 "$fixture"
status=0
printf x | timeout --signal=TERM --kill-after=1s 3s env -i "$fixture" >"$out/rejected-input" 2>"$out/stderr" || status=$?
[[ $status == 2 && ! -s "$out/stderr" ]]
cmp "$out/expected" "$out/rejected-input"
sha256sum "$fixture" > "$out/fixture.sha256"
printf 'PAP_SYNTHETIC_ENTRY_LOCAL=PASS fixed_output=true argv_rejected=true env_rejected=true input_rejected=true eof_exit=true\n'
