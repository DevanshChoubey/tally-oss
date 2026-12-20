//! Round s79: `posted_tax_difference` compares the tax a voucher posts to GST tax ledgers with the
//! engine's totals.
//!
//! Every expected value is `derived` in the test from the rule in `ledgerly_gst::posted_tax`: a
//! sales invoice or debit note posts tax on the credit side and a purchase or credit note on the
//! debit side; a head's posted tax is what is on that side less what is on the other; the
//! comparison is exact, in the order CGST, SGST, UTGST, IGST, cess.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, DrCr, LedgerId, Paise, Rate, SignedAmount, TallyRef, VoucherId};
use ledgerly_gst::compute::{GstBreakup, RoundingPolicy, TaxHeads, TaxTotals};
use ledgerly_gst::posted_tax::{TaxDifference, posted_tax_difference};
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    BaseVoucherKind, Ledger, LedgerLine, Masters, TaxDetails, TaxLedgerKind, Voucher, VoucherMode,
    VoucherStatus,
};
use time::macros::date;

const PARTY: LedgerId = LedgerId(1);
const SALES: LedgerId = LedgerId(2);
const OUT_CGST: LedgerId = LedgerId(3);
const OUT_SGST: LedgerId = LedgerId(4);

fn ledger(id: LedgerId, name: &str, kind: Option<TaxLedgerKind>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: None,
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: kind.map(|kind| TaxDetails {
            kind,
            rate_percent: Some(Rate(Decimal::from(9))),
        }),
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    for t in default_voucher_types() {
        m.voucher_types.insert(t.id, t);
    }
    for l in [
        ledger(PARTY, "Buyer", None),
        ledger(SALES, "Sales", None),
        ledger(OUT_CGST, "Output CGST", Some(TaxLedgerKind::Cgst)),
        ledger(OUT_SGST, "Output SGST", Some(TaxLedgerKind::Sgst)),
    ] {
        m.ledgers.insert(l.id, l);
    }
    m
}

fn line(ledger: LedgerId, side: DrCr, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount {
            amount: Paise::new(paise),
            side,
        },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn voucher(base: BaseVoucherKind, mode: VoucherMode, lines: Vec<LedgerLine>) -> Voucher {
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    Voucher {
        id: VoucherId(1),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode,
        party: Some(PARTY),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// A breakup whose totals are CGST and SGST of Rs 900.00 each (taxable Rs 10,000.00 at 9 + 9).
fn breakup() -> GstBreakup {
    GstBreakup {
        pack_version: "test".to_owned(),
        heads: TaxHeads::CgstSgst,
        lines: Vec::new(),
        taxable_total: Paise::new(1_000_000),
        totals: TaxTotals {
            cgst: Paise::new(90_000),
            sgst: Paise::new(90_000),
            utgst: Paise::ZERO,
            igst: Paise::ZERO,
            cess: Paise::ZERO,
        },
        total_before_round_off: Paise::new(1_180_000),
        round_off: Paise::ZERO,
        policy: RoundingPolicy::HeadTotalsToPaiseInvoiceToRupee,
    }
}

fn sale(cgst: i64, sgst: i64) -> Voucher {
    voucher(
        BaseVoucherKind::Sales,
        VoucherMode::AccountingInvoice,
        vec![
            line(PARTY, DrCr::Dr, 1_000_000 + cgst + sgst),
            line(SALES, DrCr::Cr, 1_000_000),
            line(OUT_CGST, DrCr::Cr, cgst),
            line(OUT_SGST, DrCr::Cr, sgst),
        ],
    )
}

#[test]
fn tax_that_agrees_has_no_difference() {
    // derived: CGST 90,000 and SGST 90,000 paise on the credit side of a sale are the totals.
    let d = posted_tax_difference(&sale(90_000, 90_000), &masters(), &breakup()).unwrap();
    assert_eq!(d, None);
}

#[test]
fn one_paisa_off_names_the_head_and_both_amounts() {
    // derived: CGST posted 90,001 against computed 90,000 is the first head that differs.
    let d = posted_tax_difference(&sale(90_001, 90_000), &masters(), &breakup()).unwrap();
    assert_eq!(
        d,
        Some(TaxDifference {
            head: "CGST",
            posted: Paise::new(90_001),
            computed: Paise::new(90_000),
        })
    );
    assert_eq!(
        d.unwrap().describe(),
        "the voucher posts CGST of 90001 paise but the masters give 90000 paise"
    );
    // derived: CGST agrees, so SGST 89,999 against 90,000 is the one named.
    let d = posted_tax_difference(&sale(90_000, 89_999), &masters(), &breakup()).unwrap();
    assert_eq!(d.map(|d| d.head), Some("SGST"));
}

#[test]
fn tax_on_the_other_side_is_subtracted() {
    // derived: a sale's CGST is posted on the credit side; 90,000 credit less 100 debit is 89,900.
    let mut v = sale(90_000, 90_000);
    let mut lines = v.ledger_lines.to_vec();
    lines.push(line(OUT_CGST, DrCr::Dr, 100));
    v.ledger_lines = lines.into();
    let d = posted_tax_difference(&v, &masters(), &breakup()).unwrap();
    assert_eq!(
        d.map(|d| (d.head, d.posted)),
        Some(("CGST", Paise::new(89_900)))
    );
}

#[test]
fn a_credit_note_posts_tax_on_the_debit_side() {
    // derived: a credit note debits tax, so Dr 90,000 on each head agrees with the totals.
    let v = voucher(
        BaseVoucherKind::CreditNote,
        VoucherMode::AccountingInvoice,
        vec![
            line(PARTY, DrCr::Cr, 1_180_000),
            line(SALES, DrCr::Dr, 1_000_000),
            line(OUT_CGST, DrCr::Dr, 90_000),
            line(OUT_SGST, DrCr::Dr, 90_000),
        ],
    );
    assert_eq!(
        posted_tax_difference(&v, &masters(), &breakup()).unwrap(),
        None
    );
}

#[test]
fn what_is_not_compared_has_no_difference() {
    // derived: an as-voucher voucher, a voucher with no GST tax line and a type that is not taxed
    // (a journal) are not compared, whatever the totals say.
    let m = masters();
    let mut as_voucher = sale(1, 1);
    as_voucher.mode = VoucherMode::AsVoucher;
    assert_eq!(
        posted_tax_difference(&as_voucher, &m, &breakup()).unwrap(),
        None
    );
    let no_tax = voucher(
        BaseVoucherKind::Sales,
        VoucherMode::AccountingInvoice,
        vec![
            line(PARTY, DrCr::Dr, 1_000_000),
            line(SALES, DrCr::Cr, 1_000_000),
        ],
    );
    assert_eq!(
        posted_tax_difference(&no_tax, &m, &breakup()).unwrap(),
        None
    );
    let mut journal = sale(1, 1);
    journal.type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    assert_eq!(
        posted_tax_difference(&journal, &m, &breakup()).unwrap(),
        None
    );
}

#[test]
fn an_imported_sale_with_no_tax_line_differs_by_the_whole_tax() {
    // derived: the voucher holds the other program's reference and posts nothing to a GST tax
    // ledger, so its CGST is 0 against the computed 90,000; entered here it is not compared.
    let mut v = voucher(
        BaseVoucherKind::Sales,
        VoucherMode::AccountingInvoice,
        vec![
            line(PARTY, DrCr::Dr, 1_000_000),
            line(SALES, DrCr::Cr, 1_000_000),
        ],
    );
    v.tally = Some(Box::new(TallyRef {
        guid: "v-1".to_owned(),
        alter_id: None,
    }));
    assert_eq!(
        posted_tax_difference(&v, &masters(), &breakup()).unwrap(),
        Some(TaxDifference {
            head: "CGST",
            posted: Paise::ZERO,
            computed: Paise::new(90_000),
        })
    );
    let mut untaxed = breakup();
    untaxed.totals.cgst = Paise::ZERO;
    untaxed.totals.sgst = Paise::ZERO;
    assert_eq!(
        posted_tax_difference(&v, &masters(), &untaxed).unwrap(),
        None
    );
}
