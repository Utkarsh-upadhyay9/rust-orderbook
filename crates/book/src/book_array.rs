//! Challenger layout: a flat array of price levels over a fixed tick window,
//! orders in a slab with an intrusive doubly linked FIFO per level.
//! Cancel is O(1): id -> slab key, then unlink.
use crate::types::*;
use slab::Slab;

const NIL: u32 = u32::MAX;

#[derive(Debug)]
struct Node {
    order: Order,
    prev: u32,
    next: u32,
}

#[derive(Clone, Copy, Debug)]
struct Level {
    head: u32,
    tail: u32,
    qty: Qty,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            head: NIL,
            tail: NIL,
            qty: 0,
        }
    }
}

#[derive(Debug)]
pub struct ArrayBook {
    base: Price,
    bids: Vec<Level>,
    asks: Vec<Level>,
    best_bid: Option<usize>,
    best_ask: Option<usize>,
    resting: [usize; 2],
    nodes: Slab<Node>,
    index: IdMap<u32>,
}

fn s(side: Side) -> usize {
    side as usize
}

impl ArrayBook {
    /// Accepts resting prices in `[base, base + ticks)`.
    // shortcut: fixed window, limit orders outside it panic; recenter the window if live prices can drift that far.
    pub fn new(base: Price, ticks: usize) -> Self {
        Self {
            base,
            bids: vec![Level::default(); ticks],
            asks: vec![Level::default(); ticks],
            best_bid: None,
            best_ask: None,
            resting: [0; 2],
            nodes: Slab::with_capacity(1 << 16),
            index: IdMap::with_capacity_and_hasher(1 << 16, Default::default()),
        }
    }

    fn slot(&self, price: Price) -> usize {
        let i = price - self.base;
        assert!(
            i >= 0 && (i as usize) < self.bids.len(),
            "price {price} outside book window"
        );
        i as usize
    }

    fn levels(&mut self, side: Side) -> &mut Vec<Level> {
        match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        }
    }

    /// True if a limit order at `price` can rest in this book's window.
    pub fn in_window(&self, price: Price) -> bool {
        (self.base..self.base + self.bids.len() as Price).contains(&price)
    }

    pub fn best_bid(&self) -> Option<Price> {
        self.best_bid.map(|i| self.base + i as Price)
    }

    pub fn best_ask(&self) -> Option<Price> {
        self.best_ask.map(|i| self.base + i as Price)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn rest(&mut self, o: Order) {
        let i = self.slot(o.price);
        let tail = self.levels(o.side)[i].tail;
        let key = self.nodes.insert(Node {
            order: o,
            prev: tail,
            next: NIL,
        }) as u32;
        if tail == NIL {
            self.levels(o.side)[i].head = key;
        } else {
            self.nodes[tail as usize].next = key;
        }
        let level = &mut self.levels(o.side)[i];
        level.tail = key;
        level.qty += o.qty;
        self.index.insert(o.id, key);
        self.resting[s(o.side)] += 1;
        match o.side {
            Side::Buy => self.best_bid = Some(self.best_bid.map_or(i, |b| b.max(i))),
            Side::Sell => self.best_ask = Some(self.best_ask.map_or(i, |a| a.min(i))),
        }
    }

    fn unlink(&mut self, key: u32) -> Order {
        let Node { order, prev, next } = self.nodes.remove(key as usize);
        let i = self.slot(order.price);
        if prev != NIL {
            self.nodes[prev as usize].next = next;
        }
        if next != NIL {
            self.nodes[next as usize].prev = prev;
        }
        let level = &mut self.levels(order.side)[i];
        if prev == NIL {
            level.head = next;
        }
        if next == NIL {
            level.tail = prev;
        }
        level.qty -= order.qty;
        let emptied = level.head == NIL;
        self.index.remove(&order.id);
        self.resting[s(order.side)] -= 1;
        if emptied {
            self.rescan(order.side, i);
        }
        order
    }

    /// After level `i` empties, move the best pointer if it pointed there.
    fn rescan(&mut self, side: Side, i: usize) {
        let empty = self.resting[s(side)] == 0;
        match side {
            Side::Buy if self.best_bid == Some(i) => {
                self.best_bid = if empty {
                    None
                } else {
                    (0..i).rev().find(|&j| self.bids[j].head != NIL)
                };
            }
            Side::Sell if self.best_ask == Some(i) => {
                self.best_ask = if empty {
                    None
                } else {
                    (i + 1..self.asks.len()).find(|&j| self.asks[j].head != NIL)
                };
            }
            _ => {}
        }
    }

    pub fn submit(&mut self, mut o: Order) -> Outcome {
        assert!(
            !self.index.contains_key(&o.id),
            "duplicate order id {}",
            o.id
        );
        let mut out = Outcome::default();
        while o.qty > 0 {
            let best = match o.side {
                Side::Buy => self.best_ask,
                Side::Sell => self.best_bid,
            };
            let Some(i) = best else { break };
            let price = self.base + i as Price;
            let crosses = match (o.kind, o.side) {
                (OrderKind::Market, _) => true,
                (_, Side::Buy) => price <= o.price,
                (_, Side::Sell) => price >= o.price,
            };
            if !crosses {
                break;
            }
            let key = self.levels(o.side.opposite())[i].head;
            let maker = &mut self.nodes[key as usize].order;
            if maker.owner == o.owner {
                let m = self.unlink(key);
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
            let done = maker.qty == 0;
            self.levels(o.side.opposite())[i].qty -= qty;
            if done {
                self.unlink(key);
            }
        }
        if o.qty > 0 && o.kind == OrderKind::Limit {
            self.rest(o);
        }
        out
    }

    pub fn cancel(&mut self, id: OrderId) -> Option<Order> {
        let key = *self.index.get(&id)?;
        Some(self.unlink(key))
    }

    /// Top `n` levels as (price, total qty), best first.
    pub fn depth(&self, side: Side, n: usize) -> Vec<(Price, Qty)> {
        let (levels, best) = match side {
            Side::Buy => (&self.bids, self.best_bid),
            Side::Sell => (&self.asks, self.best_ask),
        };
        let Some(b) = best else { return vec![] };
        let at =
            |j: usize| (levels[j].head != NIL).then(|| (self.base + j as Price, levels[j].qty));
        match side {
            Side::Buy => (0..=b).rev().filter_map(at).take(n).collect(),
            Side::Sell => (b..levels.len()).filter_map(at).take(n).collect(),
        }
    }
}
