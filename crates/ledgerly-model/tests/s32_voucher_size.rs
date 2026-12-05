//! Round s32: the memory a voucher takes in the books (spec section 8, memory < 500 MB at
//! 1,000,000 vouchers). Most vouchers carry no GST record, no identity from the other program and
//! no bank details on a line; those parts are held behind a pointer, so a voucher without them pays
//! one pointer each, not their whole size.
//!
//! provenance: derived. At 2338059a a `Voucher` took 392 bytes in line (measured with
//! `size_of` in the `company_file` bench, 2026-12-06) and held `Option<StoredGst>` and
//! `Option<TallyRef>` in line; a `LedgerLine` held `Option<BankAllocation>` in line. Held behind a
//! pointer, each of those costs `size_of::<usize>()` instead, so the bounds below are the old size
//! less the difference, worked out from the types, not from the new layout.

use std::mem::size_of;

use ledgerly_core::{LedgerId, SignedAmount, TallyRef};
use ledgerly_model::{
    BankAllocation, BillAllocation, CostAllocation, LedgerLine, StoredGst, Voucher,
};

/// The size of a `Voucher` at 2338059a, measured (see the module note).
const VOUCHER_AT_2338059A: usize = 392;

#[test]
fn a_voucher_without_gst_or_an_imported_identity_pays_one_pointer_for_each() {
    let pointer = size_of::<usize>();
    let saved =
        (size_of::<Option<StoredGst>>() - pointer) + (size_of::<Option<TallyRef>>() - pointer);
    assert!(
        size_of::<Voucher>() <= VOUCHER_AT_2338059A - saved,
        "a voucher takes {} bytes in line; at most {} expected",
        size_of::<Voucher>(),
        VOUCHER_AT_2338059A - saved
    );
}

#[test]
fn a_line_without_bank_details_pays_one_pointer_for_them() {
    // The line's own parts: ledger, amount, the two lists and the input-credit choice, with the
    // bank details as one pointer. Alignment may round the sum up to the next 8 bytes.
    let parts = size_of::<LedgerId>()
        + size_of::<SignedAmount>()
        + size_of::<Vec<BillAllocation>>()
        + size_of::<Vec<CostAllocation>>()
        + size_of::<usize>()
        + size_of::<Option<bool>>();
    let bound = parts.next_multiple_of(8);
    assert!(
        size_of::<LedgerLine>() <= bound,
        "a ledger line takes {} bytes; at most {bound} expected (bank details are {} bytes)",
        size_of::<LedgerLine>(),
        size_of::<Option<BankAllocation>>()
    );
}
