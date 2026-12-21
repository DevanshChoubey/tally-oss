//! Round s110: the last day to take input tax credit (CGST Act s.16(4)) and what is past it in
//! GSTR-3B table 4(D)(2).
//!
//! Provenance: derived by hand in each test. s.16(4): credit "after the thirtieth day of November
//! following the end of financial year to which such invoice or debit note pertains or furnishing
//! of the relevant annual return, whichever is earlier" is not available; s.16(5): the documents
//! of 2017-18 to 2020-21 "upto the thirtieth day of November, 2021" (text in Circular 237/31/2024,
//! <https://cbic-gst.gov.in/pdf/circular-237-31-2024-GST.pdf>, read 2026-12-21). The credit is
//! taken by the return "filed/ furnished upto 30th November" (Ministry of Finance, 4 October 2022,
//! <https://gstcouncil.gov.in/sites/default/files/2024-02/pib1865179.pdf>, read 2026-12-21). A
//! GSTR-3B is due on the 20th of the next month, or the 22nd or 24th for a quarterly filer
//! (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, FAQ 4, read 2026-12-21). Circular
//! 170/02/2022-GST para 4.3 F: credit barred by s.16(4) goes in 4(D)(2). Tax is 18 percent within
//! Karnataka, 9 percent a head.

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
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, Gstr3bWorking, ItcTable4, build_gstr3b_with_facts};
use ledgerly_gst::itc_conditions::{ReturnCycle, credit_note_time_limit};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::return_facts::{
    CreditTiming, ReturnFacts, annual_return_fault, credit_timing, last_credit_day,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, GstClassification,
    GstRegistration, Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, Taxability, Voucher,
    VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const KARNATAKA: u8 = 29;
const PURCHASE_TYPE: VoucherTypeId = VoucherTypeId(2);
const DEBIT_NOTE_TYPE: VoucherTypeId = VoucherTypeId(5);
const SUPPLIER_KA: LedgerId = LedgerId(12);
const PURCHASE18: LedgerId = LedgerId(22);

/// An invoice of financial year 2025-26: its last day is 30 November 2026.
const MARCH: Date = date!(2026 - 03 - 10);

/// The three blocked categories of the fixture (motor vehicles 8703, aircraft 8802, food 9963),
/// which a working with a purchase reads.
const BLOCKED_ENTRIES: &str = "[[entry]]\nid = \"itc.blocked.motor_vehicles\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(a)\"\n\
     [entry.params]\nsection = \"17(5)(a)\"\nhsn_prefixes = \"8703\"\n\
     [[entry]]\nid = \"itc.blocked.vessels_aircraft\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(aa)\"\n\
     [entry.params]\nsection = \"17(5)(aa)\"\nhsn_prefixes = \"8802\"\n\
     [[entry]]\nid = \"itc.blocked.food_beverages\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(b)\"\n\
     [entry.params]\nsection = \"17(5)(b)\"\nhsn_prefixes = \"9963\"\n";

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin() -> Gstin {
    // Fictional GSTIN from ledgerly-core's test vectors (Karnataka).
    Gstin::parse("29ABCDE1234F1ZW").unwrap()
}

/// The 18 percent slab and the three blocked categories a working with a purchase reads.
fn pack() -> RulePack {
    let text = "version = \"fixture-s110\"\n\
        [[entry]]\nid = \"slab.eighteen\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"18\"\ncgst_percent = \"9\"\nsgst_percent = \"9\"\n";
    load_pack(&format!("{text}{BLOCKED_ENTRIES}")).unwrap()
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Co".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(KARNATAKA),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(),
            state: state(KARNATAKA),
            effective_from: date!(2017 - 07 - 01),
            composition: false,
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

fn ledger(
    id: LedgerId,
    party: Option<(RegistrationType, Option<u8>)>,
    gst: Option<GstClassification>,
) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Ledger {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: party.map(|(registration, st)| PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: st.map(state),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
        }),
        bank: None,
        tax: None,
        gst,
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

fn group_one() -> Group {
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
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    m.groups.insert(GroupId(1), group_one());
    for (id, name, base) in [
        (PURCHASE_TYPE, "Purchase", BaseVoucherKind::Purchase),
        (DEBIT_NOTE_TYPE, "Debit Note", BaseVoucherKind::DebitNote),
    ] {
        m.voucher_types.insert(id, voucher_type(id, name, base));
    }
    let supplier = (RegistrationType::Regular, Some(KARNATAKA));
    m.ledgers
        .insert(SUPPLIER_KA, ledger(SUPPLIER_KA, Some(supplier), None));
    let class = GstClassification {
        hsn: Some(Hsn::parse("482010").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::new(18, 0))),
        nature: None,
        reverse_charge: false,
    };
    m.ledgers
        .insert(PURCHASE18, ledger(PURCHASE18, None, Some(class)));
    m
}

fn voucher(id: u64, type_id: VoucherTypeId, mode: VoucherMode, on: Date) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(id.to_string().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode,
        party: None,
        place_of_supply: Some(state(KARNATAKA)),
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

fn books_with(vouchers: Vec<Voucher>) -> Books {
    Books {
        company: company(),
        masters: masters(),
        vouchers: vouchers.into_iter().map(|v| (v.id, v)).collect(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

fn amounts(integrated: i64, central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(integrated),
        central: Paise::new(central),
        state_ut: Paise::new(state_ut),
        cess: Paise::ZERO,
    }
}

/// A purchase entered on `on` on the supplier's invoice `B-<id>` of `invoice`.
fn bill(id: u64, on: Date, invoice: Option<Date>, paise: i64) -> Voucher {
    Voucher {
        party: Some(SUPPLIER_KA),
        reference: Some(format!("B-{id}").into()),
        reference_date: invoice,
        ledger_lines: vec![line(PURCHASE18, paise, false)].into(),
        ..voucher(id, PURCHASE_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

/// Monthly returns, the annual return of 2025-26 furnished on `annual`, and the GSTR-3B of the
/// month from `filed.0` filed on `filed.1`.
fn facts(annual: Option<Date>, filed: Option<(Date, Date)>) -> ReturnFacts {
    ReturnFacts {
        cycle: Some(ReturnCycle::Monthly),
        annual_returns: annual.map(|d| (2025, d)).into_iter().collect(),
        gstr3b_filed: filed.into_iter().collect(),
        pays_as_operator: None,
    }
}

fn month(from: Date, to: Date) -> Period {
    Period::new(from, to).unwrap()
}

fn november() -> Period {
    month(date!(2026 - 11 - 01), date!(2026 - 11 - 30))
}

fn october() -> Period {
    month(date!(2026 - 10 - 01), date!(2026 - 10 - 31))
}

fn working(books: &Books, period: Period, facts: &ReturnFacts) -> Outcome<Gstr3bWorking> {
    build_gstr3b_with_facts(books, &gstin(), period, &pack(), None, facts).unwrap()
}

fn table_4(books: &Books, period: Period, facts: &ReturnFacts) -> ItcTable4 {
    match working(books, period, facts) {
        Outcome::Value(w) => match w.itc_table_4 {
            Outcome::Value(t) => t,
            Outcome::Unsupported(u) => panic!("table 4 is Unsupported: {u:?}"),
        },
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn refused<T>(outcome: Outcome<T>) -> String {
    match outcome {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(_) => panic!("expected Unsupported"),
    }
}

// ---- the last day --------------------------------------------------------------------------------

#[test]
fn the_last_day_is_30_november_or_the_annual_return_whichever_is_earlier() {
    // derived: the invoice of 10 March 2026 is of 2025-26, so 30 November 2026. An annual return
    // of 10 November ends it that day; one of 5 December comes later and changes nothing; one of
    // another year (2026-27) is not the relevant one. The 31 March 2021 invoice is of 2020-21,
    // the last year of s.16(5): 30 November 2021.
    let day = |document, facts: &ReturnFacts| last_credit_day(document, november(), facts);
    let end = date!(2026 - 11 - 30);
    let ten = date!(2026 - 11 - 10);
    assert_eq!(day(MARCH, &facts(None, None)), Outcome::Value(end));
    assert_eq!(day(MARCH, &facts(Some(ten), None)), Outcome::Value(ten));
    assert_eq!(
        day(MARCH, &facts(Some(date!(2026 - 12 - 05)), None)),
        Outcome::Value(end)
    );
    let other_year = ReturnFacts {
        annual_returns: BTreeMap::from([(2026, ten)]),
        ..ReturnFacts::default()
    };
    assert_eq!(day(MARCH, &other_year), Outcome::Value(end));
    assert_eq!(
        day(date!(2021 - 03 - 31), &facts(None, None)),
        Outcome::Value(date!(2021 - 11 - 30))
    );
}

#[test]
fn a_credit_note_is_limited_by_the_annual_return_too() {
    // derived: s.34(2) has the same two ends. A supply of 10 March 2026 and a note of 15 November
    // 2026: 30 November with no annual return, 10 November with one furnished that day.
    let supply = MARCH;
    let note = date!(2026 - 11 - 15);
    let ten = date!(2026 - 11 - 10);
    assert_eq!(
        credit_note_time_limit(supply, note, None),
        Outcome::Value(date!(2026 - 11 - 30))
    );
    assert_eq!(
        credit_note_time_limit(supply, note, Some(ten)),
        Outcome::Value(ten)
    );
}

#[test]
fn an_annual_return_is_recorded_only_for_a_day_it_can_have_been_furnished() {
    // derived: the return of 2025-26 covers the year to 31 March 2026 (s.44), so 1 April 2026 is
    // the first day it can be furnished; it cannot be furnished in the future; and GST began in
    // 2017-18.
    let year = FinancialYear::april(2025).unwrap();
    let today = date!(2026 - 12 - 21);
    assert!(annual_return_fault(year, date!(2026 - 03 - 31), today).is_some());
    assert_eq!(
        annual_return_fault(year, date!(2026 - 04 - 01), today),
        None
    );
    assert_eq!(annual_return_fault(year, today, today), None);
    assert!(annual_return_fault(year, date!(2026 - 12 - 22), today).is_some());
    let before_gst = FinancialYear::april(2016).unwrap();
    assert!(annual_return_fault(before_gst, date!(2018 - 01 - 01), today).is_some());
}

// ---- in time or late -----------------------------------------------------------------------------

#[test]
fn the_october_return_is_in_time_and_the_november_return_is_late() {
    // derived, monthly returns, last day 30 November 2026: a purchase entered on 31 October is in
    // the October return, due 20 November (24 November at the latest): in time. One entered on
    // 1 November is in the November return, which is furnished in December: late. One entered on
    // 1 December is after the last day itself: late.
    let f = facts(None, None);
    let at = |booked| credit_timing(MARCH, booked, &f);
    assert_eq!(
        at(date!(2026 - 10 - 31)),
        Outcome::Value(CreditTiming::InTime)
    );
    assert_eq!(
        at(date!(2026 - 11 - 01)),
        Outcome::Value(CreditTiming::Late)
    );
    assert_eq!(
        at(date!(2026 - 12 - 01)),
        Outcome::Value(CreditTiming::Late)
    );
}

#[test]
fn the_day_the_return_was_filed_decides() {
    // derived: annual return furnished on 10 November 2026, purchase entered on 15 October. The
    // October return can be furnished before or after 10 November, so with no filing day the
    // answer is refused. Filed on 10 November it is on the last day: in time. On 11 November:
    // late. Without the annual return, an October return filed late, on 2 December, is late.
    let october_from = date!(2026 - 10 - 01);
    let booked = date!(2026 - 10 - 15);
    let ten = date!(2026 - 11 - 10);
    let with = |annual, filed: Option<Date>| {
        credit_timing(
            MARCH,
            booked,
            &facts(annual, filed.map(|d| (october_from, d))),
        )
    };
    let why = refused(with(Some(ten), None));
    assert!(why.contains("2026-11-10"), "{why}");
    assert!(why.contains("mark that GSTR-3B as filed"), "{why}");
    assert_eq!(
        with(Some(ten), Some(ten)),
        Outcome::Value(CreditTiming::InTime)
    );
    assert_eq!(
        with(Some(ten), Some(date!(2026 - 11 - 11))),
        Outcome::Value(CreditTiming::Late)
    );
    assert_eq!(
        with(None, Some(date!(2026 - 12 - 02))),
        Outcome::Value(CreditTiming::Late)
    );
}

#[test]
fn without_a_filing_frequency_the_two_must_agree() {
    // derived: entered on 15 October 2026, the monthly return is October's (in time) and the
    // quarterly one is October to December's, furnished in January (late): refused, asking for the
    // frequency. Entered on 15 September, the quarter ends on 30 September and is due by 24
    // October: in time either way. Entered on 1 November: late either way.
    let none = ReturnFacts::default();
    let why = refused(credit_timing(MARCH, date!(2026 - 10 - 15), &none));
    assert!(why.contains("filing frequency"), "{why}");
    assert_eq!(
        credit_timing(MARCH, date!(2026 - 09 - 15), &none),
        Outcome::Value(CreditTiming::InTime)
    );
    assert_eq!(
        credit_timing(MARCH, date!(2026 - 11 - 01), &none),
        Outcome::Value(CreditTiming::Late)
    );
}

// ---- GSTR-3B -------------------------------------------------------------------------------------

#[test]
fn late_credit_is_in_4d2_and_nowhere_else() {
    // derived: entered on 5 November 2026: bill 1 of 100,000 paise dated 10 March 2026 (late;
    // CGST = SGST = 9,000) and bill 2 of 300,000 dated 3 November 2026 (27,000 each). 4(A)(5) is
    // bill 2 alone, 4(B)(1) nil, 4(D)(2) bill 1.
    let on = date!(2026 - 11 - 05);
    let b = books_with(vec![
        bill(1, on, Some(MARCH), 100_000),
        bill(2, on, Some(date!(2026 - 11 - 03)), 300_000),
    ]);
    let t = table_4(&b, november(), &facts(None, None));
    assert_eq!(t.all_other, amounts(0, 27_000, 27_000));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.net_before_4b2, amounts(0, 27_000, 27_000));
    assert_eq!(t.ineligible_other, amounts(0, 9_000, 9_000));
}

#[test]
fn the_same_bill_a_month_earlier_is_claimed() {
    // derived: bill 1 entered on 31 October 2026 is in the October return, in time: 9,000 a head
    // in 4(A)(5) and nothing in 4(D)(2).
    let b = books_with(vec![bill(1, date!(2026 - 10 - 31), Some(MARCH), 100_000)]);
    let t = table_4(&b, october(), &facts(None, None));
    assert_eq!(t.all_other, amounts(0, 9_000, 9_000));
    assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
}

#[test]
fn a_bill_the_dates_do_not_settle_is_refused_by_name() {
    // derived: the annual return of 10 November 2026 falls between the end of October and the day
    // its return is due, so bill 1 is refused, naming voucher 1. Marked filed on 9 November the
    // credit is in time (9,000 a head); filed on 20 November it is late.
    let b = books_with(vec![bill(1, date!(2026 - 10 - 15), Some(MARCH), 100_000)]);
    let annual = Some(date!(2026 - 11 - 10));
    let why = refused(working(&b, october(), &facts(annual, None)));
    assert!(why.contains("voucher 1"), "{why}");
    let filed = |on| facts(annual, Some((date!(2026 - 10 - 01), on)));
    let t = table_4(&b, october(), &filed(date!(2026 - 11 - 09)));
    assert_eq!(t.all_other, amounts(0, 9_000, 9_000));
    let t = table_4(&b, october(), &filed(date!(2026 - 11 - 20)));
    assert_eq!(t.all_other, Gstr3bTaxAmounts::default());
    assert_eq!(t.ineligible_other, amounts(0, 9_000, 9_000));
}

#[test]
fn a_bill_with_no_invoice_date_is_counted_as_before() {
    // derived: nothing in the books says which year the invoice is of, and the working has always
    // counted such a purchase by the day it is entered: 9,000 a head in 4(A)(5).
    let b = books_with(vec![bill(1, date!(2026 - 11 - 05), None, 100_000)]);
    let t = table_4(&b, november(), &facts(None, None));
    assert_eq!(t.all_other, amounts(0, 9_000, 9_000));
    assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
}

#[test]
fn a_debit_note_on_a_late_bill_is_refused_by_name() {
    // derived: bill 1 is in 4(D)(2); no source read says how a return of its goods nets there, so
    // debit note 2 is refused, naming itself and the section.
    let mut note = voucher(
        2,
        DEBIT_NOTE_TYPE,
        VoucherMode::AccountingInvoice,
        date!(2026 - 11 - 25),
    );
    note.party = Some(SUPPLIER_KA);
    note.reference = Some("B-1".into());
    note.ledger_lines = vec![line(PURCHASE18, 40_000, true)].into();
    let b = books_with(vec![
        bill(1, date!(2026 - 11 - 05), Some(MARCH), 100_000),
        note,
    ]);
    let why = refused(working(&b, november(), &facts(None, None)));
    assert!(why.contains("voucher 2"), "{why}");
    assert!(why.contains("s.16(4)"), "{why}");
}
