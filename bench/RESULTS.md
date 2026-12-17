# Benchmark results

Machine: 4-vCPU cloud VM, Intel Xeon @ 2.30 GHz, Linux 6.8, Rust 1.97.0, release profile (LTO, 1 codegen unit).
Shared hardware, so single runs vary by about ±10%. Every load-test number is the median of 5 runs, and each table was produced twice.

## Load test: 2,000,000 seeded synthetic ops (seed 42)

The flow is a random walk around mid with 40% cancels, 3% market, 3% IOC, and 10% of limits priced through mid.
Ops are generated before timing. Throughput is from an untimed pass; latency is per op from a second pass into an HDR histogram, so it includes about 20 ns of clock overhead.

Command: `bench/run.sh 2000000 5`

| Layout | Commit | Run | Orders/sec | p50 µs | p99 µs | p99.9 µs |
|---|---|---|---|---|---|---|
| BTreeMap + VecDeque | `8aca4b8` (before) | 1 | 8.03M | 0.093 | 0.704 | 1.327 |
| BTreeMap + VecDeque | `8aca4b8` (before) | 2 | 8.34M | 0.093 | 0.676 | 1.352 |
| Array + slab | `8aca4b8` (before) | 1 | 12.12M | 0.061 | 0.506 | 1.033 |
| Array + slab | `8aca4b8` (before) | 2 | 12.16M | 0.065 | 0.654 | 1.269 |
| BTreeMap + VecDeque | `92effa8` (after) | 1 | 11.18M | 0.076 | 0.567 | 1.062 |
| BTreeMap + VecDeque | `92effa8` (after) | 2 | 11.34M | 0.077 | 0.642 | 1.213 |
| Array + slab | `92effa8` (after) | 1 | 21.22M | 0.051 | 0.363 | 0.756 |
| Array + slab | `92effa8` (after) | 2 | 22.04M | 0.049 | 0.288 | 0.676 |

Reproduce "before" with `git checkout 8aca4b8 && bench/run.sh 2000000 5`.

**The fix.** `perf record` on the array layout put `ArrayBook::unlink` and `cancel` at the top, mostly in `HashMap` work on the order-id index. Order ids are trusted integers, so SipHash's DoS resistance buys nothing; a one-multiply hasher (`IdHasher` in `types.rs`) replaced it. Result: array layout 12.1M → 21.6M ops/s (1.8×), BTreeMap layout 8.2M → 11.3M (1.4×).

**Layout comparison (after the fix):** array + slab is 1.9× the BTreeMap layout's throughput on mixed flow, with lower p99.

## Micro-benchmarks (criterion)

Each iteration is 10,000 ops on a fresh book. Command: `bench/micro.sh`

| Bench | BTreeMap ns/op (run 1 / 2) | Array ns/op (run 1 / 2) |
|---|---|---|
| insert: 10k passive bids over 100 levels | 31.3 / 33.1 | 83.8 / 98.3 |
| cancel: all 10k, in id order | 24.0 / 23.5 | 29.2 / 40.6 |
| cross: 10k sells each taking one bid | 36.2 / 33.3 | 47.6 / 45.7 |
| mixed flow (same generator as above) | 58.6 / 62.5 | 30.4 / 29.3 |

The array layout loses the isolated insert, cancel and cross cases and wins the mixed workload by 2×. Its insert number includes first-touch page faults on a freshly allocated slab, index and 8,192-level window, which the BTreeMap layout does not pay up front. Mixed flow is the workload that matches real use, so the array layout is the one to keep.
