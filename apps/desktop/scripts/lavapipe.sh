#!/usr/bin/env bash
# Resolve only the native architecture or the architecture-neutral Lavapipe
# manifest. Do not fall back to another GPU driver or a foreign architecture.
resolve_lavapipe_icd() {
    local directory=$1 architecture=$2 candidate
    for candidate in "$directory/lvp_icd.$architecture.json" "$directory/lvp_icd.json"; do
        if [[ -f "$candidate" && -r "$candidate" ]]; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    printf 'No readable Lavapipe ICD for %s in %s\n' "$architecture" "$directory" >&2
    return 1
}

test_lavapipe_resolution() (
    set -euo pipefail
    local fixture result
    fixture=$(mktemp -d)
    trap 'rm -rf -- "$fixture"' EXIT

    # Ubuntu architecture-suffixed package layout.
    touch "$fixture/lvp_icd.x86_64.json"
    result=$(resolve_lavapipe_icd "$fixture" x86_64)
    [[ "$result" == "$fixture/lvp_icd.x86_64.json" ]]
    # When both exist, prefer the native architecture.
    touch "$fixture/lvp_icd.json"
    result=$(resolve_lavapipe_icd "$fixture" x86_64)
    [[ "$result" == "$fixture/lvp_icd.x86_64.json" ]]
    # Architecture-neutral package layout.
    rm -- "$fixture/lvp_icd.x86_64.json"
    result=$(resolve_lavapipe_icd "$fixture" x86_64)
    [[ "$result" == "$fixture/lvp_icd.json" ]]
    # Neither another architecture nor a different Vulkan driver is a fallback.
    rm -- "$fixture/lvp_icd.json"
    touch "$fixture/lvp_icd.aarch64.json" "$fixture/radeon_icd.x86_64.json"
    if resolve_lavapipe_icd "$fixture" x86_64 >/dev/null 2>&1; then
        printf 'Unexpected foreign ICD fallback\n' >&2
        return 1
    fi
    rm -- "$fixture/lvp_icd.aarch64.json" "$fixture/radeon_icd.x86_64.json"
    # An empty directory must fail explicitly.
    if resolve_lavapipe_icd "$fixture" x86_64 >/dev/null 2>&1; then
        printf 'Unexpected missing ICD fallback\n' >&2
        return 1
    fi
    printf 'D1_LAVAPIPE_RESOLUTION=PASS (5 cases)\n'
)
