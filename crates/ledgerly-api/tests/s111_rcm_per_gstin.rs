//! Round s111: reverse charge and input credit journals of a company with two GSTINs.
//!
//! Provenance: `derived`, by hand. CGST Act s.25(4): each registration is a distinct person
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25), so the tax a
//! purchase owes under reverse charge, its journal, payment and documents are those of the GSTIN
//! recorded on it. Tax: GTA freight, SAC 996791 at 5 per cent (13/2017-CT(R) sl.1, as in
//! `s76_rcm_journal.rs`), from a Karnataka transporter. Karnataka: 10,000.00 supplied in Karnataka,
//! CGST and SGST 2.5% = 250.00 each. Maharashtra: 12,000.00 supplied in Maharashtra, inter-State
//! (IGST Act s.7), IGST 5% = 600.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s71_fixture;

use ledgerly_api::{
    AdjustmentKind, AdjustmentReason, Api, Command, Gstr3bTaxAmounts, HeadLedgers,
    ItcAdjustmentDraft, RcmDocKind,
};
use ledgerly_core::{Date, DrCr, Gstin, LedgerId, Month, Paise, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Ledger, ReservedGroup, TaxDetails, TaxLedgerKind, Voucher,
    VoucherMode, VoucherStatus,
};
use s71_fixture::*;
use time::macros::date;

const CGST: LedgerId = LedgerId(60);
const SGST: LedgerId = LedgerId(61);
const IGST: LedgerId = LedgerId(62);
const MONTH: (i32, Month) = (2026, Month::October);
const PAID_ON: Date = date!(2026 - 11 - 15);

fn ka() -> Gstin {
    gstin_of(COMPANY)
}

fn mh() -> Gstin {
    gstin_of("27ABCDE1234F1Z")
}

/// A reverse-charge purchase of `paise` from the transporter, received by `own` in `place`.
fn buy(api: &mut Api, id: u64, own: Gstin, place: u8, paise: i64) -> VoucherId {
    let mut v = Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Purchase),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: RECEIPT,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(TRANSPORTER),
        place_of_supply: Some(state(place)),
        reverse_charge: true,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(GTA, DrCr::Dr, paise)].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    v.rare.supply_date = Some(RECEIPT);
    v.rare.gst_registration = Some(own);
    let gst = ok(api.invoice_gst(&v));
    let mut lines = gst.ledger_lines;
    let name = format!("INV-{id}");
    lines[0].bills = vec![bill(BillRefKind::New, &name, DrCr::Cr, paise)].into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(gst.stored));
    let _ = ok(api.execute(Command::PostVoucher(v)));
    VoucherId(id)
}

/// The company with Maharashtra added and one purchase of each GSTIN: 1 Karnataka, 2 Maharashtra.
fn two() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = books();
    for (id, name, kind) in [
        (CGST, "CGST", TaxLedgerKind::Cgst),
        (SGST, "SGST", TaxLedgerKind::Sgst),
        (IGST, "IGST", TaxLedgerKind::Igst),
    ] {
        let ledger = Ledger {
            tax: Some(TaxDetails {
                kind,
                rate_percent: None,
            }),
            ..plain(id, name, ReservedGroup::DutiesAndTaxes)
        };
        let _ = ok(api.execute(Command::CreateLedger(ledger)));
    }
    ok(api.add_gst_registration(&mh(), date!(2026 - 04 - 01), false));
    let _ = buy(&mut api, 1, ka(), 29, 1_000_000);
    let _ = buy(&mut api, 2, mh(), 27, 1_200_000);
    (dir, api)
}

fn heads(integrated: i64, central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(integrated),
        central: Paise::new(central),
        state_ut: Paise::new(state_ut),
        cess: Paise::ZERO,
    }
}

fn sides(v: &Voucher) -> Vec<(LedgerId, DrCr, i64)> {
    v.ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount.get()))
        .collect()
}

#[test]
fn each_gstin_raises_and_pays_its_own_reverse_charge_tax() {
    let (_dir, mut api) = two();
    let (year, month) = MONTH;
    let of_ka = ok(api.rcm_journal(&ka(), year, month));
    assert_eq!(of_ka.liability, heads(0, 25_000, 25_000));
    let draft = of_ka.draft.unwrap();
    assert_eq!(draft.rare.gst_registration, Some(ka()));
    let _ = ok(api.execute(Command::PostVoucher(draft)));

    // Karnataka's journal raises nothing for Maharashtra.
    let of_mh = ok(api.rcm_journal(&mh(), year, month));
    assert_eq!(of_mh.liability, heads(60_000, 0, 0));
    assert_eq!(of_mh.raised, Gstr3bTaxAmounts::default());
    let draft = of_mh.draft.unwrap();
    assert_eq!(draft.rare.gst_registration, Some(mh()));
    assert_eq!(
        sides(&draft),
        vec![(IGST, DrCr::Dr, 60_000), (IGST, DrCr::Cr, 60_000)]
    );
    let _ = ok(api.execute(Command::PostVoucher(draft)));

    let none = HeadLedgers::default();
    let pay = ok(api.rcm_payment_draft_of(Some(&ka()), MONTH, BANK, PAID_ON, &none)).unwrap();
    assert_eq!(pay.rare.gst_registration, Some(ka()));
    assert_eq!(
        sides(&pay),
        vec![
            (CGST, DrCr::Dr, 25_000),
            (SGST, DrCr::Dr, 25_000),
            (BANK, DrCr::Cr, 50_000),
        ]
    );
    let _ = ok(api.execute(Command::PostVoucher(pay)));
    let of_ka = ok(api.rcm_position_of(Some(&ka()), year, month));
    assert_eq!(of_ka.paid, heads(0, 25_000, 25_000));
    assert_eq!(of_ka.due, Gstr3bTaxAmounts::default());
    // Karnataka's payment pays nothing of Maharashtra's.
    let of_mh = ok(api.rcm_position_of(Some(&mh()), year, month));
    assert_eq!(of_mh.paid, Gstr3bTaxAmounts::default());
    assert_eq!(of_mh.due, heads(60_000, 0, 0));
}

#[test]
fn a_payment_that_names_no_gstin_is_not_drafted_for_two() {
    let (_dir, api) = two();
    let (year, month) = MONTH;
    let reason = refusal(api.rcm_position(year, month));
    assert!(reason.contains("choose the GSTIN"), "{reason}");
    let reason = refusal(api.rcm_payment_draft(year, month, BANK, PAID_ON));
    assert!(reason.contains("choose the GSTIN"), "{reason}");
}

// Rule 46(b): the number is unique for a financial year of one registered person, so each GSTIN has
// a document RC/1. Rule 46(d): the recipient's address and GSTIN.
#[test]
fn each_gstin_issues_its_own_self_invoices_from_its_own_address() {
    let (_dir, mut api) = two();
    let on = date!(2026 - 10 - 20);
    let shown = text(&ok(api.issue_rcm_self_invoice(
        VoucherId(1),
        "RC/1",
        on,
        RECEIPT,
        &setup(),
    )));
    assert!(shown.contains(ka().as_str()), "{shown}");
    let reason = refusal(api.issue_rcm_self_invoice(VoucherId(2), "RC/1", on, RECEIPT, &setup()));
    assert!(
        reason.contains("the address of 27ABCDE1234F1Z0"),
        "{reason}"
    );

    let mumbai = ledgerly_model::Address {
        lines: vec!["9 Dock Road".to_owned(), "Mumbai".to_owned()],
        pincode: Some("400001".to_owned()),
        ..ledgerly_model::Address::default()
    };
    ok(api.set_registration_address(&mh(), &mumbai));
    let shown = text(&ok(api.issue_rcm_self_invoice(
        VoucherId(2),
        "RC/1",
        on,
        RECEIPT,
        &setup(),
    )));
    for needle in [mh().as_str(), "9 Dock Road", "600.00"] {
        assert!(shown.contains(needle), "missing {needle}: {shown}");
    }
    // The next number follows each GSTIN's own list.
    let third = buy(&mut api, 3, mh(), 27, 1_200_000);
    let status = api.rcm_card_status(third).unwrap().self_invoice;
    assert_eq!(status.next_serial.as_deref(), Some("RC/2"));
    let october = ledgerly_core::Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    for own in [ka(), mh()] {
        let issued = api.rcm_issued_documents(&own, october).unwrap();
        assert_eq!(issued.len(), 1, "{own}");
        assert_eq!(issued[0].number, "RC/1");
    }
    // With two GSTINs in force and no purchase named, no number is offered.
    assert_eq!(
        api.rcm_next_serial(RcmDocKind::SelfInvoice, on).unwrap(),
        None
    );
}

fn journal(kind: AdjustmentKind, on: Date, paise: i64) -> ItcAdjustmentDraft {
    ItcAdjustmentDraft {
        date: on,
        kind,
        reason: AdjustmentReason::SupplierUnpaid,
        amounts: heads(paise, 0, 0),
        other: BANK,
        tax_ledgers: HeadLedgers::default(),
    }
}

// Maharashtra reverses 1,000.00 of IGST credit. That is what it can reclaim, and Karnataka, another
// person, can reclaim none of it.
#[test]
fn credit_reversed_by_one_gstin_is_not_reclaimed_by_the_other() {
    let (_dir, mut api) = two();
    let reversal = journal(AdjustmentKind::Reversal, date!(2026 - 10 - 20), 100_000);
    let reason = refusal(api.itc_adjustment_draft_of(None, &reversal));
    assert!(reason.contains("choose the GSTIN"), "{reason}");
    let draft = ok(api.itc_adjustment_draft_of(Some(&mh()), &reversal));
    assert_eq!(draft.rare.gst_registration, Some(mh()));
    let _ = ok(api.execute(Command::PostVoucher(draft)));

    let on = date!(2026 - 10 - 25);
    let room = |own: &Gstin| ok(api.itc_adjustment_room_of(Some(own), on, None, false));
    assert_eq!(room(&mh()), heads(100_000, 0, 0));
    assert_eq!(room(&ka()), Gstr3bTaxAmounts::default());
    let reclaim = journal(AdjustmentKind::Reclaim, on, 100_000);
    let wrong = ok(api.itc_adjustment_draft_of(Some(&ka()), &reclaim));
    let e = api.execute(Command::PostVoucher(wrong)).unwrap_err();
    assert!(e.to_string().contains("Left to reclaim"), "{e}");
    let right = ok(api.itc_adjustment_draft_of(Some(&mh()), &reclaim));
    let _ = ok(api.execute(Command::PostVoucher(right)));
}
