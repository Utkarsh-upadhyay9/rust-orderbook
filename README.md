# rust-orderbook

A price-time-priority limit order book and matching engine in Rust. It runs against Kraken's public WebSocket v2 book feed (live) or a recorded `.jsonl` burst (replay), and a static page draws the book, the trade tape and latency live.

> The matching engine is driven by **synthetic order flow** around the live mid-price and by recorded exchange data. It never sends orders to an exchange and never trades real money.

**Status:** not started. Build plan: Dec 18 to Dec 27, 2026.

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

Every number here will come from a command in this README that anyone can rerun. None are measured yet.

| Metric | Value | Command |
|---|---|---|
| Orders per second (single core) | TBD | |
| Match latency p50 / p99 / p99.9 (µs) | TBD | |
| Winning layout speedup vs BTreeMap | TBD | |
| Property-test cases per run | TBD | |
| Checksum mismatches over 30 min live | TBD | |
