//! Round s65: a voucher's rarely used fields (series, supply and payment dates, unknown imported
//! fields, price level, additional costs and foreign currency amounts) are held together behind
//! one pointer, null while all are empty, so every voucher in the books is that much smaller
//! (spec section 8, memory < 500 MB at 1,000,000 vouchers). The stored form is unchanged
//! (`ledgerly-store/tests/s65_voucher_rare_stored_form.rs`). Its accounting lines are then held
//! as a boxed slice (two words) instead of a `Vec` (three), stored as a list as before. A ledger
//! line's bank details and input-credit choice are held together behind one pointer, so the
//! one-byte choice no longer pads the line by a word
//! (`ledgerly-store/tests/s65_line_rare_stored_form.rs`).
//!
//! provenance: derived. Round s64's bound (`s64_voucher_size.rs`, itself derived from the size
//! measured at 2338059a) less the room the seven fields took in line, plus the one pointer, worked
//! out from the types, not from the new layout.

use std::collections::BTreeMap;
use std::mem::size_of;

use ledgerly_core::{Date, LedgerId, SignedAmount, TallyRef};
use ledgerly_model::{ExtraFields, LedgerLine, StoredGst, ThinVec, Voucher};

/// The size of a `Voucher` at 2338059a, measured (see `s32_voucher_size.rs`).
const VOUCHER_AT_2338059A: usize = 392;

/// Round s64's bound, as `s64_voucher_size.rs` works it out.
fn s64_bound() -> usize {
    let pointer = size_of::<usize>();
    let boxed =
        (size_of::<Option<StoredGst>>() - pointer) + (size_of::<Option<TallyRef>>() - pointer);
    let lists = 3 * (size_of::<Vec<u8>>() - pointer);
    let texts = 4 * (size_of::<Option<String>>() - size_of::<Option<Box<str>>>());
    let narration = size_of::<String>() - size_of::<Box<str>>();
    let extra = size_of::<BTreeMap<String, String>>() - pointer;
    VOUCHER_AT_2338059A - boxed - lists - texts - narration - extra
}

#[test]
fn a_voucher_holds_its_rarely_used_fields_behind_one_pointer() {
    let in_line = 2 * size_of::<Option<Box<str>>>()
        + 2 * size_of::<Option<Date>>()
        + size_of::<ExtraFields>()
        + 2 * size_of::<ThinVec<u8>>();
    let bound = s64_bound() - in_line + size_of::<usize>();
    assert!(
        size_of::<Voucher>() <= bound,
        "a voucher takes {} bytes in line; at most {bound} expected",
        size_of::<Voucher>()
    );
}

#[test]
fn a_voucher_holds_its_accounting_lines_in_two_words() {
    let in_line = 2 * size_of::<Option<Box<str>>>()
        + 2 * size_of::<Option<Date>>()
        + size_of::<ExtraFields>()
        + 2 * size_of::<ThinVec<u8>>();
    let lines = size_of::<Vec<u8>>() - size_of::<Box<[u8]>>();
    let bound = s64_bound() - in_line + size_of::<usize>() - lines;
    assert!(
        size_of::<Voucher>() <= bound,
        "a voucher takes {} bytes in line; at most {bound} expected",
        size_of::<Voucher>()
    );
}

#[test]
fn a_line_holds_its_bank_details_and_input_credit_choice_behind_one_pointer() {
    // provenance: derived from the types: ledger, amount, the two lists as one pointer each
    // (`s32_voucher_size.rs`), and one pointer for the bank details and the choice together,
    // with no byte left over to round up.
    let bound = size_of::<LedgerId>() + size_of::<SignedAmount>() + 3 * size_of::<usize>();
    assert!(
        size_of::<LedgerLine>() <= bound,
        "a ledger line takes {} bytes; at most {bound} expected",
        size_of::<LedgerLine>()
    );
}
