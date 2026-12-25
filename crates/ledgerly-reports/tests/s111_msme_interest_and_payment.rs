//! Round s111: the interest of MSMED Act s.16 on late payments, and the sums of an earlier year
//! deducted when they are paid.
//!
//! Provenance: `derived` by hand from MSMED Act, 2006 ss.2(b), 15 and 16, Income-tax Act, 1961
//! s.43B(h) and Income-tax Act, 2025 s.37 (`ledgerly_reports::msme::interest` and `::paid_later`
//! give the sources, read 2026-12-25). The bank rate and the amounts are ours.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BankRate, BankRates, BillAllocation, BillRefKind, BillWiseConfig, Books, EnterpriseClass,
    LedgerLine, LineRare, MsmeFact, MsmeHistory, TaxDetails, TaxLedgerKind, Voucher, VoucherMode,
    VoucherRare, VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::msme::SupplierFacts;
use ledgerly_reports::msme::interest::msme_interest;
use ledgerly_reports::msme::paid_later::msme_paid_later;
use ledgerly_reports::msme::year_end::YearEndInput;
use ledgerly_reports::{Cell, Detail, DrillKey, Report, ReportKind, ReportParams, ReportRow};
use s26_fixture::{BANK, PAYMENT, PURCHASE_TYPE, PURCHASES, SUPPLIER, params, rs};
use time::macros::date;

const CGST: LedgerId = LedgerId(120);
const SGST: LedgerId = LedgerId(121);
const TDS: LedgerId = LedgerId(122);

fn year(from: i32) -> Period {
    let first = |y| Date::from_calendar_date(y, time::Month::April, 1).unwrap();
    Period::new(first(from), first(from + 1).previous_day().unwrap()).unwrap()
}

/// The fixture's masters with Supplier One kept bill by bill, two GST ledgers and one
/// for tax deducted at source, and `vouchers`.
fn books(vouchers: Vec<Voucher>) -> Books {
    let mut b = s26_fixture::books();
    b.postings = Vec::new().into();
    let supplier = b.masters.ledgers.get_mut(&SUPPLIER).unwrap();
    supplier.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    for (id, name, kind) in [
        (CGST, "CGST", TaxLedgerKind::Cgst),
        (SGST, "SGST", TaxLedgerKind::Sgst),
        (TDS, "TDS Payable", TaxLedgerKind::Tds),
    ] {
        let mut l = b.masters.ledgers.get(&PURCHASES).unwrap().clone();
        l.id = id;
        name.clone_into(&mut l.name);
        l.group = Some(s26_fixture::CURRENT_LIABILITIES);
        l.tax = Some(TaxDetails {
            kind,
            rate_percent: None,
        });
        b.masters.ledgers.insert(id, l);
    }
    let map: BTreeMap<VoucherId, Voucher> = vouchers.into_iter().map(|v| (v.id, v)).collect();
    b.vouchers = map.into();
    b
}

fn line(ledger: LedgerId, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    }
}

fn reference(kind: BillRefKind, name: &str, amount: SignedAmount) -> Vec<BillAllocation> {
    vec![BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    }]
}

fn voucher(id: u64, on: Date, type_id: VoucherTypeId, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(format!("V/{id}").into()),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: Some(SUPPLIER),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: Some(on),
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        rare: VoucherRare::new(),
    }
}

/// A purchase of `rupees` on `ledger`, invoiced and accepted on `on`, as bill `name`.
fn bill(id: u64, on: Date, name: &str, ledger: LedgerId, rupees: i64) -> Voucher {
    let owed = SignedAmount::cr(rs(rupees));
    voucher(
        id,
        on,
        PURCHASE_TYPE,
        vec![
            line(ledger, SignedAmount::dr(rs(rupees)), Vec::new()),
            line(SUPPLIER, owed, reference(BillRefKind::New, name, owed)),
        ],
    )
}

/// A purchase of Rs 10,000 with CGST 900 and SGST 900, as bill `name` of Rs 11,800.
fn taxed_bill(id: u64, on: Date, name: &str) -> Voucher {
    let owed = SignedAmount::cr(rs(11_800));
    voucher(
        id,
        on,
        PURCHASE_TYPE,
        vec![
            line(PURCHASES, SignedAmount::dr(rs(10_000)), Vec::new()),
            line(CGST, SignedAmount::dr(rs(900)), Vec::new()),
            line(SGST, SignedAmount::dr(rs(900)), Vec::new()),
            line(SUPPLIER, owed, reference(BillRefKind::New, name, owed)),
        ],
    )
}

/// `rupees` paid from the bank against bill `name`.
fn paid(id: u64, on: Date, name: &str, rupees: i64) -> Voucher {
    let amount = SignedAmount::dr(rs(rupees));
    voucher(
        id,
        on,
        PAYMENT,
        vec![
            line(
                SUPPLIER,
                amount,
                reference(BillRefKind::Against, name, amount),
            ),
            line(BANK, SignedAmount::cr(rs(rupees)), Vec::new()),
        ],
    )
}

fn fact(from: Date, class: EnterpriseClass, agreed_days: Option<u32>) -> MsmeFact {
    MsmeFact {
        from,
        class,
        udyam: Some("UDYAM-MH-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days,
    }
}

/// Supplier One as `class` from 1 April 2023.
fn facts(class: EnterpriseClass, agreed_days: Option<u32>) -> SupplierFacts {
    let history = MsmeHistory::new(vec![fact(date!(2023 - 04 - 01), class, agreed_days)]).unwrap();
    SupplierFacts::from([(SUPPLIER, history)])
}

fn report_params(kind: AnalysisKind, period: Period) -> ReportParams {
    ReportParams {
        period,
        as_of: period.to(),
        ..params(ReportKind::Analysis(kind), Detail::Condensed)
    }
}

fn value(r: Outcome<Report>) -> Report {
    match r {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn row<'a>(r: &'a Report, label: &str) -> &'a ReportRow {
    r.rows
        .iter()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no row {label}"))
}

fn money(rupees: i64) -> Cell {
    Cell::Signed(rs(rupees))
}

fn no(cell: &Cell) -> bool {
    matches!(cell, Cell::Unsupported(_))
}

fn micro() -> SupplierFacts {
    facts(EnterpriseClass::Micro, None)
}

/// A payment of `rupees` that names no bill.
fn on_account(id: u64, on: Date, rupees: i64) -> Voucher {
    let lines = vec![
        line(SUPPLIER, SignedAmount::dr(rs(rupees)), Vec::new()),
        line(BANK, SignedAmount::cr(rs(rupees)), Vec::new()),
    ];
    voucher(id, on, PAYMENT, lines)
}

/// The interest of 2024-25 at a bank rate of 6.5 percent from 1 April 2023: three times is 19.5 a
/// year, 1.625 a month.
fn interest(books: &Books, rates: &BankRates) -> Report {
    let p = report_params(AnalysisKind::MsmeInterest, year(2024));
    value(msme_interest(books, &p, &micro(), rates).unwrap())
}

fn six_and_a_half() -> BankRates {
    BankRates::new(vec![BankRate {
        from: date!(2023 - 04 - 01),
        percent: Decimal::new(65, 1),
    }])
    .unwrap()
}

fn paise(p: i64) -> Cell {
    Cell::Signed(Paise::new(p))
}

fn text(t: &str) -> Cell {
    Cell::Text(t.to_owned())
}

// Derived, nothing agreed, so 15 days and interest from the 16th after acceptance.
// A, 1 June 2024, 1,00,000: last day 16 June, interest from 17 June.
//   40,000 paid on 17 July: one month (17 June to 16 July): 40,000 x 1.625% = 650.00, and 1 day.
//   60,000 paid on 20 August: two months, 975.00 + 60,975 x 1.625% (990.84375) = 1,965.84375, so
//   1,965.84, and 17 to 20 August are 4 days.
// B, 1 February 2025, 8,000: last day 16 February, interest from 17 February. On 31 March one month
//   is whole: 130.00, and 17 to 31 March are 15 days.
// C is paid on its last day, 1 May + 15 = 16 May.
// Together 1,08,000 late and 650.00 + 1,965.84 + 130.00 = 2,745.84.
#[test]
fn each_late_part_has_its_whole_months_and_the_days_after_them() {
    let books = books(vec![
        bill(1, date!(2024 - 06 - 01), "A", PURCHASES, 100_000),
        bill(2, date!(2025 - 02 - 01), "B", PURCHASES, 8_000),
        bill(3, date!(2024 - 05 - 01), "C", PURCHASES, 7_000),
        paid(4, date!(2024 - 07 - 17), "A", 40_000),
        paid(5, date!(2024 - 08 - 20), "A", 60_000),
        paid(6, date!(2024 - 05 - 16), "C", 7_000),
    ]);
    let r = interest(&books, &six_and_a_half());
    let lines: Vec<(&str, &[Cell])> = r
        .rows
        .iter()
        .map(|x| (x.label.as_str(), x.cells.as_slice()))
        .collect();
    let from = Cell::Date(date!(2024 - 06 - 17));
    let total = [
        Cell::Empty,
        Cell::Empty,
        money(108_000),
        Cell::Empty,
        paise(274_584),
        Cell::Empty,
    ];
    let first = [
        from.clone(),
        Cell::Date(date!(2024 - 07 - 17)),
        money(40_000),
        text("1"),
        paise(65_000),
        text("1"),
    ];
    let second = [
        from,
        Cell::Date(date!(2024 - 08 - 20)),
        money(60_000),
        text("2"),
        paise(196_584),
        text("4"),
    ];
    let open = [
        Cell::Date(date!(2025 - 02 - 17)),
        Cell::Empty,
        money(8_000),
        text("1"),
        paise(13_000),
        text("15"),
    ];
    assert_eq!(
        lines,
        [
            ("Supplier One", &total[..]),
            ("A", &first[..]),
            ("A", &second[..]),
            ("B", &open[..]),
        ]
    );
    assert_eq!(r.totals, total);
}

// Without a bank rate the late amount stands and only the interest is refused; a payment that
// names no bill may be for the unpaid one, so that line is refused whole.
#[test]
fn a_missing_rate_and_a_payment_on_account_are_refused() {
    let mut vouchers = vec![
        bill(1, date!(2024 - 06 - 01), "A", PURCHASES, 10_000),
        paid(2, date!(2024 - 08 - 20), "A", 10_000),
    ];
    let r = interest(&books(vouchers.clone()), &BankRates::default());
    let a = row(&r, "A");
    assert_eq!(a.cells.get(2), Some(&money(10_000)));
    assert!(no(a.cells.get(4).unwrap()));
    assert!(no(r.totals.get(4).unwrap()));

    vouchers.push(bill(3, date!(2025 - 01 - 01), "B", PURCHASES, 5_000));
    vouchers.push(on_account(4, date!(2025 - 03 - 01), 5_000));
    let r = interest(&books(vouchers), &six_and_a_half());
    assert!(!no(row(&r, "A").cells.get(4).unwrap()));
    assert!(no(row(&r, "B").cells.get(2).unwrap()));
}

/// The deductions on payment of the year from 1 April `from`, run on `today`; every GST rupee of a
/// bill is input credit.
fn deductions(books: &Books, facts: &SupplierFacts, from: i32, today: Date) -> Outcome<Report> {
    let credit = |_: &Voucher| Outcome::Value(rs(1_800));
    let input = YearEndInput {
        facts,
        today,
        credit: &credit,
    };
    let p = report_params(AnalysisKind::MsmePaidLater, year(from));
    msme_paid_later(books, &p, &input).unwrap()
}

/// A of 5,000 without GST and T of 10,000 with 1,800 GST, both of 2024-25 and unpaid at its end.
/// D of 25 March 2025 has until 9 April and is paid on the 5th, in time.
fn two_disallowed() -> Vec<Voucher> {
    vec![
        bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 5_000),
        taxed_bill(2, date!(2025 - 02 - 01), "T"),
        bill(3, date!(2025 - 03 - 25), "D", PURCHASES, 3_000),
        paid(4, date!(2025 - 04 - 05), "D", 3_000),
        paid(5, date!(2025 - 05 - 10), "A", 2_000),
        paid(6, date!(2025 - 06 - 05), "T", 11_800),
        paid(7, date!(2026 - 05 - 10), "A", 3_000),
    ]
}

// Derived. 2024-25 could not deduct 5,000 of A and 10,000 of T (its 1,800 of GST is credit).
// 2025-26 pays 2,000 of A and the whole of T: 2,000 + 10,000 = 12,000 deducted, 13,800 paid. The
// 3,000 left on A is deducted in 2026-27, under the 2025 Act.
#[test]
fn a_sum_is_deducted_in_the_year_it_is_paid() {
    let books = books(two_disallowed());
    let r = value(deductions(&books, &micro(), 2025, date!(2026 - 07 - 01)));
    let line = |label: &str, then, paid, allowed| {
        assert_eq!(
            row(&r, label).cells.get(1..).unwrap(),
            [text("2024-25"), money(then), money(paid), money(allowed)],
            "{label}"
        );
    };
    line("A", 5_000, 2_000, 2_000);
    line("T", 10_000, 11_800, 10_000);
    assert_eq!(row(&r, "A").key, Some(DrillKey::Voucher(VoucherId(1))));
    assert!(r.rows.iter().all(|x| x.label != "D"));
    let total = [
        Cell::Empty,
        Cell::Empty,
        money(15_000),
        money(13_800),
        money(12_000),
    ];
    assert_eq!(r.totals, total);
    assert!(r.notes.iter().any(|n| n.contains("1961, section 43B(h)")));

    let r = value(deductions(&books, &micro(), 2026, date!(2026 - 07 - 01)));
    assert_eq!(
        r.totals.get(2..).unwrap(),
        [money(5_000), money(3_000), money(3_000)]
    );
    assert!(r.notes.iter().any(|n| n.contains("2025, section 37")));
    assert!(r.notes.iter().any(|n| n.contains("not over")));
}

// A part payment of a bill with GST, a supplier with no details and a payment that names no bill
// leave the sum open.
#[test]
fn what_the_books_leave_open_is_refused() {
    let today = date!(2026 - 07 - 01);
    let part = books(vec![
        taxed_bill(1, date!(2025 - 02 - 01), "T"),
        paid(2, date!(2025 - 06 - 05), "T", 5_000),
    ]);
    let r = value(deductions(&part, &micro(), 2025, today));
    assert!(no(row(&r, "T").cells.get(4).unwrap()));
    assert!(no(r.totals.get(4).unwrap()));

    let r = value(deductions(&part, &SupplierFacts::new(), 2025, today));
    assert!(no(row(&r, "Supplier One").cells.get(4).unwrap()));

    let loose = books(vec![
        bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 5_000),
        on_account(2, date!(2025 - 06 - 05), 5_000),
    ]);
    let r = value(deductions(&loose, &micro(), 2025, today));
    assert!(no(row(&r, "A").cells.get(4).unwrap()));
}

#[test]
fn only_a_whole_year_after_the_first_disallowance_is_worked_out() {
    let books = books(two_disallowed());
    let today = date!(2026 - 07 - 01);
    // s.43B(h) applies from 2023-24, so 2023-24 itself has no earlier year; 2027-28 has not begun.
    for from in [2023, 2027] {
        let r = deductions(&books, &micro(), from, today);
        assert!(matches!(r, Outcome::Unsupported(_)), "{from}");
    }
}
