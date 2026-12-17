use book::Side;
use book::checksum::{checksum, checksum_string};
use book::l2::L2Book;

#[test]
fn string_is_asks_low_to_high_then_bids_high_to_low() {
    // BTC/USD: price 1 decimal, qty 8 decimals. 45285.2 x 0.00100000 -> "452852" + "100000".
    let mut b = L2Book::new(10);
    b.set(Side::Sell, 452_853, 50_000_000);
    b.set(Side::Sell, 452_852, 100_000);
    b.set(Side::Buy, 452_850, 1);
    b.set(Side::Buy, 452_851, 2);
    assert_eq!(
        checksum_string(&b),
        concat!("452852100000", "45285350000000", "4528512", "4528501")
    );
    assert_eq!(
        checksum(&b),
        crc32fast::hash(checksum_string(&b).as_bytes())
    );
}

#[test]
fn only_top_ten_count_and_truncate_keeps_best() {
    let mut b = L2Book::new(10);
    for i in 0..15 {
        b.set(Side::Buy, 100 - i, 1);
        b.set(Side::Sell, 200 + i, 1);
    }
    let before = checksum(&b);
    b.truncate();
    assert_eq!((b.bids.len(), b.asks.len()), (10, 10));
    assert_eq!(b.top(Side::Buy, 1), vec![(100, 1)]);
    assert_eq!(checksum(&b), before);
}
