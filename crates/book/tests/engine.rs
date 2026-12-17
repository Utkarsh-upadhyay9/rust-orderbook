use book::*;

fn lim(id: OrderId, side: Side, price: Price, qty: Qty) -> Order {
    Order {
        id,
        side,
        kind: OrderKind::Limit,
        price,
        qty,
    }
}

#[test]
fn rests_when_no_cross() {
    let mut b = Book::new();
    assert!(b.submit(lim(1, Side::Buy, 100, 5)).is_empty());
    assert!(b.submit(lim(2, Side::Sell, 101, 5)).is_empty());
    assert_eq!((b.best_bid(), b.best_ask()), (Some(100), Some(101)));
}

#[test]
fn time_priority_within_level_and_maker_price() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Sell, 100, 3));
    b.submit(lim(2, Side::Sell, 100, 3));
    b.submit(lim(3, Side::Sell, 99, 1));
    let t = b.submit(lim(4, Side::Buy, 101, 5));
    let got: Vec<_> = t.iter().map(|t| (t.maker, t.price, t.qty)).collect();
    assert_eq!(got, vec![(3, 99, 1), (1, 100, 3), (2, 100, 1)]);
    assert_eq!(b.depth(Side::Sell, 5), vec![(100, 2)]);
}

#[test]
fn market_and_ioc_never_rest() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Sell, 100, 2));
    let t = b.submit(Order {
        id: 2,
        side: Side::Buy,
        kind: OrderKind::Market,
        price: 0,
        qty: 5,
    });
    assert_eq!(t.iter().map(|t| t.qty).sum::<u64>(), 2);
    b.submit(lim(3, Side::Sell, 105, 2));
    assert!(b
        .submit(Order {
            id: 4,
            side: Side::Buy,
            kind: OrderKind::Ioc,
            price: 104,
            qty: 1
        })
        .is_empty());
    assert_eq!(b.len(), 1);
}

#[test]
fn cancel_removes_and_cleans_level() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Buy, 100, 5));
    assert_eq!(b.cancel(1).map(|o| o.id), Some(1));
    assert_eq!(b.cancel(1), None);
    assert!(b.is_empty() && b.best_bid().is_none());
}
