# rust-orderbook

[![ci](https://github.com/Utkarsh-upadhyay9/rust-orderbook/actions/workflows/ci.yml/badge.svg)](https://github.com/Utkarsh-upadhyay9/rust-orderbook/actions/workflows/ci.yml)

A price-time-priority limit order book and matching engine in Rust. It runs against Kraken's public WebSocket v2 book feed (live) or a recorded `.jsonl` burst (replay), and a static page draws the book, the trade tape and latency live.

> The matching engine is driven by **synthetic order flow** around the live mid-price and by recorded exchange data. It never sends orders to an exchange and never trades real money.

**Status:** milestones M0 to M5 built: feed, checksum-verified book, matching engine, benchmarks, live view and container. Hosting on Fly.io turns on once a `FLY_API_TOKEN` repository secret exists (see Deploy).

![Live view: Kraken depth, engine book, trade tape, latency and checksum counters](docs/demo.gif)

60-second capture (Replay, then switched to Live at 0:30): [docs/demo.mp4](docs/demo.mp4)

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

## Project structure

```
rust-orderbook/
├── crates/
│   ├── book/                 # order book + matching engine (no I/O, no async)
│   │   ├── src/
│   │   │   ├── types.rs          # Price (ticks), Qty (lots), Side, Order, Trade, Outcome, IdHasher
│   │   │   ├── book.rs           # BTreeMap layout: per-price FIFO queues
│   │   │   ├── engine.rs         # submit for the BTreeMap layout: limit, market, IOC, self-match prevention
│   │   │   ├── book_array.rs     # array + slab layout, O(1) cancel (the faster one)
│   │   │   ├── l2.rs             # L2 book mirrored from the exchange
│   │   │   ├── checksum.rs       # Kraken CRC32 over the top 10 levels
│   │   │   └── reference.rs      # slow, obviously-correct engine (test oracle)
│   │   ├── tests/                # unit tests, proptest equivalence + invariants, checksum
│   │   └── benches/engine.rs     # criterion: insert, cancel, cross, mixed flow
│   ├── feed/                 # Kraken WS v2 client (proxy-aware), recorder, replay reader
│   ├── flow/                 # seeded synthetic order flow around a mid price
│   └── server/               # the `orderbook` binary
│       └── src/
│           ├── main.rs           # CLI: serve | live | replay | record | loadtest
│           ├── core_thread.rs    # single-threaded core: mirror + engine + HDR latency
│           ├── serve.rs          # feed task (live or looped replay) -> core -> broadcast
│           ├── ws.rs             # axum: /ws, /health, static page
│           └── loadtest.rs       # throughput + HDR latency on seeded flow
├── web/                      # index.html + app.js: depth chart, engine book, tape, latency, Live/Replay
├── data/btcusd-5min.jsonl    # recorded 5-minute burst (ships in the image)
├── bench/                    # run.sh, micro.sh, RESULTS.md
├── docs/                     # demo.gif, demo.mp4, screenshot.png
├── Dockerfile, fly.toml
└── .github/workflows/        # ci.yml (fmt, clippy, tests, replay gate, load test, docker), deploy.yml
```

## Design decisions

- Integer prices and quantities (ticks and lots), never floats. Kraken's decimal text is converted exactly (serde_json `arbitrary_precision`), which also makes the checksum string exact.
- Two layouts behind one `Matching` trait: `BTreeMap<Price, VecDeque<Order>>`, and a flat array of levels over a tick window with orders in a slab and an intrusive FIFO per level. Both are checked against the same reference engine; the array layout wins on mixed flow (1.9×), so the live view uses it.
- Order ids map to a slab key, so cancel is O(1). The id index uses a one-multiply hasher; ids are trusted, so SipHash bought nothing (found with `perf`, worth 1.8×).
- Self-match prevention cancels the resting order (cancel-resting policy).
- Single-threaded core thread; feed and web I/O run on tokio, connected by a crossbeam channel and a broadcast channel. The core takes no locks. Each submit still allocates its `Outcome` vector.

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
| Checksum mismatches over 30 min live BTC/USD | 0 of 322,789 (Dec 17, 2026) | `cargo run --release -- live --secs 1800` |

## Run it

```
cargo run --release -- serve                           # live view on http://localhost:8080 (starts in Replay)
cargo run --release -- serve --mode live               # same, starting on the live feed
cargo run --release -- replay data/btcusd-5min.jsonl   # verify every Kraken checksum, print counts
cargo run --release -- live --secs 60                  # follow the live feed, resubscribe on mismatch
cargo run --release -- record out.jsonl --secs 300     # record a new burst
cargo run --release -- loadtest --engine array         # synthetic load test (also: --engine btree)
bench/run.sh 2000000 5                                 # load-test medians for both layouts
bench/micro.sh                                         # criterion micro-benchmarks
```

`serve` exposes `/` (the page in `web/`), `/ws` (JSON snapshots about 10 times a second; send `{"mode":"live"}` or `{"mode":"replay"}` to switch source) and `/health`.

In serve mode the engine runs 5,000 synthetic orders a second around the live mid, interleaved with network I/O, so its per-order latency (p50 about 0.4 µs) is higher than the tight-loop load test's. The load test is the number to compare layouts with.

## Docker

```
docker build -t rust-orderbook .
docker run -p 8080:8080 rust-orderbook                  # live mode
docker run -p 8080:8080 rust-orderbook serve --mode replay
```

Multi-stage build with cargo-chef, distroless runtime, about 61 MB. CI builds the image and checks `/health`.

## Deploy

`.github/workflows/deploy.yml` deploys `fly.toml` (one always-on shared-cpu-1x, 256 MB machine) on every push to `main` once a `FLY_API_TOKEN` repository secret is set; without it the job skips. The page is served by the same app, so no separate static host is needed.

## Tags

`v0.1-min` marks the M3 gate at commit `72f5f42`.
