//! S93 tests: input credit reversed and reclaimed by a journal, in GSTR-3B tables 4(B)(2),
//! 4(A)(5) and 4(D)(1) (`itc_adjustment`, `build_gstr3b`). Not built or run when written.
//!
//! Provenance: `derived`, by hand.
//! * CBIC Circular 170/02/2022-GST para 4.3 C (read 2026-12-20, gstcouncil.gov.in): credit
//!   reversed that "can be reclaimed in future subject to fulfilment of specific conditions", such
//!   as under section 16(2)(b) or 16(2)(c), is reported in Table 4(B)(2); it "may be reclaimed in
//!   Table 4(A)(5)" and "all such reclaimed ITC shall also be shown in Table 4(D)(1)". Para 4.3 D:
//!   4(C) is 4(A) less 4(B).
//! * The purchases: 50,000.00 of 18% in January 2026 carries 4,500.00 CGST and 4,500.00 SGST
//!   (50,000.00 x 9%), 60,000.00 in February carries 5,400.00 each. In paise: 450,000 and
//!   540,000.
//! * The journals: a reversal of 1,000.00 CGST and 1,000.00 SGST dated 20 January 2026 and a
//!   reclaim of 400.00 each dated 10 February 2026 (the supplier has paid the tax by then).
//! * January: 4(A)(5) = 450,000 each, 4(B)(2) = 100,000 each, 4(C) = 450,000 - 100,000 = 350,000.
//!   February: 4(A)(5) = 540,000 + 40,000 reclaimed = 580,000 each, 4(D)(1) = 40,000 each,
//!   4(B)(2) nil, 4(C) = 580,000.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, ItcTable4, build_gstr3b};
use ledgerly_gst::itc_adjustment::{
    ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY, adjustments, first_over_reclaim, room_at,
};
use ledgerly_gst::pack::{RulePack, load_pack};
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

fn march() -> Period {
    month(date!(2026 - 03 - 01), date!(2026 - 03 - 31))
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
    m.ledgers.insert(EXPENSE, plain_ledger(EXPENSE));
    m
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

fn table(books: &Books, p: Period) -> Outcome<ItcTable4> {
    match build_gstr3b(books, &gstin(), p, &pack(), None).unwrap() {
        Outcome::Value(w) => w.itc_table_4,
        Outcome::Unsupported(u) => panic!("no working: {u:?}"),
    }
}

fn row(books: &Books, p: Period) -> ItcTable4 {
    match table(books, p) {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("table 4 not worked out: {u:?}"),
    }
}

/// January and February purchases, a reversal in January and a part reclaim in February.
fn reversed_then_part_reclaimed() -> Books {
    books_with(vec![
        purchase(1, date!(2026 - 01 - 15), 5_000_000),
        purchase(2, date!(2026 - 02 - 12), 6_000_000),
        journal(
            10,
            date!(2026 - 01 - 20),
            "reversal",
            "supplier_unpaid",
            100_000,
        ),
        journal(
            11,
            date!(2026 - 02 - 10),
            "reclaim",
            "supplier_unpaid",
            40_000,
        ),
    ])
}

#[test]
fn a_reversal_and_a_later_part_reclaim_fill_each_return_row_by_row() {
    let books = reversed_then_part_reclaimed();
    let jan = row(&books, january());
    assert_eq!(jan.all_other, each(450_000));
    assert_eq!(jan.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(jan.reversed_other, each(100_000));
    assert_eq!(jan.reclaimed, Gstr3bTaxAmounts::default());
    assert_eq!(jan.net_before_4b2, each(350_000));
    let feb = row(&books, february());
    assert_eq!(feb.all_other, each(540_000));
    assert_eq!(feb.reversed_other, Gstr3bTaxAmounts::default());
    assert_eq!(feb.reclaimed, each(40_000));
    assert_eq!(feb.net_before_4b2, each(580_000));
    let mar = row(&books, march());
    assert_eq!(mar.reversed_other, Gstr3bTaxAmounts::default());
    assert_eq!(mar.reclaimed, Gstr3bTaxAmounts::default());
    assert_eq!(mar.net_before_4b2, Gstr3bTaxAmounts::default());
}

#[test]
fn books_with_no_adjustment_give_the_return_they_gave_before() {
    // provenance: derived — no journal is marked, so 4(C) is 4(A) less 4(B)(1): 450,000 each.
    let books = books_with(vec![purchase(1, date!(2026 - 01 - 15), 5_000_000)]);
    let t = row(&books, january());
    assert_eq!(t.reversed_other, Gstr3bTaxAmounts::default());
    assert_eq!(t.reclaimed, Gstr3bTaxAmounts::default());
    assert_eq!(t.net_before_4b2, each(450_000));
}

#[test]
fn a_reclaim_above_the_balance_makes_the_return_unsupported_naming_the_voucher() {
    // provenance: derived — 1,000.00 reversed, 400.00 reclaimed on 10 Feb, then 700.00 on 15 Feb:
    // 1,100.00 reclaimed against 1,000.00 reversed, 100.00 over per head.
    let mut vouchers = vec![
        purchase(1, date!(2026 - 01 - 15), 5_000_000),
        purchase(2, date!(2026 - 02 - 12), 6_000_000),
        journal(
            10,
            date!(2026 - 01 - 20),
            "reversal",
            "not_received",
            100_000,
        ),
        journal(11, date!(2026 - 02 - 10), "reclaim", "not_received", 40_000),
    ];
    vouchers.push(journal(
        12,
        date!(2026 - 02 - 15),
        "reclaim",
        "not_received",
        70_000,
    ));
    let books = books_with(vouchers);
    match table(&books, february()) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher 12"), "{u:?}"),
        Outcome::Value(t) => panic!("a return was given: {t:?}"),
    }
    // January is before both reclaims: it is still worked out.
    assert_eq!(row(&books, january()).reversed_other, each(100_000));
    let records = match adjustments(&books).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let (id, _, left) = first_over_reclaim(&records, date!(2026 - 02 - 28))
        .unwrap()
        .unwrap();
    assert_eq!(id, VoucherId(12));
    // 100,000 - 40,000 left before the second reclaim.
    assert_eq!(left, each(60_000));
}

#[test]
fn the_room_is_the_reversals_less_the_reclaims_up_to_the_date() {
    let books = reversed_then_part_reclaimed();
    let records = match adjustments(&books).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    // 19 Jan: nothing reversed yet.
    assert_eq!(
        room_at(&records, date!(2026 - 01 - 19), None).unwrap(),
        Gstr3bTaxAmounts::default()
    );
    // 5 Feb: 100,000 reversed, none reclaimed.
    assert_eq!(
        room_at(&records, date!(2026 - 02 - 05), None).unwrap(),
        each(100_000)
    );
    // 10 Feb: 100,000 - 40,000.
    assert_eq!(
        room_at(&records, date!(2026 - 02 - 10), None).unwrap(),
        each(60_000)
    );
    // Altering the reclaim leaves it out: 100,000 again.
    assert_eq!(
        room_at(&records, date!(2026 - 02 - 10), Some(VoucherId(11))).unwrap(),
        each(100_000)
    );
}

#[test]
fn a_reversal_deleted_after_its_reclaim_makes_the_return_unsupported() {
    // provenance: derived — with the reversal gone, the 400.00 reclaim has nothing to reclaim.
    let books = books_with(vec![
        purchase(2, date!(2026 - 02 - 12), 6_000_000),
        journal(
            11,
            date!(2026 - 02 - 10),
            "reclaim",
            "supplier_unpaid",
            40_000,
        ),
    ]);
    match table(&books, february()) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher 11"), "{u:?}"),
        Outcome::Value(t) => panic!("a return was given: {t:?}"),
    }
}

#[test]
fn a_cancelled_journal_is_not_an_adjustment() {
    let mut cancelled = journal(10, date!(2026 - 01 - 20), "reversal", "other", 100_000);
    cancelled.status = VoucherStatus::Cancelled;
    let books = books_with(vec![
        purchase(1, date!(2026 - 01 - 15), 5_000_000),
        cancelled,
    ]);
    assert_eq!(
        row(&books, january()).reversed_other,
        Gstr3bTaxAmounts::default()
    );
}

#[test]
fn a_reversal_on_the_wrong_side_of_the_tax_ledgers_is_unsupported() {
    // provenance: derived — a reversal takes credit out of the books, so the tax ledgers are
    // credited; this one debits them, which would be a negative reversal.
    let mut wrong = journal(10, date!(2026 - 01 - 20), "reclaim", "other", 100_000);
    wrong
        .rare
        .extra
        .insert(ITC_ADJUSTMENT_KEY.to_owned(), "reversal".to_owned());
    let books = books_with(vec![purchase(1, date!(2026 - 01 - 15), 5_000_000), wrong]);
    match table(&books, january()) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher 10"), "{u:?}"),
        Outcome::Value(t) => panic!("a return was given: {t:?}"),
    }
}

#[test]
fn a_reversal_above_the_credit_of_the_return_is_unsupported() {
    // 4,500.00 of credit per head, 5,000.00 reversed: 4(C) would be negative, which no page read
    // says how to file.
    let books = books_with(vec![
        purchase(1, date!(2026 - 01 - 15), 5_000_000),
        journal(10, date!(2026 - 01 - 20), "reversal", "other", 500_000),
    ]);
    assert!(matches!(table(&books, january()), Outcome::Unsupported(_)));
}
