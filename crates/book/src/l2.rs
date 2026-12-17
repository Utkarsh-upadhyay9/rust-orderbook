//! L2 book mirrored from an exchange feed: aggregate qty per price, no order ids.
use crate::types::{Price, Qty, Side};
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone)]
pub struct L2Book {
    pub bids: BTreeMap<Price, Qty>,
    pub asks: BTreeMap<Price, Qty>,
    /// Subscribed depth; levels beyond it are dropped after each update, as Kraken requires.
    pub depth: usize,
}

impl L2Book {
    pub fn new(depth: usize) -> Self {
        Self {
            depth,
            ..Default::default()
        }
    }

    pub fn clear(&mut self) {
        self.bids.clear();
        self.asks.clear();
    }

    /// Sets a level's qty; qty 0 deletes it.
    pub fn set(&mut self, side: Side, price: Price, qty: Qty) {
        let levels = match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        };
        if qty == 0 {
            levels.remove(&price);
        } else {
            levels.insert(price, qty);
        }
    }

    /// Drops levels worse than the subscribed depth.
    pub fn truncate(&mut self) {
        while self.bids.len() > self.depth {
            self.bids.pop_first();
        }
        while self.asks.len() > self.depth {
            self.asks.pop_last();
        }
    }

    /// Best `n` levels, best first.
    pub fn top(&self, side: Side, n: usize) -> Vec<(Price, Qty)> {
        let it = |(p, q): (&Price, &Qty)| (*p, *q);
        match side {
            Side::Buy => self.bids.iter().rev().take(n).map(it).collect(),
            Side::Sell => self.asks.iter().take(n).map(it).collect(),
        }
    }
}
