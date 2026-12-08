//! Round s60: a voucher's series, external reference and price level, which most vouchers leave
//! empty, are held as a boxed `str` (two words) instead of a `String` (three words), so every
//! voucher in the books is three words smaller (spec section 8, memory < 500 MB at 1,000,000
//! vouchers).
//!
//! provenance: derived. Round s32's bound (`s32_voucher_size.rs`, from the size measured at
//! 2338059a less what was boxed or made a thin list since) less, for each of the three fields,
//! the difference between an optional `String` and an optional boxed `str`, worked out from the
//! types, not from the new layout.

use std::mem::size_of;

use ledgerly_core::TallyRef;
use ledgerly_model::{StoredGst, Voucher};

/// The size of a `Voucher` at 2338059a, measured (see `s32_voucher_size.rs`).
const VOUCHER_AT_2338059A: usize = 392;

#[test]
fn a_voucher_without_a_series_reference_or_price_level_is_three_words_smaller() {
    let pointer = size_of::<usize>();
    let boxed =
        (size_of::<Option<StoredGst>>() - pointer) + (size_of::<Option<TallyRef>>() - pointer);
    let lists = 3 * (size_of::<Vec<u8>>() - pointer);
    let texts = 3 * (size_of::<Option<String>>() - size_of::<Option<Box<str>>>());
    let bound = VOUCHER_AT_2338059A - boxed - lists - texts;
    assert!(
        size_of::<Voucher>() <= bound,
        "a voucher takes {} bytes in line; at most {bound} expected",
        size_of::<Voucher>()
    );
}
