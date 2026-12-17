//! Price-time-priority limit order book. No I/O, no async.
mod book;
mod book_array;
pub mod checksum;
mod engine;
pub mod l2;
pub mod reference;
mod types;

pub use book::Book;
pub use book_array::ArrayBook;
pub use types::*;

/// The operations every engine layout supports, so tests and benches can run any of them.
pub trait Matching {
    fn submit(&mut self, o: Order) -> Outcome;
    fn cancel(&mut self, id: OrderId) -> Option<Order>;
    fn depth(&self, side: Side, n: usize) -> Vec<(Price, Qty)>;
}

macro_rules! matching {
    ($($t:ty),*) => {$(
        impl Matching for $t {
            fn submit(&mut self, o: Order) -> Outcome { <$t>::submit(self, o) }
            fn cancel(&mut self, id: OrderId) -> Option<Order> { <$t>::cancel(self, id) }
            fn depth(&self, side: Side, n: usize) -> Vec<(Price, Qty)> { <$t>::depth(self, side, n) }
        }
    )*};
}
matching!(Book, ArrayBook, reference::RefBook);
