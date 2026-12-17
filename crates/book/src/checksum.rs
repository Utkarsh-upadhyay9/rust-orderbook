//! Kraken WS v2 book checksum: CRC32 over the top 10 asks (low to high) then the
//! top 10 bids (high to low). Each level is the price then the qty, each written
//! at the pair's precision with the decimal point and leading zeros removed.
//! For integer ticks and lots that is just the integer in base 10.
use crate::l2::L2Book;
use crate::types::Side;
use std::fmt::Write;

pub fn checksum_string(book: &L2Book) -> String {
    let mut s = String::new();
    for side in [Side::Sell, Side::Buy] {
        for (p, q) in book.top(side, 10) {
            write!(s, "{p}{q}").unwrap();
        }
    }
    s
}

pub fn checksum(book: &L2Book) -> u32 {
    crc32fast::hash(checksum_string(book).as_bytes())
}
