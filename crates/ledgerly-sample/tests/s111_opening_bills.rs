//! Round s111: the sample's four bills still open on 1 November are tax invoices that state their
//! tax, so no return of their months finds a sale posted with none.
//!
//! Provenance: derived. The bill totals are the mock's (design/mock-v2/index.html, `OPEN_BILLS`).
//! The Sales ledger is at 18%, so the value is the total / 1.18 to the paisa, and the tax is 18%
//! of it to the paisa per head, CGST and SGST for a buyer in Maharashtra (the company's State) and
//! IGST for any other (IGST Act s.7(1), s.8(1)). Worked by hand:
//!
//! * SI/0350 88,420.00 / 1.18 = 74,932.203: 74,932.20; 9% = 6,743.898: 6,743.90, twice.
//! * SI/0372 1,20,000.00 / 1.18 = 1,01,694.915: 1,01,694.92; 9% = 9,152.543: 9,152.54, twice.
//! * SI/0381 96,250.00 / 1.18 = 81,567.797: 81,567.80; 18% = 14,682.204: 14,682.20.
//! * SI/0390 1,47,384.50 / 1.18 = 1,24,902.119: 1,24,902.12; 18% = 22,482.382: 22,482.38.
//!
//! Each value and its tax add up to the total again. CGST Rules, rule 46(l) and (m), has the
//! invoice state the rate and the amount of the tax (the sources are in
//! `ledgerly_gst::untaxed_supply`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests stop on any failure"
)]

use ledgerly_core::{Clock, Outcome, Paise, Period};
use ledgerly_model::TaxLedgerKind;
use time::OffsetDateTime;
use time::macros::date;

/// Number, total, value, CGST (and as much SGST) and IGST, in paise.
const BILLS: [(&str, i64, i64, i64, i64); 4] = [
    ("SI/0350", 8_842_000, 7_493_220, 674_390, 0),
    ("SI/0372", 12_000_000, 10_169_492, 915_254, 0),
    ("SI/0381", 9_625_000, 8_156_780, 0, 1_468_220),
    ("SI/0390", 14_738_450, 12_490_212, 0, 2_248_238),
];

#[test]
fn the_open_sales_bills_state_the_tax_the_engine_works_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    for (number, total, value, half, igst) in BILLS {
        let v = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some(number))
            .unwrap();
        assert_eq!(value + 2 * half + igst, total, "{number}: the hand working");
        let on = |kind: TaxLedgerKind| -> i64 {
            let lines = v.ledger_lines.iter().filter(|l| {
                let tax = books.masters.ledgers[&l.ledger].tax;
                tax.is_some_and(|t| t.kind == kind)
            });
            lines.map(|l| l.amount.amount.get()).sum()
        };
        let posted = [
            on(TaxLedgerKind::Cgst),
            on(TaxLedgerKind::Sgst),
            on(TaxLedgerKind::Igst),
        ];
        assert_eq!(posted, [half, half, igst], "{number}: the lines posted");
        let party = v.ledger_lines.iter().find(|l| Some(l.ledger) == v.party);
        let party = party.unwrap();
        assert_eq!(party.amount.amount, Paise::new(total), "{number}");
        assert_eq!(party.bills[0].name, number);

        let Outcome::Value(tax) = api.voucher_gst(v).unwrap() else {
            panic!("{number}: no tax worked out");
        };
        let due = [tax.totals.cgst, tax.totals.sgst, tax.totals.igst].map(Paise::get);
        assert_eq!(due, posted, "{number}: the engine's tax");
    }
}

#[test]
fn the_returns_of_august_to_october_find_no_sale_without_its_tax() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let gstin = books.company.registrations[0].gstin.clone();
    for (from, to) in [
        (date!(2026 - 08 - 01), date!(2026 - 08 - 31)),
        (date!(2026 - 09 - 01), date!(2026 - 09 - 30)),
        (date!(2026 - 10 - 01), date!(2026 - 10 - 31)),
    ] {
        let period = Period::new(from, to).unwrap();
        let ret = api.gstr1(&gstin, period).unwrap().value().unwrap();
        // Table 12 still asks for the HSN of the Sales ledger, which the mock does not give; the tax
        // is no longer among the reasons.
        for held in ret.buckets.iter().filter_map(|b| b.reason.as_deref()) {
            assert!(!held.contains("posts no GST"), "{from}: {held}");
        }
        if let Outcome::Unsupported(u) = api.gstr3b(&gstin, period).unwrap() {
            for (number, ..) in BILLS {
                assert!(!u.reason.contains(number), "{from}: {u:?}");
            }
        }
    }
    // August holds nothing but SI/0350: its tax is the return's.
    let august = Period::new(date!(2026 - 08 - 01), date!(2026 - 08 - 31)).unwrap();
    let Outcome::Value(w) = api.gstr3b(&gstin, august).unwrap() else {
        panic!("GSTR-3B of August is refused");
    };
    assert_eq!(w.outward_taxable_value.get(), 7_493_220);
    assert_eq!(w.outward_tax.central.get(), 674_390);
    assert_eq!(w.outward_tax.state_ut.get(), 674_390);
    assert_eq!(w.outward_tax.integrated.get(), 0);
}
