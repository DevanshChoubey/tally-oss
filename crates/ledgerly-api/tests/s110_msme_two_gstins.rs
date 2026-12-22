//! Round s110: the MSME Year-end Disallowance of a company with two GSTINs. The GST of a bill is
//! left out only when it is input credit, and the credit is that of the voucher's own registration.
//!
//! Provenance: `derived`, by hand beside each case. Income-tax Act, 2025 s.37(2)(g): a sum owed to
//! a micro enterprise and not paid within MSMED Act s.15 is disallowed so far as it was claimed as
//! an expense (sources in `ledgerly_reports::msme::year_end`). CGST Act s.25(4): each registration
//! is a distinct person (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>), so each has
//! a credit of its own. Read 2026-12-21. Tax is 18 per cent.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    AnalysisKind, Api, Cell, ColumnSpec, Command, Detail, Report, ReportFilter, ReportKind,
    ReportParams,
};
use ledgerly_core::{Clock, Gstin, Paise, Period, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, EnterpriseClass, MsmeFact,
    MsmeHistory, ReservedGroup, Scenario, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, PURCHASE, SUPPLIER, SUPPLIER_GSTIN, classify_purchases, company_file, gstin_of,
    invoice, items, ok, party,
};
use time::macros::{date, datetime};

const MAHARASHTRA: &str = "27ABCDE1234F1Z";

/// The shared company, buying from a micro enterprise in Karnataka that gives 30 days.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    classify_purchases(&mut api);
    let mut supplier = party(
        SUPPLIER,
        "Supplier",
        ReservedGroup::SundryCreditors,
        SUPPLIER_GSTIN,
        29,
    );
    supplier.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api.execute(Command::AlterLedger(supplier)));
    let micro = MsmeFact {
        from: date!(2026 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: Some(30),
    };
    ok(api.set_msme_supplier(SUPPLIER, &MsmeHistory::new(vec![micro]).unwrap()));
    (dir, api)
}

/// Posts a purchase of `paise` before tax, received in State `place` under `own`, on a new bill of
/// the same name as its number.
fn buy(api: &mut Api, id: u64, own: Option<Gstin>, place: u8, paise: i64) {
    let mut v = Voucher {
        id: VoucherId(id),
        inventory_lines: items(1, paise, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(place),
            Vec::new(),
        )
    };
    // The supplier's invoice is of the same day, from which the days to pay are counted.
    v.reference_date = Some(v.date);
    v.rare.gst_registration = own;
    let built = ok(api.invoice_gst(&v));
    let mut lines = built.ledger_lines;
    let owed = lines.iter_mut().find(|l| l.ledger == SUPPLIER).unwrap();
    owed.bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: format!("B-{id}"),
        due_date: None,
        credit_days: None,
        amount: owed.amount,
    }]
    .into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(format!("P-{id}").into());
    ok(api.execute(Command::PostVoucher(v)));
}

/// The report of 2026-27, run on 1 June 2027.
fn year_end(api: &mut Api) -> Report {
    api.set_clock(Clock::Fixed(datetime!(2027-06-01 12:00 UTC)));
    let year = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    ok(api.report(&ReportParams {
        kind: ReportKind::Analysis(AnalysisKind::MsmeYearEnd),
        period: year,
        as_of: year.to(),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }))
}

fn disallowed(report: &Report, bill: &str) -> Cell {
    let row = report.rows.iter().find(|r| r.label == bill).unwrap();
    row.cells.last().unwrap().clone()
}

fn money(paise: i64) -> Cell {
    Cell::Signed(Paise::new(paise))
}

// derived: neither bill of 5 October 2026 was paid by 4 November, nor by 31 March 2027. Karnataka
// owes 10,000.00 + 900.00 + 900.00 and took the 1,800.00 as credit: 10,000.00 is disallowed.
// Maharashtra owes 20,000.00 + 3,600.00 IGST and took the 3,600.00: 20,000.00. In all 30,000.00.
#[test]
fn each_bill_is_read_with_the_credit_of_its_own_gstin() {
    let (_dir, mut api) = file();
    let mh = gstin_of(MAHARASHTRA);
    ok(api.add_gst_registration(&mh, date!(2026 - 04 - 01), false));
    buy(&mut api, 1, Some(gstin_of(COMPANY)), 29, 1_000_000);
    buy(&mut api, 2, Some(mh), 27, 2_000_000);
    let report = year_end(&mut api);
    assert_eq!(disallowed(&report, "B-1"), money(1_000_000));
    assert_eq!(disallowed(&report, "B-2"), money(2_000_000));
    assert_eq!(report.totals.last(), Some(&money(3_000_000)));
}

// derived: a bill from before the second GSTIN does not say whose credit its GST is, so it is
// refused and named, and its disallowance is a figure again once the GSTIN is recorded.
#[test]
fn a_bill_that_records_no_gstin_is_refused_until_it_does() {
    let (_dir, mut api) = file();
    buy(&mut api, 1, None, 29, 1_000_000);
    ok(api.add_gst_registration(&gstin_of(MAHARASHTRA), date!(2026 - 11 - 01), false));
    let Cell::Unsupported(u) = disallowed(&year_end(&mut api), "B-1") else {
        panic!("a refusal");
    };
    assert!(u.reason.contains("P-1"), "{u:?}");
    assert!(u.reason.contains("several GSTINs"), "{u:?}");
    let (from, to) = (date!(2026 - 10 - 01), date!(2026 - 10 - 31));
    ok(api.record_registration_between(&gstin_of(COMPANY), from, to));
    assert_eq!(disallowed(&year_end(&mut api), "B-1"), money(1_000_000));
}
