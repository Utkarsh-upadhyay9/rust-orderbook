//! Property test: every engine layout must produce the same fills and book as the slow reference.
mod common;
use book::reference::RefBook;
use book::*;
use common::*;
use proptest::prelude::*;

fn check(fast: &mut impl Matching, ops: Vec<Op>) -> Result<(), TestCaseError> {
    let mut slow = RefBook::default();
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
    Ok(())
}

proptest! {
    #![proptest_config(config())]
    #[test]
    fn btree_matches_reference(ops in ops()) {
        check(&mut Book::new(), ops)?;
    }

    #[test]
    fn array_matches_reference(ops in ops()) {
        // Test prices are 95..105; a window starting at 90 covers them.
        check(&mut ArrayBook::new(90, 32), ops)?;
    }
}
