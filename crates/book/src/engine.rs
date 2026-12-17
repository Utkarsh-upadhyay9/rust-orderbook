use crate::book::Book;
use crate::types::*;

impl Book {
    /// Matches an incoming order with price-time priority.
    /// Limit remainders rest; Market and IOC remainders are dropped.
    /// A resting order from the same owner is cancelled instead of traded.
    /// Panics on a duplicate resting id: ids are the caller's contract.
    pub fn submit(&mut self, mut o: Order) -> Outcome {
        assert!(
            !self.index.contains_key(&o.id),
            "duplicate order id {}",
            o.id
        );
        let mut out = Outcome::default();
        while o.qty > 0 {
            let best = match o.side {
                Side::Buy => self.best_ask(),
                Side::Sell => self.best_bid(),
            };
            let Some(price) = best else { break };
            let crosses = match (o.kind, o.side) {
                (OrderKind::Market, _) => true,
                (_, Side::Buy) => price <= o.price,
                (_, Side::Sell) => price >= o.price,
            };
            if !crosses {
                break;
            }
            // Borrow the opposite side and the index separately.
            let (levels, index) = match o.side {
                Side::Buy => (&mut self.asks, &mut self.index),
                Side::Sell => (&mut self.bids, &mut self.index),
            };
            let level = levels.get_mut(&price).expect("best level exists");
            while o.qty > 0 {
                let Some(maker) = level.front_mut() else {
                    break;
                };
                if maker.owner == o.owner {
                    let m = level.pop_front().expect("front exists");
                    index.remove(&m.id);
                    out.self_cancelled.push(m);
                    continue;
                }
                let qty = o.qty.min(maker.qty);
                out.trades.push(Trade {
                    taker: o.id,
                    maker: maker.id,
                    price,
                    qty,
                });
                o.qty -= qty;
                maker.qty -= qty;
                if maker.qty == 0 {
                    let id = maker.id;
                    level.pop_front();
                    index.remove(&id);
                }
            }
            if level.is_empty() {
                levels.remove(&price);
            }
        }
        if o.qty > 0 && o.kind == OrderKind::Limit {
            self.rest(o);
        }
        out
    }
}
