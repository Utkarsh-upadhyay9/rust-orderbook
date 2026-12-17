//! Property test: `Book` must produce the same fills and book as the slow reference.
mod common;
use book::reference::RefBook;
use book::*;
use common::*;
use proptest::prelude::*;

proptest! {
    #![proptest_config(config())]
    #[test]
    fn matches_reference(ops in ops()) {
        let (mut fast, mut slow) = (Book::new(), RefBook::default());
        for (id, op) in ops.into_iter().enumerate() {
            match op {
                Op::Submit(w, s, k, p, q) => {
                    let o = order(id, w, s, k, p, q);
                    prop_assert_eq!(fast.submit(o), slow.submit(o));
                }
                Op::Cancel(id) => prop_assert_eq!(fast.cancel(id), slow.cancel(id)),
            }
            for s in [Side::Buy, Side::Sell] {
                prop_assert_eq!(fast.depth(s, usize::MAX), slow.depth(s, usize::MAX));
            }
        }
    }
}
