use book::{ArrayBook, Book, Matching};
use flow::{Flow, Op, Params};
use hdrhistogram::Histogram;
use std::hint::black_box;
use std::time::Instant;

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Engine {
    Btree,
    Array,
}

const MID: book::Price = 450_000;

fn fresh(engine: Engine, flow: &Flow) -> Box<dyn Matching> {
    let (lo, hi) = flow.price_range();
    match engine {
        Engine::Btree => Box::new(Book::new()),
        Engine::Array => Box::new(ArrayBook::new(lo, (hi - lo + 1) as usize)),
    }
}

fn apply(book: &mut dyn Matching, op: Op) -> usize {
    match op {
        Op::Submit(o) => book.submit(o).trades.len(),
        Op::Cancel(id) => book.cancel(id).is_some() as usize,
    }
}

/// Ops are generated up front so only matching is timed.
/// Pass 1 (untimed per op) gives throughput; pass 2 times every op into an HDR histogram.
pub fn run(engine: Engine, n: usize, seed: u64) {
    let mut flow = Flow::new(seed, MID, Params::default());
    let ops = flow.take(n);

    let mut book = fresh(engine, &flow);
    let start = Instant::now();
    let mut events = 0;
    for &op in &ops {
        events += apply(black_box(book.as_mut()), op);
    }
    let secs = start.elapsed().as_secs_f64();

    let mut book = fresh(engine, &flow);
    let mut h = Histogram::<u64>::new_with_bounds(1, 1_000_000_000, 3).expect("valid bounds");
    for &op in &ops {
        let t = Instant::now();
        black_box(apply(book.as_mut(), op));
        h.saturating_record(t.elapsed().as_nanos() as u64);
    }
    let us = |q: f64| h.value_at_quantile(q) as f64 / 1000.0;
    println!(
        "engine={engine:?} ops={n} seed={seed} events={events} ops_per_sec={:.0} p50_us={:.3} p99_us={:.3} p99.9_us={:.3} max_us={:.1}",
        n as f64 / secs,
        us(0.5),
        us(0.99),
        us(0.999),
        h.max() as f64 / 1000.0
    );
}
