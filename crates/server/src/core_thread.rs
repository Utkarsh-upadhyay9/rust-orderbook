//! Single-threaded core: mirrors the exchange book (verifying checksums) and runs
//! the matching engine on synthetic flow around the live mid. No locks; input
//! arrives on a channel, output leaves as JSON snapshots ~10 times a second.
use book::l2::L2Book;
use book::{ArrayBook, Side};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use feed::kraken::{self, Precision};
use flow::{Flow, Op, Params};
use hdrhistogram::Histogram;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{Notify, broadcast};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Live,
    Replay,
}

pub enum Input {
    /// A raw exchange message.
    Raw(String),
    /// The source changed; drop the mirrored book and wait for a snapshot.
    Reset(Mode),
}

pub struct Config {
    pub precision: Precision,
    pub depth: usize,
    /// Synthetic orders per second fed to the engine.
    pub rate: u64,
    pub seed: u64,
}

#[derive(Serialize)]
struct TapeEntry {
    t_ms: u128,
    side: &'static str,
    price: i64,
    qty: u64,
}

#[derive(Serialize, Default)]
struct Stats {
    feed_msgs: u64,
    checksums: u64,
    mismatches: u64,
    orders: u64,
    trades: u64,
    ops_per_sec: f64,
    p50_us: f64,
    p99_us: f64,
    p999_us: f64,
}

#[derive(Serialize)]
struct Snapshot<'a> {
    mode: Mode,
    price_decimals: u32,
    qty_decimals: u32,
    kraken: Sides,
    engine: Sides,
    tape: &'a VecDeque<TapeEntry>,
    stats: &'a Stats,
}

#[derive(Serialize, Default)]
struct Sides {
    bids: Vec<(i64, u64)>,
    asks: Vec<(i64, u64)>,
}

const ENGINE_WINDOW: i64 = 100_000;
const TOP: usize = 25;

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// Runs until the input channel closes. `resync` asks the feed to resubscribe after a checksum mismatch.
pub fn run(cfg: Config, rx: Receiver<Input>, out: broadcast::Sender<String>, resync: Arc<Notify>) {
    let mut mode = Mode::Replay;
    let mut mirror = L2Book::new(cfg.depth);
    let mut engine: Option<(ArrayBook, Flow)> = None;
    let mut hist = Histogram::<u64>::new_with_bounds(1, 1_000_000_000, 3).expect("valid bounds");
    let mut tape = VecDeque::with_capacity(40);
    let mut stats = Stats::default();
    let started = Instant::now();
    let (mut generated, mut window_ops, mut window_start) = (0u64, 0u64, Instant::now());
    let mut last_publish = Instant::now();

    loop {
        match rx.recv_timeout(Duration::from_millis(1)) {
            Ok(Input::Raw(raw)) => {
                stats.feed_msgs += 1;
                match kraken::parse(&raw, cfg.precision) {
                    Ok(Some(m)) => {
                        stats.checksums += 1;
                        // A snapshot means a new session or a replay loop: price may have jumped,
                        // so restart the engine around the new mid instead of keeping stale orders.
                        if m.snapshot {
                            engine = None;
                        }
                        if !kraken::apply(&mut mirror, &m) {
                            stats.mismatches += 1;
                            resync.notify_one();
                        }
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("unparseable message: {e:#}"),
                }
            }
            Ok(Input::Reset(m)) => {
                mode = m;
                mirror.clear();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        if let (Some(bid), Some(ask)) = (
            mirror.top(Side::Buy, 1).first(),
            mirror.top(Side::Sell, 1).first(),
        ) {
            let mid = (bid.0 + ask.0) / 2;
            let (_, flow) = engine.get_or_insert_with(|| {
                let p = Params {
                    max_offset: 4_000,
                    cancel_oldest: true,
                    ..Params::default()
                };
                (
                    ArrayBook::new(mid - ENGINE_WINDOW / 2, ENGINE_WINDOW as usize),
                    Flow::new(cfg.seed, mid, p),
                )
            });
            flow.mid = mid;
        }

        if let Some((book, flow)) = engine.as_mut() {
            // Catch up to the target rate, at most 1,000 ops per wake.
            let due = (started.elapsed().as_secs_f64() * cfg.rate as f64) as u64;
            for _ in 0..due.saturating_sub(generated).min(1_000) {
                generated += 1;
                let op = flow.next_op();
                if let Op::Submit(o) = op
                    && o.kind != book::OrderKind::Market
                    && !book.in_window(o.price)
                {
                    continue;
                }
                let t = Instant::now();
                let side = match op {
                    Op::Submit(o) => Some(o.side),
                    Op::Cancel(_) => None,
                };
                let trades = match op {
                    Op::Submit(o) => book.submit(o).trades,
                    Op::Cancel(id) => {
                        book.cancel(id);
                        Vec::new()
                    }
                };
                hist.saturating_record(t.elapsed().as_nanos() as u64);
                stats.orders += 1;
                window_ops += 1;
                stats.trades += trades.len() as u64;
                for tr in trades {
                    if tape.len() == 40 {
                        tape.pop_back();
                    }
                    let side = match side.expect("trades come from submits") {
                        Side::Buy => "buy",
                        Side::Sell => "sell",
                    };
                    tape.push_front(TapeEntry {
                        t_ms: now_ms(),
                        side,
                        price: tr.price,
                        qty: tr.qty,
                    });
                }
            }
        }

        if last_publish.elapsed() >= Duration::from_millis(100) {
            last_publish = Instant::now();
            let secs = window_start.elapsed().as_secs_f64();
            stats.ops_per_sec = window_ops as f64 / secs.max(1e-9);
            let us = |q: f64| hist.value_at_quantile(q) as f64 / 1000.0;
            (stats.p50_us, stats.p99_us, stats.p999_us) = (us(0.5), us(0.99), us(0.999));
            if secs >= 10.0 {
                hist.reset();
                (window_ops, window_start) = (0, Instant::now());
            }
            let engine_sides = engine.as_ref().map_or_else(Sides::default, |(b, _)| Sides {
                bids: b.depth(Side::Buy, TOP),
                asks: b.depth(Side::Sell, TOP),
            });
            let snap = Snapshot {
                mode,
                price_decimals: cfg.precision.price,
                qty_decimals: cfg.precision.qty,
                kraken: Sides {
                    bids: mirror.top(Side::Buy, TOP),
                    asks: mirror.top(Side::Sell, TOP),
                },
                engine: engine_sides,
                tape: &tape,
                stats: &stats,
            };
            // No subscribers is fine; the error only means nobody is watching.
            let _ = out.send(serde_json::to_string(&snap).expect("snapshot serializes"));
        }
    }
}
