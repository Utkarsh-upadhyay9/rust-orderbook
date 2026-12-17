//! Property test: invariants that must hold after every operation.
mod common;
use book::*;
use common::*;
use proptest::prelude::*;

proptest! {
    #![proptest_config(config())]
    #[test]
    fn invariants_hold(ops in ops()) {
        let mut b = Book::new();
        for (id, op) in ops.into_iter().enumerate() {
            let before = b.total_qty(Side::Buy) + b.total_qty(Side::Sell);
            let expected = match op {
                Op::Submit(w, s, k, p, q) => {
                    let out = b.submit(order(id, w, s, k, p, q));
                    let filled = out.filled();
                    prop_assert!(filled <= q, "overfilled taker");
                    prop_assert!(out.trades.iter().all(|t| t.qty > 0), "zero-qty trade");
                    let smp: Qty = out.self_cancelled.iter().map(|o| o.qty).sum();
                    let rested = if k == OrderKind::Limit { q - filled } else { 0 };
                    // Quantity conserved: fills leave the book, a limit remainder joins it.
                    before - filled - smp + rested
                }
                Op::Cancel(id) => before - b.cancel(id).map_or(0, |o| o.qty),
            };
            prop_assert_eq!(b.total_qty(Side::Buy) + b.total_qty(Side::Sell), expected);
            // No crossed book, and every resting order has qty > 0.
            if let (Some(bid), Some(ask)) = (b.best_bid(), b.best_ask()) {
                prop_assert!(bid < ask, "crossed book {} >= {}", bid, ask);
            }
            for s in [Side::Buy, Side::Sell] {
                prop_assert!(b.depth(s, usize::MAX).iter().all(|&(_, q)| q > 0));
            }
        }
    }
}
