use crate::types::*;
use std::collections::{BTreeMap, HashMap, VecDeque};

/// One FIFO queue of resting orders per price level.
pub type Level = VecDeque<Order>;

#[derive(Default, Debug)]
pub struct Book {
    pub(crate) bids: BTreeMap<Price, Level>,
    pub(crate) asks: BTreeMap<Price, Level>,
    /// Where each resting order lives, so cancel can find its level.
    pub(crate) index: HashMap<OrderId, (Side, Price)>,
}

impl Book {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn side_mut(&mut self, side: Side) -> &mut BTreeMap<Price, Level> {
        match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        }
    }

    pub fn best_bid(&self) -> Option<Price> {
        self.bids.keys().next_back().copied()
    }

    pub fn best_ask(&self) -> Option<Price> {
        self.asks.keys().next().copied()
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Total resting qty on one side.
    pub fn total_qty(&self, side: Side) -> Qty {
        let levels = match side {
            Side::Buy => &self.bids,
            Side::Sell => &self.asks,
        };
        levels.values().flatten().map(|o| o.qty).sum()
    }

    /// Top `n` levels as (price, total qty), best first.
    pub fn depth(&self, side: Side, n: usize) -> Vec<(Price, Qty)> {
        let sum = |(p, l): (&Price, &Level)| (*p, l.iter().map(|o| o.qty).sum());
        match side {
            Side::Buy => self.bids.iter().rev().take(n).map(sum).collect(),
            Side::Sell => self.asks.iter().take(n).map(sum).collect(),
        }
    }

    pub(crate) fn rest(&mut self, o: Order) {
        self.index.insert(o.id, (o.side, o.price));
        self.side_mut(o.side)
            .entry(o.price)
            .or_default()
            .push_back(o);
    }

    /// Removes a resting order. Returns it if it was in the book.
    // shortcut: linear scan inside the level, O(orders at that price); swap for a slab index if benches show it matters.
    pub fn cancel(&mut self, id: OrderId) -> Option<Order> {
        let (side, price) = self.index.remove(&id)?;
        let levels = self.side_mut(side);
        let level = levels.get_mut(&price)?;
        let pos = level.iter().position(|o| o.id == id)?;
        let o = level.remove(pos);
        if level.is_empty() {
            levels.remove(&price);
        }
        o
    }
}
