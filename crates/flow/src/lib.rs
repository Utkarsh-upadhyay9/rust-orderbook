//! Seeded synthetic order flow: a random walk around a mid price.
//! Same seed, same orders, so load runs are reproducible.
use book::{Order, OrderId, OrderKind, Price, Side};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Submit(Order),
    Cancel(OrderId),
}

#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// Share of ops that cancel a previously sent order.
    pub cancel_ratio: f64,
    /// Share of submits that are market orders; the same share again are IOC.
    pub market_ratio: f64,
    /// Mean distance from mid, in ticks, of a limit order's price.
    pub mean_offset: f64,
    /// Share of limit orders priced through mid (aggressive).
    pub cross_ratio: f64,
    /// Furthest a price may sit from mid, in ticks.
    pub max_offset: i64,
    pub owners: u32,
    /// Cancel the oldest order instead of a random one, so liquidity left at a
    /// stale mid decays first. The live view uses this to follow a fast-moving mid.
    pub cancel_oldest: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            cancel_ratio: 0.4,
            market_ratio: 0.03,
            mean_offset: 20.0,
            cross_ratio: 0.1,
            max_offset: 2_000,
            owners: 100,
            cancel_oldest: false,
        }
    }
}

pub struct Flow {
    rng: StdRng,
    pub mid: Price,
    anchor: Price,
    next_id: OrderId,
    live: VecDeque<OrderId>,
    p: Params,
}

impl Flow {
    pub fn new(seed: u64, mid: Price, p: Params) -> Self {
        Self {
            rng: StdRng::seed_from_u64(seed),
            mid,
            anchor: mid,
            next_id: 1,
            live: VecDeque::new(),
            p,
        }
    }

    pub fn next_op(&mut self) -> Op {
        // Mid walks one tick at a time, kept within max_offset/2 of where it started
        // so every price stays inside a fixed book window.
        if self.rng.random_bool(0.05) {
            let step = if self.rng.random_bool(0.5) { 1 } else { -1 };
            let half = self.p.max_offset / 2;
            self.mid = (self.mid + step).clamp(self.anchor - half, self.anchor + half);
        }
        if !self.live.is_empty() && self.rng.random_bool(self.p.cancel_ratio) {
            if self.p.cancel_oldest {
                return Op::Cancel(self.live.pop_front().expect("non-empty"));
            }
            let i = self.rng.random_range(0..self.live.len());
            return Op::Cancel(self.live.swap_remove_back(i).expect("index in range"));
        }
        let side = if self.rng.random_bool(0.5) {
            Side::Buy
        } else {
            Side::Sell
        };
        let r: f64 = self.rng.random();
        let kind = if r < self.p.market_ratio {
            OrderKind::Market
        } else if r < 2.0 * self.p.market_ratio {
            OrderKind::Ioc
        } else {
            OrderKind::Limit
        };
        // Exponential offset from mid; passive orders sit behind mid, aggressive ones cross it.
        let u: f64 = self.rng.random_range(f64::EPSILON..1.0);
        let off = ((-u.ln() * self.p.mean_offset) as i64 + 1).min(self.p.max_offset / 2);
        let passive = !self.rng.random_bool(self.p.cross_ratio);
        let price = match (side, passive) {
            (Side::Buy, true) | (Side::Sell, false) => self.mid - off,
            (Side::Buy, false) | (Side::Sell, true) => self.mid + off,
        };
        let id = self.next_id;
        self.next_id += 1;
        if kind == OrderKind::Limit {
            self.live.push_back(id);
        }
        let owner = self.rng.random_range(0..self.p.owners);
        let qty = self.rng.random_range(1..=100);
        Op::Submit(Order {
            id,
            owner,
            side,
            kind,
            price,
            qty,
        })
    }

    /// The lowest and highest price this flow can produce.
    pub fn price_range(&self) -> (Price, Price) {
        (
            self.anchor - self.p.max_offset,
            self.anchor + self.p.max_offset,
        )
    }

    pub fn take(&mut self, n: usize) -> Vec<Op> {
        (0..n).map(|_| self.next_op()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_ops_and_prices_stay_in_range() {
        let mut a = Flow::new(7, 450_000, Params::default());
        let mut b = Flow::new(7, 450_000, Params::default());
        let (lo, hi) = a.price_range();
        let ops = a.take(100_000);
        assert_eq!(ops, b.take(100_000));
        assert!(ops.iter().all(|op| match op {
            Op::Submit(o) => (lo..=hi).contains(&o.price),
            Op::Cancel(_) => true,
        }));
        let cancels = ops.iter().filter(|o| matches!(o, Op::Cancel(_))).count();
        assert!((35_000..45_000).contains(&cancels), "cancels={cancels}");
    }
}
