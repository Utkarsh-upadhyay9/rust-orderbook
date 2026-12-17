/// Price in integer ticks. Never floats.
pub type Price = i64;
/// Quantity in integer lots.
pub type Qty = u64;
pub type OrderId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    pub fn opposite(self) -> Side {
        match self {
            Side::Buy => Side::Sell,
            Side::Sell => Side::Buy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderKind {
    /// Rests whatever does not fill.
    Limit,
    /// Fills at any price; remainder is dropped.
    Market,
    /// Fills up to the limit price; remainder is dropped.
    Ioc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub id: OrderId,
    pub side: Side,
    pub kind: OrderKind,
    /// Ignored for Market orders.
    pub price: Price,
    pub qty: Qty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trade {
    pub taker: OrderId,
    pub maker: OrderId,
    /// Always the resting (maker) order's price.
    pub price: Price,
    pub qty: Qty,
}
