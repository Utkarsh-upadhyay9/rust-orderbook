//! Property test: `Book` must match the slow reference book on random order flow.
use book::reference::RefBook;
use book::*;
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Op {
    Submit(Side, OrderKind, Price, Qty),
    Cancel(OrderId),
}

fn op() -> impl Strategy<Value = Op> {
    let side = prop_oneof![Just(Side::Buy), Just(Side::Sell)];
    let kind = prop_oneof![8 => Just(OrderKind::Limit), 1 => Just(OrderKind::Market), 1 => Just(OrderKind::Ioc)];
    prop_oneof![
        4 => (side, kind, 95i64..105, 1u64..20).prop_map(|(s, k, p, q)| Op::Submit(s, k, p, q)),
        1 => (0u64..200).prop_map(Op::Cancel),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]
    #[test]
    fn matches_reference(ops in prop::collection::vec(op(), 1..200)) {
        let (mut fast, mut slow) = (Book::new(), RefBook::default());
        for (id, op) in ops.into_iter().enumerate() {
            match op {
                Op::Submit(side, kind, price, qty) => {
                    let o = Order { id: id as OrderId, side, kind, price, qty };
                    prop_assert_eq!(fast.submit(o), slow.submit(o));
                }
                Op::Cancel(id) => prop_assert_eq!(fast.cancel(id), slow.cancel(id)),
            }
            // Invariant: book is never crossed after matching.
            if let (Some(b), Some(a)) = (fast.best_bid(), fast.best_ask()) {
                prop_assert!(b < a);
            }
            for s in [Side::Buy, Side::Sell] {
                prop_assert_eq!(fast.depth(s, 10), slow.depth(s, 10));
            }
        }
    }
}
