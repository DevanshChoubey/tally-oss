//! S110: several natures of payment in one voucher, and TDS on an item (purchase) invoice.
//!
//! Provenance: `derived`, by hand in each test from the rules `ledgerly-tds/src/pack.rs` cites
//! (read on incometaxindia.gov.in, 2026-11-29 and 30). For 2025-26 (Income-tax Act 1961): s.194C,
//! a firm at 2%, above Rs 30,000 for one sum or Rs 1,00,000 for the year; s.194J(1)(a)
//! professional fees 10% and (b) technical fees 2%, each above its own Rs 50,000 for the year;
//! s.194Q 0.1% of what the year's purchases exceed Rs 50 lakh by. From 1-4-2026 (Income-tax Act
//! 2025) Table Sl. 6(iii) gives professional and technical fees one limit of Rs 50,000. Figures
//! are in rupees. Shah Builders is a firm with a PAN.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::reports::RowNature;
use ledgerly_api::tds::rules::{DeductionStatus, TdsNature};
use ledgerly_api::tds::voucher::{
    ADVANCE_TDS_KEY, AdvanceTds, TDS_WORKING_KEY, stored_tds_workings,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Date, Decimal, LedgerId, Outcome, Qty, Rate, SignedAmount, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, InventoryLine, ReservedGroup,
    Voucher,
};
use s25_tds_fixture::*;
use time::macros::date;

const TECHNICAL: LedgerId = LedgerId(22);

/// The fixture's company with a third expense ledger, of technical fees.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let made = api.execute(Command::CreateLedger(ledger(
        TECHNICAL,
        "Technical Fees",
        ReservedGroup::IndirectExpenses,
    )));
    assert!(matches!(made, Ok(Outcome::Value(_))), "{made:?}");
    role(&mut api, TECHNICAL, TdsNature::TechnicalFees);
    (dir, api)
}

fn role(api: &mut Api, ledger: LedgerId, nature: TdsNature) {
    assert_eq!(
        api.set_tds_ledger_role(ledger, Some(&TdsLedgerRole::Expense { nature }))
            .unwrap(),
        Outcome::Value(())
    );
}

/// A purchase voucher with ledger lines: each expense debited, the builder, its party, credited
/// with the sum.
fn bill(id: u64, on: Date, lines: &[(LedgerId, i64)]) -> Voucher {
    let total = lines.iter().map(|(_, r)| r).sum();
    let mut all: Vec<_> = lines
        .iter()
        .map(|(l, r)| line(*l, SignedAmount::dr(rs(*r))))
        .collect();
    all.push(line(BUILDER, SignedAmount::cr(rs(total))));
    let mut v = voucher(id, BaseVoucherKind::Purchase, on, all);
    v.party = Some(BUILDER);
    v
}

fn saved(api: &Api, v: Voucher) -> Voucher {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn refused(api: &Api, v: Voucher) -> String {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Value(v) => panic!("expected a refusal: {v:?}"),
        Outcome::Unsupported(u) => u.what,
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "compared with `amount_on`, which finds a line or none"
)]
fn cr(rupees: i64) -> Option<SignedAmount> {
    Some(SignedAmount::cr(rs(rupees)))
}

#[test]
fn each_nature_is_worked_and_credited_on_its_own() {
    // derived: contract 35,000 > 30,000: 2% = 700. Professional 60,000 > 50,000: 10% = 6,000.
    // The builder's 95,000 falls by 6,700 to 88,300.
    let (_dir, mut api) = file();
    let typed = bill(
        1,
        date!(2025 - 08 - 01),
        &[(CONTRACT, 35_000), (PROFESSIONAL, 60_000)],
    );
    let v = saved(&api, typed.clone());
    assert_eq!(amount_on(&v, TDS_CONTRACT), cr(700));
    assert_eq!(amount_on(&v, TDS_ANY), cr(6_000));
    assert_eq!(amount_on(&v, BUILDER), cr(88_300));
    let workings = stored_tds_workings(&v).unwrap().unwrap();
    let seen: Vec<_> = workings
        .iter()
        .map(|w| (w.nature, w.base, w.total_tax, w.duty_ledger))
        .collect();
    assert_eq!(
        seen,
        vec![
            (
                TdsNature::Contractor,
                rs(35_000),
                rs(700),
                Some(TDS_CONTRACT)
            ),
            (
                TdsNature::ProfessionalFees,
                rs(60_000),
                rs(6_000),
                Some(TDS_ANY)
            ),
        ]
    );

    // Applied twice it is the same voucher, and altered it opens as it was typed.
    assert_eq!(saved(&api, v.clone()), v);
    post(&mut api, v);
    assert_eq!(
        api.tax_at_source_alteration(VoucherId(1)).unwrap(),
        Outcome::Value(typed)
    );
}

#[test]
fn a_voucher_of_one_nature_is_stored_as_before() {
    // The stored text of one nature is the working itself, with no duty ledger in it, so files
    // read the same in both directions.
    let (_dir, api) = file();
    let v = saved(&api, bill(1, date!(2025 - 08 - 01), &[(CONTRACT, 35_000)]));
    let text = v.rare.extra.get(TDS_WORKING_KEY).unwrap();
    assert!(text.starts_with('{'), "{text}");
    assert!(!text.contains("duty_ledger"), "{text}");
}

#[test]
fn a_nature_within_its_limit_is_caught_up_though_the_other_was_deducted() {
    // derived: 1 Aug: contract 20,000 is within 30,000 and 1,00,000, nothing; professional 60,000
    // at 10% = 6,000. 1 Sep: contract 90,000 takes the year to 1,10,000 > 1,00,000, so 2% of
    // 90,000 = 1,800 and 2% of the first bill's 20,000 = 400, in all 2,200. The TDS line on the
    // first bill is the professional fees' alone.
    let (_dir, mut api) = file();
    let first = saved(
        &api,
        bill(
            1,
            date!(2025 - 08 - 01),
            &[(CONTRACT, 20_000), (PROFESSIONAL, 60_000)],
        ),
    );
    assert_eq!(amount_on(&first, TDS_CONTRACT), None);
    assert_eq!(amount_on(&first, TDS_ANY), cr(6_000));
    let statuses: Vec<_> = stored_tds_workings(&first)
        .unwrap()
        .unwrap()
        .iter()
        .map(|w| w.status)
        .collect();
    assert_eq!(
        statuses,
        vec![DeductionStatus::BelowThreshold, DeductionStatus::Deducted]
    );
    post(&mut api, first);
    let second = saved(&api, bill(2, date!(2025 - 09 - 01), &[(CONTRACT, 90_000)]));
    assert_eq!(amount_on(&second, TDS_CONTRACT), cr(2_200));
}

#[test]
fn natures_that_share_a_limit_are_refused_when_only_together_they_cross_it() {
    // derived: 2025 Act, Table Sl. 6(iii): 40,000 + 30,000 = 70,000 crosses the one limit of
    // 50,000 and neither does alone: whether they are added is not settled, as between two
    // vouchers. 60,000 and 55,000 each cross it: 10% = 6,000 and 2% = 1,100, on the one "any
    // nature" duty ledger 7,100.
    let (_dir, api) = file();
    let on = date!(2026 - 06 - 01);
    let what = refused(
        &api,
        bill(1, on, &[(PROFESSIONAL, 40_000), (TECHNICAL, 30_000)]),
    );
    assert!(what.contains("threshold shared"), "{what}");
    let v = saved(
        &api,
        bill(1, on, &[(PROFESSIONAL, 60_000), (TECHNICAL, 55_000)]),
    );
    assert_eq!(amount_on(&v, TDS_ANY), cr(7_100));
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one flow from the bill to the return, read top to bottom"
)]
fn one_duty_ledger_with_two_natures_is_paid_and_reported_nature_by_nature() {
    // derived: professional 60,000 at 10% = 6,000 and technical 55,000 at 2% = 1,100 are credited
    // together, 7,100, to the ledger for any nature. The outstandings, the payment and the return
    // tell them apart: two deductions, one debit of 7,100, two rows of Form 26Q with their
    // own provisions, both on the one challan.
    let (_dir, mut api) = file();
    let v = saved(
        &api,
        bill(
            1,
            date!(2025 - 08 - 01),
            &[(PROFESSIONAL, 60_000), (TECHNICAL, 55_000)],
        ),
    );
    assert_eq!(
        v.ledger_lines
            .iter()
            .filter(|l| l.ledger == TDS_ANY)
            .count(),
        1
    );
    post(&mut api, v);
    let Outcome::Value(o) = api
        .tds_outstandings(TaxKind::Tds, date!(2025 - 08 - 31))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        o.by_section,
        vec![
            ("194J(1)(a)".to_owned(), rs(6_000)),
            ("194J(1)(b)".to_owned(), rs(1_100)),
        ]
    );
    assert_eq!(o.total_pending, rs(7_100));

    let Outcome::Value(payment) = api
        .stat_payment_draft(
            TaxKind::Tds,
            date!(2025 - 08 - 01),
            date!(2025 - 08 - 31),
            &by_neft(BANK),
            date!(2025 - 09 - 05),
            VoucherId(2),
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        amount_on(&payment, TDS_ANY),
        Some(SignedAmount::dr(rs(7_100)))
    );
    post(&mut api, payment);
    api.set_challan(VoucherId(2), "0510308", "00123", date!(2025 - 09 - 05))
        .unwrap();
    assert_eq!(
        api.pending_deductions(TaxKind::Tds).unwrap(),
        Outcome::Value(Vec::new())
    );

    let Outcome::Value(r) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!()
    };
    assert_eq!(r.uncertain, Vec::<String>::new());
    let rows: Vec<_> = r
        .deductees
        .iter()
        .map(|d| (d.nature, d.amount, d.tax, d.challan.is_some()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                RowNature::Tds(TdsNature::ProfessionalFees),
                rs(60_000),
                rs(6_000),
                true
            ),
            (
                RowNature::Tds(TdsNature::TechnicalFees),
                rs(55_000),
                rs(1_100),
                true
            ),
        ]
    );
    assert_eq!(r.challans.len(), 1);
    assert_eq!(r.challans[0].amount, rs(7_100));
    assert_eq!(r.challans[0].deductions, 2);
}

#[test]
fn an_advance_covers_the_part_of_its_own_nature() {
    // derived: the advance of 50,000 for the contract was taxed 2% = 1,000 on 1 Aug. The bill of
    // 1 Sep, contract 50,000 and professional 60,000, is set against it for 50,000: the contract's
    // sum is covered whole, nothing more is due; professional 10% = 6,000 comes off the New
    // reference: 60,000 - 6,000 = 54,000, and the builder's 1,10,000 falls to 1,04,000.
    let (_dir, mut api) = file();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!()
    };
    let mut master = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    master.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let altered = api.execute(Command::AlterLedger(master));
    assert!(matches!(altered, Ok(Outcome::Value(_))), "{altered:?}");
    let reference = |kind, name: &str, amount| BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    };
    let mut paid = line(BUILDER, SignedAmount::dr(rs(50_000)));
    paid.bills = vec![reference(
        BillRefKind::Advance,
        "A1",
        SignedAmount::dr(rs(50_000)),
    )]
    .into();
    let mut advance = voucher(
        1,
        BaseVoucherKind::Payment,
        date!(2025 - 08 - 01),
        vec![paid, line(BANK, SignedAmount::cr(rs(50_000)))],
    );
    let details = AdvanceTds {
        nature: TdsNature::Contractor,
        includes_gst: false,
    };
    advance
        .rare
        .extra
        .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    let advance = saved(&api, advance);
    assert_eq!(amount_on(&advance, TDS_CONTRACT), cr(1_000));
    post(&mut api, advance);

    let mut v = bill(
        2,
        date!(2025 - 09 - 01),
        &[(CONTRACT, 50_000), (PROFESSIONAL, 60_000)],
    );
    v.ledger_lines[2].bills = vec![
        reference(BillRefKind::Against, "A1", SignedAmount::cr(rs(50_000))),
        reference(BillRefKind::New, "INV-2", SignedAmount::cr(rs(60_000))),
    ]
    .into();
    let v = saved(&api, v);
    assert_eq!(amount_on(&v, TDS_CONTRACT), None);
    assert_eq!(amount_on(&v, TDS_ANY), cr(6_000));
    assert_eq!(amount_on(&v, BUILDER), cr(104_000));
    assert_eq!(
        v.ledger_lines[2].bills[1].amount,
        SignedAmount::cr(rs(54_000))
    );
}

#[test]
fn several_natures_to_a_party_outside_india_are_refused() {
    let (_dir, mut api) = file();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!()
    };
    let mut master = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    master.party.as_mut().unwrap().address.country = "Singapore".to_owned();
    let altered = api.execute(Command::AlterLedger(master));
    assert!(matches!(altered, Ok(Outcome::Value(_))), "{altered:?}");
    let what = refused(
        &api,
        bill(
            1,
            date!(2025 - 08 - 01),
            &[(CONTRACT, 35_000), (PROFESSIONAL, 60_000)],
        ),
    );
    assert!(what.contains("outside India"), "{what}");
}

// ---- Item invoices ----

fn item(ledger: LedgerId, rupees: i64) -> InventoryLine {
    InventoryLine {
        item: StockItemId(1),
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::from(rupees)),
        discount_percent: None,
        amount: rs(rupees),
        ledger: Some(ledger),
        godowns: Vec::new(),
        refs: ledgerly_model::LineRefs::default(),
    }
}

/// The company as a buyer for 2025-26, its Professional Fees ledger used for goods.
fn buyer_file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = file();
    role(&mut api, PROFESSIONAL, TdsNature::PurchaseOfGoods);
    let mut details = deductor();
    details.buyer_years.insert(2025, true);
    api.set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap();
    (dir, api)
}

#[test]
fn a_purchase_of_goods_with_stock_items_is_deducted_on_before_gst() {
    // derived: s.194Q: goods 60,00,000 (two items of 40,00,000 and 20,00,000) and IGST 10,80,000:
    // 0.1% of 60,00,000 - 50,00,000 = 10,00,000 is 1,000. The seller's 70,80,000 falls to
    // 70,79,000.
    let (_dir, api) = buyer_file();
    let mut v = bill(
        1,
        date!(2025 - 08 - 01),
        &[(PROFESSIONAL, 6_000_000), (IGST, 1_080_000)],
    );
    v.inventory_lines = vec![item(PROFESSIONAL, 4_000_000), item(PROFESSIONAL, 2_000_000)].into();
    let v = saved(&api, v);
    assert_eq!(amount_on(&v, TDS_ANY), cr(1_000));
    assert_eq!(amount_on(&v, BUILDER), cr(7_079_000));
    let workings = stored_tds_workings(&v).unwrap().unwrap();
    assert_eq!(workings[0].base, rs(6_000_000));
    assert_eq!(v.inventory_lines.len(), 2);
}

#[test]
fn goods_and_a_contract_on_one_item_invoice_are_two_natures() {
    // derived: goods 60,00,000: 1,000 as above; contract 40,000 > 30,000: 2% = 800.
    let (_dir, api) = buyer_file();
    let mut v = bill(
        1,
        date!(2025 - 08 - 01),
        &[(PROFESSIONAL, 6_000_000), (CONTRACT, 40_000)],
    );
    v.inventory_lines = vec![item(PROFESSIONAL, 6_000_000)].into();
    let v = saved(&api, v);
    assert_eq!(amount_on(&v, TDS_ANY), cr(1_000));
    assert_eq!(amount_on(&v, TDS_CONTRACT), cr(800));
}

#[test]
fn item_invoices_whose_base_is_not_known_are_refused() {
    let (_dir, api) = buyer_file();
    let on = date!(2025 - 08 - 01);
    // Material shown apart from the contract, on a ledger with no nature of payment.
    let mut v = bill(1, on, &[(CONTRACT, 40_000), (BANK, 60_000)]);
    v.inventory_lines = vec![item(CONTRACT, 40_000), item(BANK, 60_000)].into();
    let what = refused(&api, v);
    assert!(what.contains("State Bank"), "{what}");
    // The items do not add up to the ledger line.
    let mut v = bill(1, on, &[(CONTRACT, 40_000)]);
    v.inventory_lines = vec![item(CONTRACT, 39_000)].into();
    let what = refused(&api, v);
    assert!(what.contains("Contract Charges"), "{what}");
    // A purchase return.
    let mut v = voucher(
        1,
        BaseVoucherKind::DebitNote,
        on,
        vec![
            line(BUILDER, SignedAmount::dr(rs(40_000))),
            line(CONTRACT, SignedAmount::cr(rs(40_000))),
        ],
    );
    v.inventory_lines = vec![item(CONTRACT, 40_000)].into();
    let what = refused(&api, v);
    assert!(what.contains("not a purchase"), "{what}");
}

#[test]
fn a_purchase_order_for_marked_goods_is_left_alone() {
    // An order credits nobody, so there is nothing to deduct on.
    let (_dir, api) = buyer_file();
    let mut v = voucher(
        1,
        BaseVoucherKind::PurchaseOrder,
        date!(2025 - 08 - 01),
        Vec::new(),
    );
    v.inventory_lines = vec![item(PROFESSIONAL, 6_000_000)].into();
    assert_eq!(saved(&api, v.clone()), v);
}
