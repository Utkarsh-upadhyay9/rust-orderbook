use book::*;

fn lim(id: OrderId, side: Side, price: Price, qty: Qty) -> Order {
    Order {
        id,
        owner: id as Owner,
        side,
        kind: OrderKind::Limit,
        price,
        qty,
    }
}

#[test]
fn rests_when_no_cross() {
    let mut b = Book::new();
    assert!(b.submit(lim(1, Side::Buy, 100, 5)).trades.is_empty());
    assert!(b.submit(lim(2, Side::Sell, 101, 5)).trades.is_empty());
    assert_eq!((b.best_bid(), b.best_ask()), (Some(100), Some(101)));
}

#[test]
fn time_priority_within_level_and_maker_price() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Sell, 100, 3));
    b.submit(lim(2, Side::Sell, 100, 3));
    b.submit(lim(3, Side::Sell, 99, 1));
    let t = b.submit(lim(4, Side::Buy, 101, 5)).trades;
    let got: Vec<_> = t.iter().map(|t| (t.maker, t.price, t.qty)).collect();
    assert_eq!(got, vec![(3, 99, 1), (1, 100, 3), (2, 100, 1)]);
    assert_eq!(b.depth(Side::Sell, 5), vec![(100, 2)]);
}

#[test]
fn partial_fill_rests_remainder() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Sell, 100, 2));
    assert_eq!(b.submit(lim(2, Side::Buy, 100, 5)).filled(), 2);
    assert_eq!(b.depth(Side::Buy, 1), vec![(100, 3)]);
    assert!(b.best_ask().is_none());
}

#[test]
fn market_and_ioc_never_rest() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Sell, 100, 2));
    let m = Order {
        id: 2,
        owner: 2,
        side: Side::Buy,
        kind: OrderKind::Market,
        price: 0,
        qty: 5,
    };
    assert_eq!(b.submit(m).filled(), 2);
    b.submit(lim(3, Side::Sell, 105, 2));
    let ioc = Order {
        id: 4,
        owner: 4,
        side: Side::Buy,
        kind: OrderKind::Ioc,
        price: 104,
        qty: 1,
    };
    assert!(b.submit(ioc).trades.is_empty());
    assert_eq!(b.len(), 1);
}

#[test]
fn self_match_cancels_resting_order() {
    let mut b = Book::new();
    b.submit(Order {
        owner: 7,
        ..lim(1, Side::Sell, 100, 2)
    });
    b.submit(lim(2, Side::Sell, 101, 2));
    let out = b.submit(Order {
        owner: 7,
        ..lim(3, Side::Buy, 101, 3)
    });
    assert_eq!(
        out.self_cancelled.iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![1]
    );
    assert_eq!(
        out.trades
            .iter()
            .map(|t| (t.maker, t.qty))
            .collect::<Vec<_>>(),
        vec![(2, 2)]
    );
    assert_eq!(b.depth(Side::Buy, 1), vec![(101, 1)]);
}

#[test]
fn cancel_removes_and_cleans_level() {
    let mut b = Book::new();
    b.submit(lim(1, Side::Buy, 100, 5));
    assert_eq!(b.cancel(1).map(|o| o.id), Some(1));
    assert_eq!(b.cancel(1), None);
    assert!(b.is_empty() && b.best_bid().is_none());
}
