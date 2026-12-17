#!/usr/bin/env bash
# criterion micro-benchmarks; prints the median time per op (each iteration is 10,000 ops).
set -euo pipefail
cargo bench -q -p book --bench engine -- --warm-up-time 1 --measurement-time 3 --noplot 2>/dev/null \
  | python3 -c '
import re, sys
units = {"ns": 1e-3, "µs": 1, "us": 1, "ms": 1e3}
for m in re.finditer(r"(\w+/\w+)\s+time:\s+\[\S+ \S+ (\S+) (\S+)", sys.stdin.read()):
    print("%-18s %7.1f ns/op" % (m.group(1), float(m.group(2)) * units[m.group(3)] * 1000 / 10000))'
