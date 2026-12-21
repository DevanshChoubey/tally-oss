//! Round s110: what a voucher holds here that no export carries, when an export overwrites it.
//!
//! Provenance: `derived`. The export form ([`ledgerly_tally_bridge::file_export`]) has no field for
//! an input credit mark, a bill's due date, a cost centre or a working, so an overwrite that has
//! none says nothing about them. A working states tax on an amount: once the amount is another,
//! it is wrong. The purchase is fictional: Rs 100 bought from a supplier, marked as blocked for
//! input credit, on a bill due 1 July 2026.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CostCategoryId, CostCentreId, LedgerId, Paise, SignedAmount, TallyRef, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BillAllocation, BillRefKind, CostAllocation, LedgerLine, LineRare, Masters, RareFields,
    Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_tally_bridge::file_import::keep_what_the_file_lacks;
use time::macros::date;

const GOODS: LedgerId = LedgerId(1);
const SUPPLIER: LedgerId = LedgerId(2);
const WORKING: &str = "tds.working";

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    }
}

/// The purchase of `rupees` as an export has it.
fn exported(rupees: i64) -> Voucher {
    let amount = Paise::new(rupees * 100);
    let mut supplier = line(SUPPLIER, SignedAmount::cr(amount));
    supplier.bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: "B-7".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(amount),
    }]
    .into();
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(1),
        number: Some("7".into()),
        date: date!(2026 - 06 - 01),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: Some(SUPPLIER),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "".into(),
        ledger_lines: vec![line(GOODS, SignedAmount::dr(amount)), supplier].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: Some(Box::new(TallyRef {
            guid: "g-7".to_owned(),
            alter_id: Some(3),
        })),
        rare: RareFields::EMPTY.into(),
    }
}

/// The same purchase of Rs 100 in the books, with what was entered here.
fn in_the_books() -> Voucher {
    let mut v = exported(100);
    v.ledger_lines[0].rare.ineligible_itc = Some(true);
    v.ledger_lines[1].bills[0].due_date = Some(date!(2026 - 07 - 01));
    v.rare.supply_date = Some(date!(2026 - 05 - 30));
    v
}

// derived: nothing is changed by the same export, so the voucher after it is the one before it.
#[test]
fn the_same_export_again_leaves_the_voucher_as_it_is() {
    let mut before = in_the_books();
    before
        .rare
        .extra
        .insert(WORKING.to_owned(), "{}".to_owned());
    let mut after = exported(100);
    let notes = keep_what_the_file_lacks(&Masters::default(), &before, &mut after);
    assert_eq!(notes, Ok(Vec::new()));
    assert_eq!(after, before);
}

// derived: at Rs 120 the goods and the supplier are still the only lines of their ledgers, so the
// credit stays blocked and the bill stays due on 1 July.
#[test]
fn a_changed_amount_keeps_the_credit_mark_and_the_due_date() {
    let mut after = exported(120);
    let notes = keep_what_the_file_lacks(&Masters::default(), &in_the_books(), &mut after);
    assert_eq!(notes, Ok(Vec::new()));
    let mut expected = in_the_books();
    for (kept, new) in expected
        .ledger_lines
        .iter_mut()
        .zip(&exported(120).ledger_lines)
    {
        kept.amount = new.amount;
    }
    expected.ledger_lines[1].bills[0].amount = SignedAmount::cr(Paise::new(12_000));
    assert_eq!(after, expected);
}

// derived: the export has no line for the goods ledger any more, so the mark has no line to be on.
#[test]
fn a_credit_mark_with_no_line_left_is_named() {
    let mut after = exported(100);
    after.ledger_lines[0].ledger = LedgerId(9);
    let notes = keep_what_the_file_lacks(&Masters::default(), &in_the_books(), &mut after).unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("input credit mark"), "{notes:?}");
}

// derived: a working of the tax on Rs 100 is not one of the tax on Rs 120.
#[test]
fn a_working_refuses_an_overwrite_that_changes_its_amounts() {
    let mut before = in_the_books();
    before
        .rare
        .extra
        .insert(WORKING.to_owned(), "{}".to_owned());
    let refused = keep_what_the_file_lacks(&Masters::default(), &before, &mut exported(120));
    assert!(refused.unwrap_err().contains(WORKING));
}

// derived: the company's own export leaves cost centres out, so its file does not take them away;
// another program's file says all it has, and a line with none there has none.
#[test]
fn only_a_voucher_entered_here_keeps_cost_centres_the_file_lacks() {
    let cost = CostAllocation {
        category: CostCategoryId(1),
        centre: CostCentreId(1),
        amount: Paise::new(10_000),
    };
    for own in [true, false] {
        let mut before = in_the_books();
        before.ledger_lines[0].cost = vec![cost].into();
        if own {
            before.tally = None;
        }
        let mut after = exported(100);
        let notes = keep_what_the_file_lacks(&Masters::default(), &before, &mut after);
        assert_eq!(notes, Ok(Vec::new()));
        assert_eq!(!after.ledger_lines[0].cost.is_empty(), own);
    }
}

// derived: a cancelled voucher has no amounts. Its number, dates and working stay with it, as when
// it is cancelled here, and nothing is refused: there is no amount for the working to be wrong on.
#[test]
fn a_cancelled_voucher_loses_its_amounts_and_keeps_its_working() {
    let mut before = in_the_books();
    before
        .rare
        .extra
        .insert(WORKING.to_owned(), "{}".to_owned());
    let mut after = exported(100);
    after.status = VoucherStatus::Cancelled;
    let notes = keep_what_the_file_lacks(&Masters::default(), &before, &mut after);
    assert_eq!(notes, Ok(Vec::new()));
    let mut expected = before;
    expected.status = VoucherStatus::Cancelled;
    expected.ledger_lines = Vec::new().into();
    assert_eq!(after, expected);
}
