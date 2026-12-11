#!/usr/bin/env python3
"""Reproduce the fixed release record manifest, never extract or run anything.

Only accepts the exact official archive already pinned by the protocol
contract. Output Rust source to stdout; compare after rustfmt.
"""
import gzip
import hashlib
import json
import sys
import tarfile
from pathlib import Path

PIN = "3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def exact(reader, size):
    data = reader.read(size)
    require(len(data) == size, "truncated fixed archive")
    return data


def octal(field):
    return int(field.strip(b"\0 "), 8)


def manifest(archive):
    require(archive.stat().st_size == 200178910, "wrong compressed size")
    with archive.open("rb") as stream:
        require(hashlib.file_digest(stream, "sha256").hexdigest() == PIN, "wrong release digest")
    rows = []
    with gzip.open(archive, "rb") as stream:
        for _ in range(52):
            pax = exact(stream, 512)
            require(pax[:100].rstrip(b"\0") == b"././@PaxHeader" and pax[156:157] == b"x", "unexpected PAX header")
            length = octal(pax[124:136])
            data = exact(stream, 512)
            require(0 < length <= 512 and not any(data[length:]), "unexpected PAX data")
            require(b" mtime=" in data[:length] and data[length - 1:length] == b"\n", "unexpected PAX metadata")
            header = exact(stream, 512)
            require(header[257:265] == b"ustar\x0000" and not any(header[345:512]), "unexpected USTAR format")
            path = header[:100].rstrip(b"\0").decode("ascii").rstrip("/")
            size = octal(header[124:136])
            mode = octal(header[100:108])
            kind = header[156:157]
            require(kind in (b"0", b"5") and not any(header[157:257]), "unsupported entry kind/link")
            require(0 <= size <= 512 * 1024 * 1024, "entry size exceeded")
            content = hashlib.sha256()
            remaining = size
            while remaining:
                chunk = exact(stream, min(remaining, 65536))
                content.update(chunk)
                remaining -= len(chunk)
            require(not any(exact(stream, (-size) % 512)), "unexpected padding")
            rows.append((path, kind == b"5", size, mode, sha(pax + data + header), content.hexdigest()))
        require(not any(exact(stream, 9728)) and not stream.read(1), "unexpected terminal padding")
    require(len(rows) == 52 and sum(row[2] for row in rows) == 540530246, "unexpected total")
    # Cross-check with the standard library's independent logical tar parser.
    with tarfile.open(archive, "r:gz") as tar:
        members = tar.getmembers()
        require(len(members) == len(rows), "logical entry count mismatch")
        for member, row in zip(members, rows):
            path, directory, size, mode, _, digest = row
            require((member.name, member.isdir(), member.size, member.mode) == (path, directory, size, mode), "logical entry mismatch")
            require(set(member.pax_headers) == {"mtime"}, "unexpected logical PAX attributes")
            if not directory:
                require(member.isfile(), "not a regular file")
                with tar.extractfile(member) as stream:
                    require(hashlib.file_digest(stream, "sha256").hexdigest() == digest, "logical digest mismatch")
    return rows


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: pinned_package_manifest.py <trusted-official-archive>")
    rows = manifest(Path(sys.argv[1]))
    print("// Fixed official Codex 0.167.0 Linux archive; generated from the pinned digest.")
    print("// Prefix = raw PAX header + padded mtime payload + raw USTAR entry header.")
    print("use super::Entry;\n\npub(super) const TAIL_BYTES: usize = 9728;")
    print("pub(super) const ENTRIES: &[Entry] = &[")
    for path, directory, size, mode, prefix, content in rows:
        print(f"    Entry {{ path: {json.dumps(path)}, directory: {str(directory).lower()}, size: {size}, archive_mode: 0o{mode:o}, prefix_sha256: \"{prefix}\", content_sha256: \"{content}\" }},")
    print("];")


if __name__ == "__main__":
    main()
