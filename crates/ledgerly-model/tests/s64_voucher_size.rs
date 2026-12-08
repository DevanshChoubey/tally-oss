//! Round s64: a voucher's unknown imported fields (rule A9) are held behind one pointer, which is
//! null while there are none, instead of a map held in line (three words), and its number as a
//! boxed `str` (two words) instead of a `String` (three), so every voucher in the books is three
//! words smaller (spec section 8, memory < 500 MB at 1,000,000 vouchers). The stored form is
//! unchanged: the fields are written as a map, empty or not, and the number as a string.
//!
//! provenance: derived. Round s63's bound (`s63_voucher_size.rs`, itself derived from the size
//! measured at 2338059a) less the difference between a map held in line and one pointer, worked
//! out from the types, not from the new layout.

use std::collections::BTreeMap;
use std::mem::size_of;

use ledgerly_core::TallyRef;
use ledgerly_model::{StoredGst, Voucher};

/// The size of a `Voucher` at 2338059a, measured (see `s32_voucher_size.rs`).
const VOUCHER_AT_2338059A: usize = 392;

#[test]
fn a_voucher_holds_its_unknown_fields_behind_one_pointer() {
    let pointer = size_of::<usize>();
    let boxed =
        (size_of::<Option<StoredGst>>() - pointer) + (size_of::<Option<TallyRef>>() - pointer);
    let lists = 3 * (size_of::<Vec<u8>>() - pointer);
    let texts = 3 * (size_of::<Option<String>>() - size_of::<Option<Box<str>>>());
    let narration = size_of::<String>() - size_of::<Box<str>>();
    let extra = size_of::<BTreeMap<String, String>>() - pointer;
    let bound = VOUCHER_AT_2338059A - boxed - lists - texts - narration - extra;
    assert!(
        size_of::<Voucher>() <= bound,
        "a voucher takes {} bytes in line; at most {bound} expected",
        size_of::<Voucher>()
    );
}

#[test]
fn a_voucher_holds_its_number_in_two_words() {
    let pointer = size_of::<usize>();
    let boxed =
        (size_of::<Option<StoredGst>>() - pointer) + (size_of::<Option<TallyRef>>() - pointer);
    let lists = 3 * (size_of::<Vec<u8>>() - pointer);
    let texts = 4 * (size_of::<Option<String>>() - size_of::<Option<Box<str>>>());
    let narration = size_of::<String>() - size_of::<Box<str>>();
    let extra = size_of::<BTreeMap<String, String>>() - pointer;
    let bound = VOUCHER_AT_2338059A - boxed - lists - texts - narration - extra;
    assert!(
        size_of::<Voucher>() <= bound,
        "a voucher takes {} bytes in line; at most {bound} expected",
        size_of::<Voucher>()
    );
}
