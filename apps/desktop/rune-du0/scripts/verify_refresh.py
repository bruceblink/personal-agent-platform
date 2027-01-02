"""Independently check DU2 headless timings; never archive arbitrary runner output."""
from pathlib import Path
import re
import sys


def verify(lines):
    samples = []
    batch = []
    current = 1
    for line in lines:
        if not line.startswith(("DU2_SAMPLE", "DU2_HEADLESS")):
            continue
        if current > 3:
            raise ValueError("unexpected extra round")
        if len(batch) < 100:
            match = re.fullmatch(rf"DU2_SAMPLE round={current} i={len(batch)+1} us=([0-9]+)", line)
            if not match:
                raise ValueError("missing or malformed refresh sample")
            samples.append(line)
            batch.append(int(match[1]))
        else:
            batch.sort()
            expected = (f"DU2_HEADLESS round={current} n=100 p50_us={batch[49]} "
                        f"p95_us={batch[94]} p99_us={batch[98]} close_us=")
            if not re.fullmatch(expected + r"[0-9]+", line):
                raise ValueError("refresh summary disagrees with samples")
            current += 1
            batch.clear()
    if current != 4:
        raise ValueError("expected three complete refresh rounds")
    return samples


if __name__ == "__main__":
    rows = verify(Path(sys.argv[1]).read_text(encoding="utf-8").splitlines())
    Path(sys.argv[2]).write_text("\n".join(rows) + "\n", encoding="utf-8")
