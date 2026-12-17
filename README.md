# rust-orderbook

A price-time-priority limit order book and matching engine in Rust. It runs against Kraken's public WebSocket v2 book feed (live) or a recorded `.jsonl` burst (replay), and a static page draws the book, the trade tape and latency live.

> The matching engine is driven by **synthetic order flow** around the live mid-price and by recorded exchange data. It never sends orders to an exchange and never trades real money.

**Status:** milestones M0 to M3 done (feed, verified book, matching engine, benchmarks). Live view and deploy are next.

## Architecture

```
 Kraken WS v2 (public) ──► feed handler (tokio, reconnect + resync)
 recorded .jsonl replay ──►        │
                                   ▼
                    order book (BTreeMap per side + per-level FIFO queue)
                                   │
          synthetic order flow ──► matching engine (limit, market, cancel, IOC)
                                   │
                        ┌──────────┴───────────┐
                        ▼                      ▼
               metrics (HDR histogram)   WebSocket broadcaster (axum)
                                               │
                                               ▼
                                 static page: depth chart, trades, latency
```

## Planned project structure

```
rust-orderbook/
├── Cargo.toml              # workspace
├── crates/
│   ├── book/               # order book + matching engine (no I/O, no async)
│   │   ├── src/
│   │   │   ├── types.rs        # Price (ticks), Qty (lots), Side, Order, Trade
│   │   │   ├── book.rs         # price levels, per-level FIFO queues
│   │   │   ├── engine.rs       # limit, market, cancel, IOC; price-time priority
│   │   │   ├── checksum.rs     # Kraken CRC32 over top 10 levels
│   │   │   └── reference.rs    # slow, obviously-correct sorted-Vec book
│   │   ├── tests/              # unit tests + proptest equivalence and invariants
│   │   └── benches/            # criterion micro-benchmarks
│   ├── feed/               # Kraken WS v2 client, reconnect/resync, recorder, replay
│   ├── flow/               # synthetic order generator (random walk around mid)
│   └── server/             # axum WS broadcaster, /health, HDR latency metrics
├── web/                    # static page (depth chart, tape, p99, Live/Replay toggle)
├── data/                   # recorded replay files (.jsonl)
├── bench/                  # load test + results table
├── Dockerfile              # multi-stage, small image
└── .github/workflows/ci.yml  # fmt, clippy, tests, short benchmark run
```

## Design decisions

- Integer prices and quantities (ticks and lots), never floats.
- `BTreeMap<Price, VecDeque<Order>>` per side first; benchmark it against a flat array of levels or a slab, and keep the faster one.
- Order IDs map to a slab index, so cancel is O(1).
- Single-threaded matching core, I/O on other threads, lock-free channel between them. No locks and no allocation on the hot path once warmed up.

## Results

Every number here comes from a command anyone can rerun. Details and both runs of each: [bench/RESULTS.md](bench/RESULTS.md).

| Metric | Value | Command |
|---|---|---|
| Orders per second (single core, array layout) | 21.6M (median of 5, two runs) | `bench/run.sh 2000000 5` |
| Match latency p50 / p99 / p99.9 (µs) | 0.05 / 0.29 to 0.36 / 0.68 to 0.76 | `bench/run.sh 2000000 5` |
| Array + slab speedup vs BTreeMap on mixed flow | 1.9× | `bench/run.sh 2000000 5` |
| Speedup from the profiled hasher fix | 1.8× (12.1M → 21.6M ops/s) | see RESULTS.md |
| Property-test cases per run | 30,000 (10,000 per property, 3 properties) | `PROPTEST_CASES=10000 cargo test --release` |
| Checksum mismatches, 5-min recorded BTC/USD replay | 0 of 69,853 | `cargo run --release -- replay data/btcusd-5min.jsonl` |
| Checksum mismatches over 30 min live | not measured yet | `cargo run --release -- live --secs 1800` |

## Run it

```
cargo run --release -- replay data/btcusd-5min.jsonl   # verify every Kraken checksum
cargo run --release -- live --secs 60                  # follow the live feed
cargo run --release -- record out.jsonl --secs 300     # record a new burst
cargo run --release -- loadtest --engine array         # synthetic load test
```
