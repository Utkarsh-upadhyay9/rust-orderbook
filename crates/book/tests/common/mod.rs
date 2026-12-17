//! Random order flow shared by the property tests.
#![allow(dead_code)]
use book::*;
use proptest::prelude::*;

#[derive(Debug, Clone)]
pub enum Op {
    Submit(Owner, Side, OrderKind, Price, Qty),
    Cancel(OrderId),
}

pub fn op() -> impl Strategy<Value = Op> {
    let side = prop_oneof![Just(Side::Buy), Just(Side::Sell)];
    let kind = prop_oneof![8 => Just(OrderKind::Limit), 1 => Just(OrderKind::Market), 1 => Just(OrderKind::Ioc)];
    prop_oneof![
        4 => (0u32..4, side, kind, 95i64..105, 1u64..20).prop_map(|(w, s, k, p, q)| Op::Submit(w, s, k, p, q)),
        1 => (0u64..200).prop_map(Op::Cancel),
    ]
}

pub fn ops() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec(op(), 1..200)
}

/// Cases per property; CI raises it with PROPTEST_CASES.
pub fn config() -> ProptestConfig {
    ProptestConfig::with_cases(
        std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1000),
    )
}

pub fn order(
    id: usize,
    owner: Owner,
    side: Side,
    kind: OrderKind,
    price: Price,
    qty: Qty,
) -> Order {
    Order {
        id: id as OrderId,
        owner,
        side,
        kind,
        price,
        qty,
    }
}
