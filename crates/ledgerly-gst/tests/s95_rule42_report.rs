//! S95 tests: the Rule 42 reversal of input credit for a tax period and for a financial year
//! (`rule42_report`), and the journals that carry it. Not built or run when written.
//!
//! Provenance: `derived`, by hand, from CGST Rules rule 42 (read 2026-12-20; the commentary page
//! gst.taxbykk.com, since the official page did not open): T, T1 to T4, C1 = T - (T1 + T2 + T3),
//! C2 = C1 - T4, D1 = E / F x C2, D2 = 5% of C2 where the common credit is partly for
//! non-business use, C3 = C2 - D1 - D2, each tax head on its own; Rule 42(2): the year again,
//! the excess of the final D1 + D2 over the months' is reversed, the shortfall is claimed, each
//! not later than the September return after the year; and CBIC Circular 170/02/2022-GST para
//! 4.3 B (rule 42 reversals in 4(B)(1)).
//!
//! The books (Karnataka, monthly filer, 18% = CGST 9% + SGST 9%):
//! * January 2026 purchases: 50,000.00 (credit 4,500.00 CGST and 4,500.00 SGST) and 10,000.00 on
//!   a ledger marked ineligible (900.00 each). T = 5,400.00 each (540,000 paise), T3 = 900.00 each
//!   (90,000 paise): the portal's 4(A)(5) holds ineligible credit too (para 4.3 A).
//! * January 2026 sales: 8,00,000.00 taxable and 2,00,000.00 exempt: E = 2,00,000.00
//!   (20,000,000 paise), F = 10,00,000.00 (100,000,000 paise), E / F = 1 / 5.
//! * Marked by the user as for taxable supplies only (T4): 2,000.00 each (200,000 paise).
//! * C1 = 540,000 - 90,000 = 450,000; C2 = 450,000 - 200,000 = 250,000; D1 = 250,000 / 5 =
//!   50,000; D2 = 0; C3 = 250,000 - 50,000 = 200,000; reversal D1 + D2 = 50,000 each head.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period,
    Rate, SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, ItcTable4, build_gstr3b};
use ledgerly_gst::itc_adjustment::{ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY};
use ledgerly_gst::itc_conditions::ReturnCycle;
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::rule42_report::{
    Rule42Marks, Rule42Month, Rule42Note, Rule42Year, rule42_month, rule42_year,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, GstClassification,
    GstRegistration, Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, PartyDetails, RareFields, RegistrationType, RestartPeriod, TaxDetails,
    TaxLedgerKind, Taxability, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const PURCHASE_TYPE: VoucherTypeId = VoucherTypeId(2);
const JOURNAL_TYPE: VoucherTypeId = VoucherTypeId(6);
const SUPPLIER: LedgerId = LedgerId(12);
const PURCHASE18: LedgerId = LedgerId(22);
const CGST: LedgerId = LedgerId(31);
const SGST: LedgerId = LedgerId(32);
const EXPENSE: LedgerId = LedgerId(33);
const CUSTOMER: LedgerId = LedgerId(11);
const PURCHASE_BLOCKED: LedgerId = LedgerId(23);
const SALES18: LedgerId = LedgerId(41);
const SALES_EXEMPT: LedgerId = LedgerId(42);
const SALES_TYPE: VoucherTypeId = VoucherTypeId(3);

fn state() -> StateCode {
    StateCode::new(29).unwrap()
}

fn gstin() -> Gstin {
    Gstin::parse("29ABCDE1234F1ZW").unwrap()
}

fn month(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

fn january() -> Period {
    month(date!(2026 - 01 - 01), date!(2026 - 01 - 31))
}

fn february() -> Period {
    month(date!(2026 - 02 - 01), date!(2026 - 02 - 28))
}

fn pack() -> RulePack {
    let text = "version = \"fixture-s93\"\n\
        [[entry]]\nid = \"slab.eighteen\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"18\"\ncgst_percent = \"9\"\nsgst_percent = \"9\"\n\
        [[entry]]\nid = \"itc.blocked.motor_vehicles\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(a)\"\n\
        [entry.params]\nsection = \"17(5)(a)\"\nhsn_prefixes = \"8703\"\n\
        [[entry]]\nid = \"itc.blocked.vessels_aircraft\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(aa)\"\n\
        [entry.params]\nsection = \"17(5)(aa)\"\nhsn_prefixes = \"8802\"\n\
        [[entry]]\nid = \"itc.blocked.food_beverages\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(b)\"\n\
        [entry.params]\nsection = \"17(5)(b)\"\nhsn_prefixes = \"9963\"\n";
    load_pack(text).unwrap()
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Co".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(),
            state: state(),
            effective_from: date!(2017 - 07 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn plain_ledger(id: LedgerId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Ledger {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn voucher_type(id: VoucherTypeId, name: &str, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.chars().take(3).collect(),
        numbering: NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: true,
            prefix: String::new(),
            suffix: String::new(),
            width: 0,
            restart: RestartPeriod::Yearly,
            series: vec![],
            start: 1,
            prefill_zero: true,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    m.groups.insert(
        GroupId(1),
        Group {
            id: GroupId(1),
            name: "Group 1".to_owned(),
            aliases: vec![],
            parent: None,
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            ineligible_itc: None,
            tally: None,
        },
    );
    m.voucher_types.insert(
        PURCHASE_TYPE,
        voucher_type(PURCHASE_TYPE, "Purchase", BaseVoucherKind::Purchase),
    );
    m.voucher_types.insert(
        SALES_TYPE,
        voucher_type(SALES_TYPE, "Sales", BaseVoucherKind::Sales),
    );
    m.voucher_types.insert(
        JOURNAL_TYPE,
        voucher_type(JOURNAL_TYPE, "Journal", BaseVoucherKind::Journal),
    );
    let mut supplier = plain_ledger(SUPPLIER);
    supplier.party = Some(PartyDetails {
        registration: RegistrationType::Regular,
        gstin: None,
        pan: None,
        state: Some(state()),
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    m.ledgers.insert(SUPPLIER, supplier);
    let mut purchases = plain_ledger(PURCHASE18);
    purchases.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("482010").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::new(18, 0))),
        nature: None,
        reverse_charge: false,
    });
    m.ledgers.insert(PURCHASE18, purchases);
    for (id, kind) in [(CGST, TaxLedgerKind::Cgst), (SGST, TaxLedgerKind::Sgst)] {
        let mut tax = plain_ledger(id);
        tax.tax = Some(TaxDetails {
            kind,
            rate_percent: None,
        });
        m.ledgers.insert(id, tax);
    }
    add_sales_and_blocked(&mut m);
    m.ledgers.insert(EXPENSE, plain_ledger(EXPENSE));
    m
}

/// The ineligible purchase ledger, the customer and the two sales ledgers.
fn add_sales_and_blocked(m: &mut Masters) {
    let mut blocked = m.ledgers.get(&PURCHASE18).cloned().unwrap();
    blocked.id = PURCHASE_BLOCKED;
    blocked.ineligible_itc = Some(true);
    m.ledgers.insert(PURCHASE_BLOCKED, blocked);
    let mut customer = m.ledgers.get(&SUPPLIER).cloned().unwrap();
    customer.id = CUSTOMER;
    m.ledgers.insert(CUSTOMER, customer);
    for (id, taxability, percent) in [
        (
            SALES18,
            Taxability::Taxable,
            Some(Rate(Decimal::new(18, 0))),
        ),
        (SALES_EXEMPT, Taxability::Exempt, None),
    ] {
        let mut sales = plain_ledger(id);
        sales.gst = Some(GstClassification {
            hsn: None,
            taxability,
            rate_percent: percent,
            nature: None,
            reverse_charge: false,
        });
        m.ledgers.insert(id, sales);
    }
}

fn base_voucher(id: u64, type_id: VoucherTypeId, mode: VoucherMode, on: Date) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(id.to_string().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode,
        party: None,
        place_of_supply: Some(state()),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![].into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn line(ledger: LedgerId, paise: i64, credit: bool) -> LedgerLine {
    let amount = Paise::new(paise);
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: if credit {
            SignedAmount::cr(amount)
        } else {
            SignedAmount::dr(amount)
        },
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

fn purchase(id: u64, on: Date, paise: i64) -> Voucher {
    Voucher {
        party: Some(SUPPLIER),
        ledger_lines: vec![line(PURCHASE18, paise, false)].into(),
        ..base_voucher(id, PURCHASE_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

/// A marked journal: `kind` is `reversal` (credits the tax ledgers) or `reclaim` (debits them),
/// each head by `each` paise.
fn journal(id: u64, on: Date, kind: &str, reason: &str, each: i64) -> Voucher {
    let credit_tax = kind == "reversal";
    let mut extra = BTreeMap::new();
    extra.insert(ITC_ADJUSTMENT_KEY.to_owned(), kind.to_owned());
    extra.insert(ITC_ADJUSTMENT_REASON_KEY.to_owned(), reason.to_owned());
    Voucher {
        rare: RareFields {
            extra: extra.into(),
            ..RareFields::EMPTY
        }
        .into(),
        ledger_lines: vec![
            line(CGST, each, credit_tax),
            line(SGST, each, credit_tax),
            line(EXPENSE, each * 2, !credit_tax),
        ]
        .into(),
        ..base_voucher(id, JOURNAL_TYPE, VoucherMode::AsVoucher, on)
    }
}

fn books_with(vouchers: Vec<Voucher>) -> Books {
    Books {
        company: company(),
        masters: masters(),
        vouchers: vouchers.into_iter().map(|v| (v.id, v)).collect(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

fn each(paise: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::ZERO,
        central: Paise::new(paise),
        state_ut: Paise::new(paise),
        cess: Paise::ZERO,
    }
}

const MONTHLY: Option<ReturnCycle> = Some(ReturnCycle::Monthly);

fn blocked_purchase(id: u64, on: Date, paise: i64) -> Voucher {
    Voucher {
        party: Some(SUPPLIER),
        ledger_lines: vec![line(PURCHASE_BLOCKED, paise, false)].into(),
        ..base_voucher(id, PURCHASE_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

fn sale(id: u64, on: Date, ledger: LedgerId, paise: i64) -> Voucher {
    Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![line(ledger, paise, true)].into(),
        ..base_voucher(id, SALES_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

/// The January 2026 books of the module doc, without any journal.
fn january_vouchers() -> Vec<Voucher> {
    vec![
        purchase(1, date!(2026 - 01 - 15), 5_000_000),
        blocked_purchase(2, date!(2026 - 01 - 16), 1_000_000),
        sale(3, date!(2026 - 01 - 20), SALES18, 80_000_000),
        sale(4, date!(2026 - 01 - 21), SALES_EXEMPT, 20_000_000),
    ]
}

fn marks() -> Rule42Marks {
    Rule42Marks {
        taxable_only: each(200_000),
        ..Rule42Marks::default()
    }
}

fn month_of(books: &Books, p: Period, m: Rule42Marks) -> Outcome<Rule42Month> {
    rule42_month(books, &gstin(), p, MONTHLY, &pack(), m).unwrap()
}

fn month_value(books: &Books, p: Period, m: Rule42Marks) -> Rule42Month {
    match month_of(books, p, m) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("no working: {u:?}"),
    }
}

/// A day after the end of 2025-26: the year is over.
fn after_the_year() -> Date {
    date!(2026 - 12 - 20)
}

fn year_on(books: &Books, kept: &[(Period, Rule42Marks)], today: Date) -> Outcome<Rule42Year> {
    let by_day: BTreeMap<Date, Rule42Marks> = kept.iter().map(|(p, m)| (p.from(), *m)).collect();
    let fy = FinancialYear::april(2025).unwrap();
    rule42_year(books, &gstin(), fy, MONTHLY, &pack(), &by_day, today).unwrap()
}

fn year_value(books: &Books, kept: &[(Period, Rule42Marks)]) -> Rule42Year {
    year_value_on(books, kept, after_the_year())
}

fn year_value_on(books: &Books, kept: &[(Period, Rule42Marks)], today: Date) -> Rule42Year {
    match year_on(books, kept, today) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("no year: {u:?}"),
    }
}

fn row(books: &Books, p: Period) -> ItcTable4 {
    match build_gstr3b(books, &gstin(), p, &pack(), None).unwrap() {
        Outcome::Value(w) => match w.itc_table_4 {
            Outcome::Value(t) => t,
            Outcome::Unsupported(u) => panic!("table 4 not worked out: {u:?}"),
        },
        Outcome::Unsupported(u) => panic!("no working: {u:?}"),
    }
}

fn september() -> Period {
    month(date!(2026 - 09 - 01), date!(2026 - 09 - 30))
}

#[test]
fn a_month_with_exempt_and_taxable_sales_works_through_each_step() {
    let books = books_with(january_vouchers());
    let m = month_value(&books, january(), marks());
    assert_eq!(m.exempt_turnover, Paise::new(20_000_000));
    assert_eq!(m.total_turnover, Paise::new(100_000_000));
    assert_eq!(m.total, each(540_000));
    assert_eq!(m.blocked, each(90_000));
    assert_eq!(m.steps.c1, each(450_000));
    assert_eq!(m.steps.c2, each(250_000));
    assert_eq!(m.steps.d1, each(50_000));
    assert_eq!(m.steps.d2, Gstr3bTaxAmounts::default());
    assert_eq!(m.steps.c3, each(200_000));
    assert_eq!(m.steps.reversal, each(50_000));
    assert_eq!(m.entered, Gstr3bTaxAmounts::default());
    assert_eq!(m.still_to_enter, each(50_000));
    assert_eq!(m.notes, vec![Rule42Note::SpecialSuppliesNotSeparated]);
}

#[test]
fn the_reversal_journal_is_in_4b1_and_does_not_count_twice_with_the_blocked_credit() {
    // 4(B)(1) = blocked 90,000 + rule 42 50,000 = 140,000 each; 4(C) = 540,000 - 140,000 = 400,000.
    let mut vouchers = january_vouchers();
    vouchers.push(journal(
        10,
        date!(2026 - 01 - 31),
        "reversal",
        "rule42_monthly",
        50_000,
    ));
    let books = books_with(vouchers);
    let t = row(&books, january());
    assert_eq!(t.reversed_permanently, each(140_000));
    assert_eq!(t.reversed_other, Gstr3bTaxAmounts::default());
    assert_eq!(t.net_before_4b2, each(400_000));
    // The working still takes T3 as 90,000: the journal is not blocked credit.
    let m = month_value(&books, january(), marks());
    assert_eq!(m.blocked, each(90_000));
    assert_eq!(m.steps.reversal, each(50_000));
    assert_eq!(m.entered, each(50_000));
    assert_eq!(m.still_to_enter, Gstr3bTaxAmounts::default());
    assert_eq!(m.entered_over, Gstr3bTaxAmounts::default());
}

#[test]
fn a_journal_above_the_working_is_shown_as_above() {
    let mut vouchers = january_vouchers();
    vouchers.push(journal(
        10,
        date!(2026 - 01 - 31),
        "reversal",
        "rule42_monthly",
        60_000,
    ));
    let m = month_value(&books_with(vouchers), january(), marks());
    assert_eq!(m.still_to_enter, Gstr3bTaxAmounts::default());
    assert_eq!(m.entered_over, each(10_000));
}

#[test]
fn blocked_credit_is_left_out_of_the_shared_credit() {
    // With nothing marked: C1 = T - T3 = 540,000 - 90,000 = 450,000 and C2 = C1; D1 = 450,000 / 5
    // = 90,000. Had the blocked 90,000 been left in, D1 would be 108,000.
    let books = books_with(january_vouchers());
    let m = month_value(&books, january(), Rule42Marks::default());
    assert_eq!(m.steps.c1, each(450_000));
    assert_eq!(m.steps.c2, each(450_000));
    assert_eq!(m.steps.d1, each(90_000));
    assert_eq!(
        m.notes,
        vec![
            Rule42Note::NothingMarked,
            Rule42Note::SpecialSuppliesNotSeparated
        ]
    );
}

#[test]
fn books_with_no_exempt_supply_have_nothing_to_reverse_and_table_4_is_as_before() {
    let books = books_with(vec![
        purchase(1, date!(2026 - 01 - 15), 5_000_000),
        sale(3, date!(2026 - 01 - 20), SALES18, 80_000_000),
    ]);
    let m = month_value(&books, january(), Rule42Marks::default());
    assert_eq!(m.exempt_turnover, Paise::ZERO);
    assert_eq!(m.steps.reversal, Gstr3bTaxAmounts::default());
    assert!(m.notes.contains(&Rule42Note::NoExemptSupply));
    assert!(m.notes.contains(&Rule42Note::NothingToReverse));
    // derived: 4(C) = 4(A) = 450,000 each, no reversal row.
    let t = row(&books, january());
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.net_before_4b2, each(450_000));
}

#[test]
fn a_month_with_no_turnover_takes_e_and_f_of_the_last_month_with_turnover() {
    // February has purchases of 60,000.00 (credit 5,400.00 each = 540,000) and no sale, so E / F
    // of January (1 / 5) is taken: D1 = 540,000 / 5 = 108,000 each.
    let mut vouchers = january_vouchers();
    vouchers.push(purchase(5, date!(2026 - 02 - 12), 6_000_000));
    let m = month_value(&books_with(vouchers), february(), Rule42Marks::default());
    assert_eq!(m.steps.d1, each(108_000));
    assert!(m.notes.contains(&Rule42Note::EarlierTurnover(january())));
}

#[test]
fn a_month_with_no_turnover_and_no_earlier_turnover_is_unsupported() {
    let books = books_with(vec![purchase(5, date!(2026 - 02 - 12), 6_000_000)]);
    match month_of(&books, february(), Rule42Marks::default()) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("turnover"), "{u:?}"),
        Outcome::Value(v) => panic!("a working was given: {v:?}"),
    }
}

#[test]
fn a_month_with_no_turnover_and_no_shared_credit_has_nothing_to_reverse() {
    // provenance: derived, rule 42(1)(i) and (j): D1 = E / F x C2 and D2 = 5% of C2. February has
    // no turnover, none before it, and the whole credit of 540,000 paise each is marked T4, so C2
    // = 0 and D1 = D2 = 0 whatever E / F is.
    let books = books_with(vec![purchase(5, date!(2026 - 02 - 12), 6_000_000)]);
    let taxable_only = Rule42Marks {
        taxable_only: each(540_000),
        ..Rule42Marks::default()
    };
    let m = month_value(&books, february(), taxable_only);
    assert_eq!(m.steps.c1, each(540_000));
    assert_eq!(m.steps.c2, each(0));
    assert_eq!(m.steps.reversal, each(0));
}

#[test]
fn supplies_outside_gst_are_refused_for_the_duty_in_their_value() {
    // provenance: derived, CGST Act s.2(47), "and includes non-taxable supply", and s.2(112),
    // "aggregate value of all taxable supplies ... and exempt supplies", so they count in E and F;
    // the Explanation to rule 42(1)(i) leaves out "any duty or tax levied under entry 84 ... of
    // List I ... and entry 51 and 54 of List II", which the books do not hold.
    let mut books = books_with(january_vouchers());
    if let Some(gst) = books
        .masters
        .ledgers
        .get_mut(&SALES_EXEMPT)
        .and_then(|l| l.gst.as_mut())
    {
        gst.taxability = Taxability::NonGst;
    }
    match month_of(&books, january(), Rule42Marks::default()) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("excise duty"), "{u:?}"),
        Outcome::Value(v) => panic!("a working was given: {v:?}"),
    }
}

#[test]
fn credit_marked_above_the_credit_in_the_books_is_unsupported() {
    // T4 of 5,000.00 each is above C1 = 4,500.00 each.
    let books = books_with(january_vouchers());
    let too_much = Rule42Marks {
        taxable_only: each(500_000),
        ..Rule42Marks::default()
    };
    match month_of(&books, january(), too_much) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("more than the credit"), "{u:?}"),
        Outcome::Value(v) => panic!("a working was given: {v:?}"),
    }
}

#[test]
fn a_filing_frequency_is_needed() {
    let books = books_with(january_vouchers());
    let out = rule42_month(&books, &gstin(), january(), None, &pack(), marks()).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)));
}

#[test]
fn a_year_with_more_to_reverse_gives_the_extra_the_last_day_and_interest_from_april() {
    // Final D1 + D2 for 2025-26 = 50,000 each (the year is January alone); the months reversed
    // 30,000 each, so 20,000 each more is reversed, not later than the September 2026 return,
    // with interest from 1 April 2026 (Rule 42(2)(a)).
    let mut vouchers = january_vouchers();
    vouchers.push(journal(
        10,
        date!(2026 - 01 - 31),
        "reversal",
        "rule42_monthly",
        30_000,
    ));
    let books = books_with(vouchers);
    let y = year_value(&books, &[(january(), marks())]);
    assert_eq!(y.inputs.total, each(540_000));
    assert_eq!(y.inputs.blocked, each(90_000));
    assert_eq!(y.inputs.taxable_only, each(200_000));
    assert_eq!(y.annual.final_credit.reversal, each(50_000));
    assert_eq!(y.reversed_in_months, each(30_000));
    assert_eq!(y.annual.additional_reversal, each(20_000));
    assert_eq!(y.annual.credit_to_reclaim, Gstr3bTaxAmounts::default());
    assert_eq!(y.annual.last_return_period, september());
    assert_eq!(y.annual.interest_from, Some(date!(2026 - 04 - 01)));
    assert!(matches!(y.annual.interest, Outcome::Unsupported(_)));
    assert_eq!(y.additional_left, each(20_000));
    assert_eq!(y.rows.len(), 12);
}

#[test]
fn the_extra_reversal_entered_in_september_is_set_against_the_difference() {
    let mut vouchers = january_vouchers();
    vouchers.push(journal(
        10,
        date!(2026 - 01 - 31),
        "reversal",
        "rule42_monthly",
        30_000,
    ));
    vouchers.push(journal(
        11,
        date!(2026 - 09 - 15),
        "reversal",
        "rule42_excess",
        20_000,
    ));
    // September's own purchase gives the credit the reversal is taken off (540,000 each).
    vouchers.push(purchase(12, date!(2026 - 09 - 12), 6_000_000));
    let books = books_with(vouchers);
    let y = year_value(&books, &[(january(), marks())]);
    assert_eq!(y.entered_additional, each(20_000));
    assert_eq!(y.additional_left, Gstr3bTaxAmounts::default());
    assert_eq!(y.additional_over, Gstr3bTaxAmounts::default());
    // derived: the September return holds it in 4(B)(1), as Rule 42 reversals are.
    assert_eq!(row(&books, september()).reversed_permanently, each(20_000));
}

#[test]
fn a_year_with_too_much_reversed_is_claimed_again_in_4a5_and_4d1() {
    // The months reversed 70,000 each against a final 50,000: 20,000 each is claimed again,
    // no interest. The claim of 20,000 each on 10 September 2026 is in 4(A)(5) and 4(D)(1) of
    // that return, and is set against the Rule 42 reversals, not the 4(B)(2) ones.
    let mut vouchers = january_vouchers();
    vouchers.push(journal(
        10,
        date!(2026 - 01 - 31),
        "reversal",
        "rule42_monthly",
        70_000,
    ));
    let books = books_with(vouchers.clone());
    let y = year_value(&books, &[(january(), marks())]);
    assert_eq!(y.annual.additional_reversal, Gstr3bTaxAmounts::default());
    assert_eq!(y.annual.credit_to_reclaim, each(20_000));
    assert_eq!(y.annual.interest_from, None);
    assert_eq!(y.reclaim_left, each(20_000));
    vouchers.push(journal(
        11,
        date!(2026 - 09 - 10),
        "reclaim",
        "rule42_reclaim",
        20_000,
    ));
    let claimed = books_with(vouchers);
    let after = year_value(&claimed, &[(january(), marks())]);
    assert_eq!(after.entered_reclaim, each(20_000));
    assert_eq!(after.reclaim_left, Gstr3bTaxAmounts::default());
    let t = row(&claimed, september());
    assert_eq!(t.reclaimed, each(20_000));
    assert_eq!(t.reversed_other, Gstr3bTaxAmounts::default());
}

#[test]
fn a_rule_42_claim_above_the_rule_42_reversals_is_unsupported_naming_the_voucher() {
    // Only 30,000 each was reversed under Rule 42; a claim of 40,000 each on 10 September is 10,000
    // above it. A 4(B)(2) reversal of 100,000 would not cover it: the groups are kept apart.
    let books = books_with(vec![
        journal(
            10,
            date!(2026 - 01 - 31),
            "reversal",
            "rule42_monthly",
            30_000,
        ),
        journal(12, date!(2026 - 01 - 31), "reversal", "other", 100_000),
        journal(
            11,
            date!(2026 - 09 - 10),
            "reclaim",
            "rule42_reclaim",
            40_000,
        ),
    ]);
    match build_gstr3b(&books, &gstin(), september(), &pack(), None).unwrap() {
        Outcome::Value(w) => match w.itc_table_4 {
            Outcome::Unsupported(u) => {
                assert!(u.reason.contains("voucher 11 dated 2026-09-10"), "{u:?}");
            }
            Outcome::Value(t) => panic!("a table was given: {t:?}"),
        },
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("voucher 11 dated 2026-09-10"), "{u:?}");
        }
    }
}

#[test]
fn a_reason_that_does_not_go_with_the_kind_is_unsupported() {
    let books = books_with(vec![journal(
        10,
        date!(2026 - 01 - 31),
        "reclaim",
        "rule42_monthly",
        30_000,
    )]);
    match build_gstr3b(&books, &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Value(w) => match w.itc_table_4 {
            Outcome::Unsupported(u) => {
                assert!(u.reason.contains("voucher 10 dated 2026-01-31"), "{u:?}");
            }
            Outcome::Value(t) => panic!("a table was given: {t:?}"),
        },
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("voucher 10 dated 2026-01-31"), "{u:?}");
        }
    }
}

#[test]
fn the_marks_are_kept_as_text_and_read_back() {
    let kept = Rule42Marks {
        non_business: each(1),
        exempt_only: each(22),
        taxable_only: each(333),
        capital_goods: each(4_444),
        partly_non_business: true,
    };
    assert_eq!(Rule42Marks::from_text(&kept.to_text()), Some(kept));
    assert_eq!(
        Rule42Marks::from_text(&Rule42Marks::default().to_text()),
        Some(Rule42Marks::default())
    );
    assert_eq!(Rule42Marks::from_text("1,2,3"), None);
    assert_eq!(Rule42Marks::from_text("not a number"), None);
    let negative = "-1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0";
    assert_eq!(Rule42Marks::from_text(negative), None);
    let flag_two = "0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,2";
    assert_eq!(Rule42Marks::from_text(flag_two), None);
}

/// T1 20,000, T2 30,000 and T4 200,000 in the central and state heads, in January 2026.
fn exclusive_marks() -> Rule42Marks {
    Rule42Marks {
        non_business: each(20_000),
        exempt_only: each(30_000),
        taxable_only: each(200_000),
        ..Rule42Marks::default()
    }
}

fn january_with(journals: &[i64]) -> Books {
    let mut vouchers = january_vouchers();
    for (n, each_paise) in journals.iter().enumerate() {
        vouchers.push(journal(
            10 + u64::try_from(n).unwrap(),
            date!(2026 - 01 - 31),
            "reversal",
            "rule42_monthly",
            *each_paise,
        ));
    }
    books_with(vouchers)
}

#[test]
fn a_month_with_t1_and_t2_marked_reverses_them_in_full_with_d1_and_d2() {
    // derived: T = 540,000, T3 = 90,000, T1 = 20,000, T2 = 30,000, T4 = 200,000 each head.
    // C1 = 540,000 - (20,000 + 30,000 + 90,000) = 400,000; C2 = 400,000 - 200,000 = 200,000;
    // D1 = 200,000 x 1/5 = 40,000; D2 = 0; C3 = 160,000. To reverse = T1 + T2 + D1 + D2 =
    // 20,000 + 30,000 + 40,000 = 90,000 each head.
    let none = month_value(&january_with(&[]), january(), exclusive_marks());
    assert_eq!(none.steps.c1, each(400_000));
    assert_eq!(none.steps.c2, each(200_000));
    assert_eq!(none.steps.d1, each(40_000));
    assert_eq!(none.steps.c3, each(160_000));
    assert_eq!(none.steps.reversal, each(40_000));
    assert_eq!(none.to_reverse, each(90_000));
    assert_eq!(none.still_to_enter, each(90_000));
    assert!(none.notes.contains(&Rule42Note::ExclusiveCreditReversed));
    // A journal of 90,000 each is all of it: nothing left, nothing above.
    let full = month_value(&january_with(&[90_000]), january(), exclusive_marks());
    assert_eq!(full.entered, each(90_000));
    assert_eq!(full.still_to_enter, Gstr3bTaxAmounts::default());
    assert_eq!(full.entered_over, Gstr3bTaxAmounts::default());
    // A journal of D1 + D2 alone, 40,000 each, leaves T1 + T2, 50,000 each.
    let part = month_value(&january_with(&[40_000]), january(), exclusive_marks());
    assert_eq!(part.still_to_enter, each(50_000));
    assert_eq!(part.entered_over, Gstr3bTaxAmounts::default());
    // 100,000 each is 10,000 above.
    let over = month_value(&january_with(&[100_000]), january(), exclusive_marks());
    assert_eq!(over.entered_over, each(10_000));
}

#[test]
fn a_year_where_t1_and_t2_were_reversed_in_full_has_nothing_more_either_way() {
    // derived: the year is January alone: T1 + T2 = 50,000, final D1 + D2 = 40,000. Journals of
    // 90,000 each are 50,000 against T1 + T2 and 40,000 against the final figure: nothing more
    // to reverse, nothing to claim again.
    let books = january_with(&[90_000]);
    let y = year_value(&books, &[(january(), exclusive_marks())]);
    assert_eq!(y.exclusive_credit, each(50_000));
    assert_eq!(y.exclusive_left, Gstr3bTaxAmounts::default());
    assert_eq!(y.annual.monthly_reversals, each(40_000));
    assert_eq!(y.annual.final_credit.reversal, each(40_000));
    assert_eq!(y.annual.additional_reversal, Gstr3bTaxAmounts::default());
    assert_eq!(y.annual.credit_to_reclaim, Gstr3bTaxAmounts::default());
    assert_eq!(y.annual.interest_from, None);
    assert_eq!(y.reversed_in_months, each(90_000));
}

#[test]
fn a_year_where_t1_and_t2_were_not_reversed_names_them_apart_from_the_extra() {
    // No journal: T1 + T2 of 50,000 are not yet reversed, and the whole final 40,000 is more to
    // reverse under rule 42(2)(a).
    let none = year_value(&january_with(&[]), &[(january(), exclusive_marks())]);
    assert_eq!(none.exclusive_left, each(50_000));
    assert_eq!(none.annual.monthly_reversals, Gstr3bTaxAmounts::default());
    assert_eq!(none.annual.additional_reversal, each(40_000));
    // Journals of D1 + D2 alone, 40,000 each, are all taken against T1 + T2 (50,000): 10,000 of
    // T1 + T2 is still not reversed, and the extra is still 40,000.
    let old_way = year_value(&january_with(&[40_000]), &[(january(), exclusive_marks())]);
    assert_eq!(old_way.exclusive_left, each(10_000));
    assert_eq!(old_way.annual.additional_reversal, each(40_000));
    assert_eq!(
        old_way.annual.credit_to_reclaim,
        Gstr3bTaxAmounts::default()
    );
}

#[test]
fn a_year_not_over_is_so_far_and_has_nothing_to_enter() {
    // On 15 Feb 2026 the year 2025-26 has not ended. The figures are the same, but the year says
    // so and counts no entry after the year.
    let mut vouchers = january_vouchers();
    vouchers.push(journal(
        10,
        date!(2026 - 01 - 31),
        "reversal",
        "rule42_monthly",
        30_000,
    ));
    let books = books_with(vouchers);
    let y = year_value_on(&books, &[(january(), marks())], date!(2026 - 02 - 15));
    assert!(y.in_progress);
    assert!(y.notes.contains(&Rule42Note::YearNotOver));
    assert_eq!(y.annual.additional_reversal, each(20_000));
    assert_eq!(y.additional_left, Gstr3bTaxAmounts::default());
    assert_eq!(y.reclaim_left, Gstr3bTaxAmounts::default());
    // On the last day of the year it is still not over; the day after it is.
    let last = year_value_on(&books, &[(january(), marks())], date!(2026 - 03 - 31));
    assert!(last.in_progress);
    let over = year_value_on(&books, &[(january(), marks())], date!(2026 - 04 - 01));
    assert!(!over.in_progress);
    assert!(!over.notes.contains(&Rule42Note::YearNotOver));
    assert_eq!(over.additional_left, each(20_000));
}

#[test]
fn periods_before_the_registration_are_left_out_and_named() {
    // Registered from 1 Oct 2025: April to September 2025 end before it and are left out; the
    // other six months are worked, and January's figures are as before.
    let mut books = january_with(&[30_000]);
    books.company.registrations[0].effective_from = date!(2025 - 10 - 01);
    let y = year_value(&books, &[(january(), marks())]);
    assert_eq!(y.rows.len(), 6);
    assert_eq!(y.left_out.len(), 6);
    assert_eq!(
        y.left_out.first().map(|p| p.from()),
        Some(date!(2025 - 04 - 01))
    );
    assert_eq!(
        y.left_out.last().map(|p| p.to()),
        Some(date!(2025 - 09 - 30))
    );
    assert!(y.notes.contains(&Rule42Note::PeriodsLeftOut));
    assert_eq!(y.annual.additional_reversal, each(20_000));
}

#[test]
fn periods_before_the_books_begin_are_left_out_too() {
    let mut books = january_with(&[30_000]);
    books.company.books_begin = date!(2025 - 12 - 01);
    books.company.registrations[0].effective_from = date!(2025 - 04 - 01);
    let y = year_value(&books, &[(january(), marks())]);
    assert_eq!(y.left_out.len(), 8);
    assert_eq!(y.rows.len(), 4);
    assert!(y.notes.contains(&Rule42Note::PeriodsLeftOut));
}

#[test]
fn a_year_row_adds_the_heads_in_the_engine() {
    // January: T = 540,000 each of two heads less nothing = 1,080,000 in all; the journal of
    // 30,000 each is 60,000 in all.
    let y = year_value(&january_with(&[30_000]), &[(january(), marks())]);
    let january_row = y.rows.iter().find(|r| r.period == january()).unwrap();
    assert_eq!(january_row.total_sum, Paise::new(1_080_000));
    assert_eq!(january_row.entered_sum, Paise::new(60_000));
}
