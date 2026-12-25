//! Round s111: what the returns say of a credit note without GST, and of a month whose credit
//! notes take the taxable turnover below nil in the Rule 42 working.
//!
//! Provenance: `derived`, by hand, beside each case.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, GstFiling};
use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, Period, SignedAmount, StockItemId, VoucherId};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_model::{
    BaseVoucherKind, LedgerLine, ReservedGroup, StockItem, Taxability, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, KA_BUYER, SALES, company_file, gstin_of, invoice, items, note_of, ok, plain,
    save_note, widget,
};
use time::macros::date;

const DISCOUNT: LedgerId = LedgerId(40);
const GRAIN: StockItemId = StockItemId(2);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn line(ledger: LedgerId, side: DrCr, paise: i64) -> LedgerLine {
    let amount = Paise::new(paise);
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: match side {
            DrCr::Dr => SignedAmount::dr(amount),
            DrCr::Cr => SignedAmount::cr(amount),
        },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// A sale of 10,000.00 of Widgets within Karnataka: CGST and SGST 900.00 each.
fn sold(api: &mut Api) {
    let sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 1_000_000);
    let _ = save_note(api, "INV/1", sale);
}

#[test]
fn a_credit_note_without_gst_is_told_what_a_commercial_note_is_entered_as() {
    // derived: CBIC Circular 92/11/2019-GST para 2(D)(iii) and (v)
    // (https://cbic-gst.gov.in/pdf/circular-cgst-92.pdf, read 2026-12-25): a "financial / commercial
    // credit note" is "a commercial transaction between the two contracting parties" and the
    // discount stays in the value of supply. So the advice cannot be only to add the tax.
    let (_dir, mut api) = company_file();
    sold(&mut api);
    let mut v = Voucher {
        inventory_lines: items(1, 100_000, SALES).into(),
        ..invoice(
            BaseVoucherKind::CreditNote,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            vec![
                line(KA_BUYER, DrCr::Cr, 100_000),
                line(SALES, DrCr::Dr, 100_000),
            ],
        )
    };
    v.id = VoucherId(2);
    v.number = Some("CN/1".to_owned().into());
    ok(api.execute(Command::PostVoucher(v)));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let held = ret
        .buckets
        .iter()
        .find(|b| b.voucher == VoucherId(2))
        .unwrap();
    assert_eq!(held.bucket, Bucket::Mismatch, "{held:?}");
    let why = held.reason.as_deref().unwrap_or_default();
    // 1,000.00 at 9 per cent each.
    assert!(
        why.contains("CGST of Rs 90.00 and SGST of Rs 90.00"),
        "{why}"
    );
    assert!(why.contains("commercial credit note"), "{why}");
    assert!(why.contains("journal"), "{why}");
}

#[test]
fn a_commercial_credit_note_entered_as_a_journal_changes_no_return() {
    // derived: the circular above; the way out the message names. 1,000.00 of discount debited and
    // the buyer credited, with no tax line, on a sale of 10,000.00: both returns are complete and
    // still hold 10,000.00 with 900.00 and 900.00.
    let (_dir, mut api) = company_file();
    sold(&mut api);
    let discount = plain(
        DISCOUNT,
        "Discount Allowed",
        ReservedGroup::IndirectExpenses,
    );
    ok(api.execute(Command::CreateLedger(discount)));
    let mut v = invoice(
        BaseVoucherKind::Journal,
        VoucherMode::AsVoucher,
        KA_BUYER,
        None,
        vec![
            line(DISCOUNT, DrCr::Dr, 100_000),
            line(KA_BUYER, DrCr::Cr, 100_000),
        ],
    );
    v.id = VoucherId(2);
    v.party = None;
    ok(api.execute(Command::PostVoucher(v)));
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(ret.is_complete(), "{:?}", ret.buckets);
    assert_eq!(ret.gstr1.b2b.len(), 1);
    assert_eq!(ret.gstr1.cdnr.len(), 0);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_taxable_value, Paise::new(1_000_000));
    assert_eq!(w.outward_tax.central, Paise::new(90_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(90_000));
}

#[test]
fn rule_42_is_refused_by_name_when_notes_take_taxable_turnover_below_nil() {
    // derived: Rule 42(1)(i): D1 = (E / F) x C2, E exempt turnover and F total turnover. October has
    // a note of 1,000.00 on a taxable sale of September and an exempt sale of 8,000.00: E is
    // 8,000.00 and F is 8,000.00 - 1,000.00 = 7,000.00, a share above the whole. The rule gives no
    // figure for it, so the working says so; it is no fault of the program or the data.
    let (_dir, mut api) = company_file();
    ok(api.set_gst_filing(GstFiling::Monthly));
    let mut grain: StockItem = widget();
    grain.id = GRAIN;
    "Grain".clone_into(&mut grain.name);
    for h in &mut grain.gst_history {
        h.taxability = Taxability::Exempt;
        h.rate_percent = None;
    }
    ok(api.execute(Command::CreateStockItem(grain)));
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 1_000_000);
    sale.date = date!(2026 - 09 - 10);
    let _ = save_note(&mut api, "INV/1", sale);
    let mut note = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000);
    note.id = VoucherId(2);
    note.reference = Some("INV/1".to_owned().into());
    note.reference_date = Some(date!(2026 - 09 - 10));
    let _ = save_note(&mut api, "CN/1", note);
    let mut exempt = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 1, 800_000);
    exempt.id = VoucherId(3);
    let mut lines = exempt.inventory_lines.to_vec();
    for l in &mut lines {
        l.item = GRAIN;
    }
    exempt.inventory_lines = lines.into();
    let _ = save_note(&mut api, "INV/2", exempt);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_taxable_value, Paise::new(-100_000));
    assert_eq!(w.outward_nil_exempt_value, Paise::new(800_000));
    match api.rule42_month(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.what.contains("Rule 42"), "{u:?}");
            assert!(u.reason.contains("credit notes"), "{u:?}");
            assert!(u.reason.contains("E is not a part of F"), "{u:?}");
        }
        Outcome::Value(m) => panic!("a share above the whole: {m:?}"),
    }
}
