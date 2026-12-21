//! Round s110: MSME Supplier Dues and MSME Year-end Disallowance.
//!
//! Provenance: `derived` from MSMED Act, 2006 ss.2(b), 2(n) and 15, Income-tax Act, 1961
//! s.43B(h) and Income-tax Act, 2025 s.37(2)(g) (`ledgerly_reports::msme::law` and `::year_end`
//! give the sources, read 2026-12-21). The last days to pay and the outcomes of the goods accepted
//! on 20 March 2025 are the worked example of ICAI's exposure draft of the Guidance Note on Tax
//! Audit (<https://resource.cdn.icai.org/93172dtc-aps5776-exposure-draft.pdf>, read 2026-12-21).
//! The amounts are ours.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BillAllocation, BillRefKind, BillWiseConfig, Books, EnterpriseClass, LedgerLine, LineRare,
    MsmeFact, MsmeHistory, TaxDetails, TaxLedgerKind, Voucher, VoucherMode, VoucherRare,
    VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::msme::SupplierFacts;
use ledgerly_reports::msme::dues::msme_dues;
use ledgerly_reports::msme::law::{Cover, cover, pay_by};
use ledgerly_reports::msme::year_end::{YearEndInput, msme_year_end};
use ledgerly_reports::{Cell, Detail, DrillKey, Report, ReportKind, ReportParams, ReportRow};
use s26_fixture::{
    BANK, FURNITURE, JOURNAL, PAYMENT, PURCHASE_TYPE, PURCHASES, SUPPLIER, params, rs,
};
use time::macros::date;

const CGST: LedgerId = LedgerId(120);
const SGST: LedgerId = LedgerId(121);
const TDS: LedgerId = LedgerId(122);

fn year_2024() -> Period {
    Period::new(date!(2024 - 04 - 01), date!(2025 - 03 - 31)).unwrap()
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

fn dues(books: &Books, facts: &SupplierFacts) -> Report {
    let p = report_params(AnalysisKind::MsmeDues, year_2024());
    value(msme_dues(books, &p, facts).unwrap())
}

/// The disallowance of 2024-25 run on `today`, every GST rupee of a bill being input credit.
fn year_end_on(books: &Books, facts: &SupplierFacts, today: Date) -> Outcome<Report> {
    let credit = |_: &Voucher| Outcome::Value(rs(1_800));
    let input = YearEndInput {
        facts,
        today,
        credit: &credit,
    };
    let p = report_params(AnalysisKind::MsmeYearEnd, year_2024());
    msme_year_end(books, &p, &input).unwrap()
}

fn year_end(books: &Books, facts: &SupplierFacts) -> Report {
    value(year_end_on(books, facts, date!(2025 - 07 - 01)))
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

// Derived. Accepted 20 March 2025: 30 days are 11 in March and 19 in April; 92 days are cut to 45,
// which are 11 + 30 + 4, so 4 May; with nothing agreed 15 days are 11 + 4, so 4 April, the day
// before the appointed day of 5 April.
#[test]
fn the_last_day_to_pay_is_the_agreed_day_capped_or_the_day_before_the_appointed_day() {
    let accepted = date!(2025 - 03 - 20);
    for (agreed, last) in [
        (Some(30), date!(2025 - 04 - 19)),
        (Some(45), date!(2025 - 05 - 04)),
        (Some(92), date!(2025 - 05 - 04)),
        (None, date!(2025 - 04 - 04)),
        (Some(0), accepted),
    ] {
        assert_eq!(pay_by(accepted, agreed), Outcome::Value(last), "{agreed:?}");
    }
}

// Derived. The MSMED (Amendment) Act, 2026 (No. 16 of 2026, Gazette of India, Extraordinary, Part
// II, Section 1, No. 32, 13 August 2026, read 2026-12-21) amends neither s.2(b) nor s.15, so a bill
// accepted on or after 15 October 2026 has the same 15 and 45 days. 15 October + 15 = 30 October.
// 60 days agreed are cut to 45: 16 to 31 October are 16, November to the 29th are 29, 45 in all.
#[test]
fn the_amending_act_of_2026_leaves_the_days_as_they_were() {
    let accepted = date!(2026 - 10 - 15);
    assert_eq!(
        pay_by(accepted, None),
        Outcome::Value(date!(2026 - 10 - 30))
    );
    assert_eq!(
        pay_by(accepted, Some(60)),
        Outcome::Value(date!(2026 - 11 - 29))
    );
}

// A day past the calendar the app keeps is refused, never cut short.
#[test]
fn a_last_day_outside_the_calendar_is_refused() {
    assert!(matches!(pay_by(Date::MAX, None), Outcome::Unsupported(_)));
}

#[test]
fn only_a_registered_micro_or_small_enterprise_that_is_no_trader_is_covered() {
    let day = date!(2024 - 04 - 01);
    let on = |f: MsmeFact| cover(&MsmeHistory::new(vec![f]).unwrap(), day);
    let base = fact(day, EnterpriseClass::Small, Some(30));
    assert_eq!(on(base.clone()), Cover::Covered(Some(30)));
    assert_eq!(on(fact(day, EnterpriseClass::Medium, None)), Cover::Not);
    let none = MsmeFact {
        udyam: None,
        ..fact(day, EnterpriseClass::None, None)
    };
    assert_eq!(on(none), Cover::Not);
    let trader = |trader| MsmeFact {
        trader,
        ..base.clone()
    };
    assert_eq!(on(trader(Some(true))), Cover::Not);
    assert!(matches!(on(trader(None)), Cover::Unknown(_)));
    let unregistered = MsmeFact {
        udyam: None,
        ..base.clone()
    };
    assert!(matches!(on(unregistered), Cover::Unknown(_)));
    let later = fact(date!(2024 - 04 - 02), EnterpriseClass::Micro, None);
    assert!(matches!(on(later), Cover::Unknown(_)));
}

// Derived, 60 days agreed, so 45 count. A: 1 January + 45 = 15 February; 4,000 paid on the 10th is
// in time, 6,000 on the 25th is 10 days late. B: invoiced 20 January and accepted 1 February, + 45 =
// 27 days to 28 February and 18 in March; on 31 March 13 days late. C: 20 March + 45 = 4 May, not
// yet late. Unpaid 5,000 + 3,000 = 8,000, of which 5,000 is overdue.
#[test]
fn dues_show_the_last_day_the_days_late_and_what_is_unpaid() {
    let mut b = bill(2, date!(2025 - 01 - 20), "B", PURCHASES, 5_000);
    b.rare.acceptance_date = Some(date!(2025 - 02 - 01));
    let books = books(vec![
        bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 10_000),
        b,
        bill(3, date!(2025 - 03 - 20), "C", PURCHASES, 3_000),
        paid(4, date!(2025 - 02 - 10), "A", 4_000),
        paid(5, date!(2025 - 02 - 25), "A", 6_000),
    ]);
    let r = dues(&books, &facts(EnterpriseClass::Micro, Some(60)));
    let a = row(&r, "A");
    assert_eq!(a.key, Some(DrillKey::Voucher(VoucherId(1))));
    assert_eq!(
        a.cells,
        vec![
            Cell::Date(date!(2025 - 01 - 01)),
            Cell::Date(date!(2025 - 01 - 01)),
            Cell::Date(date!(2025 - 02 - 15)),
            money(10_000),
            Cell::Date(date!(2025 - 02 - 25)),
            Cell::Text("10".to_owned()),
            money(6_000),
            money(0),
            money(0),
        ]
    );
    assert_eq!(
        row(&r, "B").cells,
        vec![
            Cell::Date(date!(2025 - 01 - 20)),
            Cell::Date(date!(2025 - 02 - 01)),
            Cell::Date(date!(2025 - 03 - 18)),
            money(5_000),
            Cell::Empty,
            Cell::Text("13".to_owned()),
            money(0),
            money(5_000),
            money(5_000),
        ]
    );
    let c = row(&r, "C");
    assert_eq!(c.cells[2], Cell::Date(date!(2025 - 05 - 04)));
    assert_eq!(c.cells[5], Cell::Empty);
    assert_eq!(c.cells[8], money(0));
    let sums = [money(18_000), money(6_000), money(8_000), money(5_000)];
    for cells in [&r.totals, &row(&r, "Supplier One").cells] {
        assert_eq!(
            [&cells[3], &cells[6], &cells[7], &cells[8]],
            [&sums[0], &sums[1], &sums[2], &sums[3]]
        );
    }
}

#[test]
fn a_bill_without_a_day_of_acceptance_keeps_its_unpaid_sum_and_refuses_the_rest() {
    let mut v = bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 2_000);
    v.reference_date = None;
    let r = dues(&books(vec![v]), &facts(EnterpriseClass::Small, None));
    let a = row(&r, "A");
    assert!(no(&a.cells[1]) && no(&a.cells[2]) && no(&a.cells[5]) && no(&a.cells[8]));
    assert_eq!(a.cells[7], money(2_000));
    assert_eq!(r.totals[7], money(2_000));
    assert!(no(&r.totals[8]));
}

#[test]
fn a_medium_enterprise_has_no_dues_and_an_unrecorded_creditor_is_named() {
    let books = books(vec![bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 2_000)]);
    let r = dues(&books, &facts(EnterpriseClass::Medium, None));
    assert_eq!(r.rows.len(), 0);
    let r = dues(&books, &SupplierFacts::new());
    assert_eq!(r.rows.len(), 0);
    assert!(r.notes.iter().any(|n| n.contains("Supplier One")));
}

#[test]
fn a_purchase_with_no_bill_and_a_payment_on_account_are_not_guessed() {
    let owed = SignedAmount::cr(rs(700));
    let mut v = bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 700);
    v.ledger_lines = vec![
        line(PURCHASES, SignedAmount::dr(rs(700)), Vec::new()),
        line(SUPPLIER, owed, reference(BillRefKind::OnAccount, "", owed)),
    ]
    .into();
    let mut p = paid(2, date!(2025 - 01 - 02), "A", 700);
    let amount = SignedAmount::dr(rs(700));
    p.ledger_lines = vec![
        line(
            SUPPLIER,
            amount,
            reference(BillRefKind::OnAccount, "", amount),
        ),
        line(BANK, SignedAmount::cr(rs(700)), Vec::new()),
    ]
    .into();
    let r = dues(&books(vec![v, p]), &facts(EnterpriseClass::Micro, None));
    assert_eq!(r.totals[3], money(700));
    assert!(no(&r.totals[7]));
    assert!(r.notes.iter().any(|n| n.contains("V/2")));
}

// Derived: an advance of 300 taken by the purchase it was paid for leaves a bill of 700 and
// nothing loose.
#[test]
fn an_advance_taken_by_its_purchase_is_neither_a_bill_nor_a_loose_payment() {
    let advance = SignedAmount::dr(rs(300));
    let (taken, rest) = (SignedAmount::cr(rs(300)), SignedAmount::cr(rs(700)));
    let mut a = paid(1, date!(2024 - 12 - 20), "ADV", 300);
    a.ledger_lines = vec![
        line(
            SUPPLIER,
            advance,
            reference(BillRefKind::Advance, "ADV", advance),
        ),
        line(BANK, SignedAmount::cr(rs(300)), Vec::new()),
    ]
    .into();
    let mut refs = reference(BillRefKind::Against, "ADV", taken);
    refs.extend(reference(BillRefKind::New, "A", rest));
    let v = voucher(
        2,
        date!(2025 - 03 - 25),
        PURCHASE_TYPE,
        vec![
            line(PURCHASES, SignedAmount::dr(rs(1_000)), Vec::new()),
            line(SUPPLIER, SignedAmount::cr(rs(1_000)), refs),
        ],
    );
    let r = dues(&books(vec![a, v]), &facts(EnterpriseClass::Micro, None));
    assert_eq!(r.totals[3], money(700));
    assert_eq!(r.totals[7], money(700));
    assert!(!r.notes.iter().any(|n| n.contains("without a bill")));
}

// ICAI's example, for a bill of Rs 10,000 accepted on 20 March 2025: paid in the time s.15 gives,
// allowed in 2024-25; paid after it, disallowed in that year whole.
#[test]
fn a_bill_unpaid_at_the_year_end_is_disallowed_only_when_paid_out_of_time() {
    for (agreed, day, disallowed) in [
        (Some(30), date!(2025 - 03 - 29), 0),
        (Some(30), date!(2025 - 04 - 19), 0),
        (Some(30), date!(2025 - 05 - 10), 10_000),
        (Some(92), date!(2025 - 05 - 02), 0),
        (Some(92), date!(2025 - 05 - 08), 10_000),
        (None, date!(2025 - 04 - 04), 0),
        (None, date!(2025 - 04 - 10), 10_000),
    ] {
        let books = books(vec![
            bill(1, date!(2025 - 03 - 20), "A", PURCHASES, 10_000),
            paid(2, day, "A", 10_000),
        ]);
        let r = year_end(&books, &facts(EnterpriseClass::Micro, agreed));
        assert_eq!(r.totals[5], money(disallowed), "{agreed:?} paid {day}");
        assert_eq!(r.rows.is_empty(), disallowed == 0);
    }
}

// Derived: late in the year but paid before it ends is allowed (paragraph 42.26: "outstanding on
// the last date of the previous year"). Without GST a part-payment leaves 10,000 - 4,000 = 6,000.
#[test]
fn a_bill_paid_late_within_the_year_is_allowed_and_a_part_payment_leaves_the_rest() {
    let first = bill(1, date!(2024 - 06 - 01), "A", PURCHASES, 10_000);
    let late = books(vec![
        first.clone(),
        paid(2, date!(2025 - 03 - 31), "A", 10_000),
    ]);
    let f = facts(EnterpriseClass::Micro, None);
    assert_eq!(year_end(&late, &f).totals[5], money(0));
    let part = books(vec![first, paid(2, date!(2024 - 06 - 10), "A", 4_000)]);
    let r = year_end(&part, &f);
    assert_eq!(r.totals[4], money(6_000));
    assert_eq!(r.totals[5], money(6_000));
}

// Derived: the bill of 11,800 has 1,800 of GST taken as credit, never an expense, so 10,000 was
// claimed. A payment of 5,000 does not say how much of it was the GST.
#[test]
fn gst_taken_as_credit_is_not_disallowed_and_a_part_payment_of_a_taxed_bill_is_refused() {
    let f = facts(EnterpriseClass::Small, None);
    let r = year_end(&books(vec![taxed_bill(1, date!(2025 - 01 - 01), "A")]), &f);
    assert_eq!(r.totals[4], money(11_800));
    assert_eq!(r.totals[5], money(10_000));
    let r = year_end(
        &books(vec![
            taxed_bill(1, date!(2025 - 01 - 01), "A"),
            paid(2, date!(2025 - 01 - 05), "A", 5_000),
        ]),
        &f,
    );
    assert!(no(&row(&r, "A").cells[5]));
    assert!(no(&r.totals[5]));
}

/// `v`, a purchase of `rupees` in all, with Rs 200 of tax deducted at source credited in it.
fn with_tax_deducted(mut v: Voucher, rupees: i64) -> Voucher {
    let owed = SignedAmount::cr(rs(rupees - 200));
    let mut lines: Vec<LedgerLine> = v.ledger_lines.to_vec();
    lines.pop();
    lines.push(line(TDS, SignedAmount::cr(rs(200)), Vec::new()));
    lines.push(line(SUPPLIER, owed, reference(BillRefKind::New, "A", owed)));
    v.ledger_lines = lines.into();
    v
}

// Derived: 2 percent of 10,000 is 200 deducted at source, which is the supplier's income received
// (1961 Act s.198) and cannot be asked of the supplier again (s.205), so it is not a sum payable to
// the supplier. With GST the bill owes 11,800 - 200 = 11,600, of which 1,800 is credit: 9,800 is
// disallowed. Without GST it owes 9,800, and 4,000 paid in time leaves 5,800.
#[test]
fn tax_deducted_at_source_is_not_owed_to_the_supplier() {
    let f = facts(EnterpriseClass::Small, None);
    let on = date!(2025 - 01 - 01);
    let taxed = with_tax_deducted(taxed_bill(1, on, "A"), 11_800);
    let r = year_end(&books(vec![taxed]), &f);
    assert_eq!(r.totals[4], money(11_600));
    assert_eq!(r.totals[5], money(9_800));
    let plain = with_tax_deducted(bill(1, on, "A", PURCHASES, 10_000), 10_000);
    let r = year_end(
        &books(vec![plain, paid(2, date!(2025 - 01 - 05), "A", 4_000)]),
        &f,
    );
    assert_eq!(r.totals[4], money(5_800));
    assert_eq!(r.totals[5], money(5_800));
}

// Tax taken out of the supplier's account by a journal of its own is refused, and named.
#[test]
fn tax_deducted_by_a_later_journal_is_refused_as_tds() {
    let amount = SignedAmount::dr(rs(200));
    let journal = voucher(
        2,
        date!(2025 - 01 - 31),
        JOURNAL,
        vec![
            line(
                SUPPLIER,
                amount,
                reference(BillRefKind::Against, "A", amount),
            ),
            line(TDS, SignedAmount::cr(rs(200)), Vec::new()),
        ],
    );
    let first = bill(1, date!(2025 - 01 - 01), "A", PURCHASES, 10_000);
    let r = year_end(
        &books(vec![first, journal]),
        &facts(EnterpriseClass::Small, None),
    );
    let Cell::Unsupported(u) = &row(&r, "A").cells[5] else {
        panic!("{:?}", row(&r, "A").cells);
    };
    assert!(u.reason.contains("TDS"), "{}", u.reason);
    assert!(no(&r.totals[5]));
}

#[test]
fn a_bill_whose_gst_is_not_all_credit_is_refused() {
    let books = books(vec![taxed_bill(1, date!(2025 - 01 - 01), "A")]);
    let f = facts(EnterpriseClass::Small, None);
    let credit = |_: &Voucher| Outcome::Value(Paise::ZERO);
    let input = YearEndInput {
        facts: &f,
        today: date!(2025 - 07 - 01),
        credit: &credit,
    };
    let p = report_params(AnalysisKind::MsmeYearEnd, year_2024());
    let r = value(msme_year_end(&books, &p, &input).unwrap());
    assert!(no(&r.totals[5]));
}

#[test]
fn capital_goods_are_not_disallowed() {
    let books = books(vec![bill(1, date!(2025 - 01 - 01), "A", FURNITURE, 10_000)]);
    let r = year_end(&books, &facts(EnterpriseClass::Micro, None));
    assert_eq!(r.rows.len(), 0);
    assert_eq!(r.totals[5], money(0));
}

#[test]
fn a_year_not_closed_or_not_whole_is_refused() {
    let b = books(Vec::new());
    let f = facts(EnterpriseClass::Micro, None);
    assert!(matches!(
        year_end_on(&b, &f, date!(2025 - 03 - 31)),
        Outcome::Unsupported(_)
    ));
    let credit = |_: &Voucher| Outcome::Value(Paise::ZERO);
    let input = YearEndInput {
        facts: &f,
        today: date!(2025 - 07 - 01),
        credit: &credit,
    };
    let half = Period::new(date!(2024 - 04 - 01), date!(2024 - 09 - 30)).unwrap();
    let before = Period::new(date!(2022 - 04 - 01), date!(2023 - 03 - 31)).unwrap();
    for period in [half, before] {
        let p = report_params(AnalysisKind::MsmeYearEnd, period);
        assert!(matches!(
            msme_year_end(&b, &p, &input).unwrap(),
            Outcome::Unsupported(_)
        ));
    }
}

// The last day is 19 April 2025: on 10 April the bill can still be paid in time.
#[test]
fn what_the_books_do_not_settle_is_refused_and_so_is_the_total() {
    let f = facts(EnterpriseClass::Micro, Some(30));
    let open = bill(1, date!(2025 - 03 - 20), "A", PURCHASES, 10_000);
    let running = value(year_end_on(
        &books(vec![open.clone()]),
        &f,
        date!(2025 - 04 - 10),
    ));
    assert!(no(&running.totals[5]));

    // Settled by a journal, which does not say the supplier was paid.
    let mut journal = paid(2, date!(2025 - 03 - 25), "A", 10_000);
    journal.type_id = JOURNAL;
    let r = year_end(&books(vec![open.clone(), journal]), &f);
    assert!(no(&r.totals[5]));

    // The supplier turns medium between acceptance and the last day.
    let history = MsmeHistory::new(vec![
        fact(date!(2023 - 04 - 01), EnterpriseClass::Micro, Some(30)),
        fact(date!(2025 - 04 - 01), EnterpriseClass::Medium, None),
    ])
    .unwrap();
    let changed = SupplierFacts::from([(SUPPLIER, history)]);
    let r = year_end(&books(vec![open.clone()]), &changed);
    assert!(no(&r.totals[5]));

    // Invoiced in the year and entered in the next one.
    let mut across = open.clone();
    across.date = date!(2025 - 04 - 02);
    let r = year_end(&books(vec![across]), &f);
    assert!(no(&r.totals[5]));

    // A creditor owed money at the year end with nothing recorded of it.
    let r = year_end(&books(vec![open]), &SupplierFacts::new());
    assert!(no(&row(&r, "Supplier One").cells[5]));
    assert!(no(&r.totals[5]));
}
