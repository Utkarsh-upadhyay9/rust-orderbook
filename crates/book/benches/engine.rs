//! criterion micro-benchmarks for both book layouts: insert, cancel, cross, mixed flow.
use book::{ArrayBook, Book, Matching, Order, OrderKind, Side};
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use flow::{Flow, Op, Params};
use std::hint::black_box;

const MID: i64 = 450_000;
const N: usize = 10_000;

type NewBook = fn() -> Box<dyn Matching>;

fn engines() -> [(&'static str, NewBook); 2] {
    [
        ("btree", || Box::new(Book::new())),
        ("array", || Box::new(ArrayBook::new(MID - 4_096, 8_192))),
    ]
}

fn lim(id: u64, side: Side, price: i64) -> Order {
    Order {
        id,
        owner: id as u32,
        side,
        kind: OrderKind::Limit,
        price,
        qty: 10,
    }
}

/// N passive bids spread over 100 levels.
fn resting() -> Vec<Order> {
    (0..N as u64)
        .map(|i| lim(i, Side::Buy, MID - 1 - (i % 100) as i64))
        .collect()
}

fn bench(c: &mut Criterion) {
    let mut flow = Flow::new(42, MID, Params::default());
    let mixed = flow.take(N);
    for (name, new) in engines() {
        let mut g = c.benchmark_group(name);
        g.throughput(criterion::Throughput::Elements(N as u64));
        g.bench_function("insert", |b| {
            b.iter_batched(
                new,
                |mut bk| resting().into_iter().for_each(|o| drop(bk.submit(o))),
                BatchSize::LargeInput,
            )
        });
        g.bench_function("cancel", |b| {
            let setup = || {
                let mut bk = new();
                resting().into_iter().for_each(|o| drop(bk.submit(o)));
                bk
            };
            b.iter_batched(
                setup,
                |mut bk| {
                    (0..N as u64).for_each(|id| {
                        black_box(bk.cancel(id));
                    })
                },
                BatchSize::LargeInput,
            )
        });
        g.bench_function("cross", |b| {
            let setup = || {
                let mut bk = new();
                resting().into_iter().for_each(|o| drop(bk.submit(o)));
                bk
            };
            // Each sell takes one resting bid.
            let sells: Vec<_> = (0..N as u64)
                .map(|i| Order {
                    qty: 10,
                    ..lim(N as u64 + i, Side::Sell, MID - 200)
                })
                .collect();
            b.iter_batched(
                setup,
                |mut bk| sells.iter().for_each(|&o| drop(black_box(bk.submit(o)))),
                BatchSize::LargeInput,
            )
        });
        g.bench_function("mixed_flow", |b| {
            b.iter_batched(
                new,
                |mut bk| {
                    for &op in &mixed {
                        match op {
                            Op::Submit(o) => drop(black_box(bk.submit(o))),
                            Op::Cancel(id) => {
                                black_box(bk.cancel(id));
                            }
                        }
                    }
                },
                BatchSize::LargeInput,
            )
        });
        g.finish();
    }
}

criterion_group!(benches, bench);
criterion_main!(benches);
