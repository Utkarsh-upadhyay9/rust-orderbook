#!/usr/bin/env bash
# Runs the load test RUNS times per engine and prints each run plus the median.
# Usage: bench/run.sh [ops] [runs]
set -euo pipefail
OPS=${1:-2000000}; RUNS=${2:-5}
cargo build -q --release
for engine in btree array; do
  for _ in $(seq "$RUNS"); do ./target/release/orderbook loadtest --engine "$engine" --ops "$OPS"; done \
    | tee /dev/stderr | python3 "$(dirname "$0")/median.py"
done
