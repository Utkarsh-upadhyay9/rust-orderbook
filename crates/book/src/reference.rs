//! Slow, obviously-correct book used only to check `Book` in property tests.
use crate::types::*;

#[derive(Default)]
pub struct RefBook {
    /// Resting orders in arrival order.
    orders: Vec<Order>,
}

impl RefBook {
    pub fn submit(&mut self, mut o: Order) -> Outcome {
        let mut out = Outcome::default();
        while o.qty > 0 {
            // Best opposite price that crosses; earliest arrival wins ties.
            let best = self
                .orders
                .iter()
                .enumerate()
                .filter(|(_, m)| m.side != o.side)
                .filter(|(_, m)| match (o.kind, o.side) {
                    (OrderKind::Market, _) => true,
                    (_, Side::Buy) => m.price <= o.price,
                    (_, Side::Sell) => m.price >= o.price,
                })
                .min_by_key(|(i, m)| {
                    (
                        if o.side == Side::Buy {
                            m.price
                        } else {
                            -m.price
                        },
                        *i,
                    )
                })
                .map(|(i, _)| i);
            let Some(i) = best else { break };
            if self.orders[i].owner == o.owner {
                out.self_cancelled.push(self.orders.remove(i));
                continue;
            }
            let m = &mut self.orders[i];
            let qty = o.qty.min(m.qty);
            out.trades.push(Trade {
                taker: o.id,
                maker: m.id,
                price: m.price,
                qty,
            });
            o.qty -= qty;
            m.qty -= qty;
            if m.qty == 0 {
                self.orders.remove(i);
            }
        }
        if o.qty > 0 && o.kind == OrderKind::Limit {
            self.orders.push(o);
        }
        out
    }

    pub fn cancel(&mut self, id: OrderId) -> Option<Order> {
        let i = self.orders.iter().position(|o| o.id == id)?;
        Some(self.orders.remove(i))
    }

    /// Top `n` levels as (price, total qty), best first.
    pub fn depth(&self, side: Side, n: usize) -> Vec<(Price, Qty)> {
        let mut prices: Vec<Price> = self
            .orders
            .iter()
            .filter(|o| o.side == side)
            .map(|o| o.price)
            .collect();
        prices.sort_unstable();
        prices.dedup();
        if side == Side::Buy {
            prices.reverse();
        }
        prices
            .into_iter()
            .take(n)
            .map(|p| {
                (
                    p,
                    self.orders
                        .iter()
                        .filter(|o| o.side == side && o.price == p)
                        .map(|o| o.qty)
                        .sum(),
                )
            })
            .collect()
    }
}
