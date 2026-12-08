//! Round s63: a voucher's narration is held as a boxed `str` (two words) instead of a `String`
//! (three words), so every voucher in the books is one word smaller (spec section 8, memory
//! < 500 MB at 1,000,000 vouchers). The stored form is unchanged: serde writes both as a string.
//!
//! provenance: derived. Round s60's bound (`s60_voucher_size.rs`, itself derived from the size
//! measured at 2338059a) less the difference between a `String` and a boxed `str`, worked out
//! from the types, not from the new layout.

use std::mem::size_of;

use ledgerly_core::TallyRef;
use ledgerly_model::{StoredGst, Voucher};

/// The size of a `Voucher` at 2338059a, measured (see `s32_voucher_size.rs`).
const VOUCHER_AT_2338059A: usize = 392;

#[test]
fn a_voucher_holds_its_narration_in_two_words() {
    let pointer = size_of::<usize>();
    let boxed =
        (size_of::<Option<StoredGst>>() - pointer) + (size_of::<Option<TallyRef>>() - pointer);
    let lists = 3 * (size_of::<Vec<u8>>() - pointer);
    let texts = 3 * (size_of::<Option<String>>() - size_of::<Option<Box<str>>>());
    let narration = size_of::<String>() - size_of::<Box<str>>();
    let bound = VOUCHER_AT_2338059A - boxed - lists - texts - narration;
    assert!(
        size_of::<Voucher>() <= bound,
        "a voucher takes {} bytes in line; at most {bound} expected",
        size_of::<Voucher>()
    );
}
