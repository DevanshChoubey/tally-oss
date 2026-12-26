//! Round s111: whole quarters written by the engine, as they were given to Protean's File
//! Validation Utility, are written the same today.
//!
//! Provenance: `observed`. The files under `crates/ledgerly-tds/tests/fvu/` were written by these
//! tests and read by the utility, offline and with no challan (.csi) file, on 2026-12-26 (three
//! numbers it checks are changed in the kept ones); that folder's `README.md` has what it answered.
//! They are the
//! evidence for the layout, not a source of amounts: the tax is derived where each is tested
//! (`s25_tds_voucher`, `s110_tds_hunt`, `s111_rent_2025_26`, `s27_non_filer`). A test here that
//! fails means a file the utility has not read: with `LEDGERLY_FVU_OUT` set to a folder the files
//! are written there instead, to be given to the utility before they replace the kept ones.
//!
//! All data is invented.

#![allow(
    clippy::inconsistent_digit_grouping,
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs, and the \
              books of a whole quarter set up in one place"
)]

mod fvu_kept;
mod s25_tds_fixture;

use std::collections::BTreeMap;

use fvu_kept::{kept, numbers};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{
    DeductorDetails, GovernmentDetails, NatureCertificate, ReceiptCollection, StatementContact,
    TcsLedgerRole, TdsLedgerRole,
};
use ledgerly_api::tds::rules::{
    DeducteeType, DeductorOffice, LowerCertificate, NonResidentAnswers, PayeeAge, TdsNature,
};
use ledgerly_api::tds::statement::StatementOptions;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Date, Decimal, LedgerId, Outcome, Pan, Rate, SignedAmount};
use ledgerly_core::{StateCode, VoucherId};
use ledgerly_model::{Address, BaseVoucherKind, Company, ReservedGroup};
use ledgerly_tds::statement::GovernmentCategory;
use s25_tds_fixture::*;

/// A company that is a deductee, an individual, and a carrier whose declaration is held.
const FACTORY: LedgerId = LedgerId(12);
const PLUMBER: LedgerId = LedgerId(13);
const CARRIER: LedgerId = LedgerId(14);
const MACHINE_RENT: LedgerId = LedgerId(22);
const OFFICE_RENT: LedgerId = LedgerId(23);
const ROUND_OFF: LedgerId = LedgerId(24);
const SCRAP_BUYER_2: LedgerId = LedgerId(51);
const SCRAP_BUYER_NO_PAN: LedgerId = LedgerId(52);
const SCRAP_BUYER_DECLARED: LedgerId = LedgerId(53);

/// How the office deposits the tax.
#[derive(Clone, Copy, PartialEq)]
enum Deposit {
    /// A company, with a bank challan.
    Challan,
    /// A Central Government office, by book entry.
    BookEntry,
}

fn details(deposit: Deposit) -> DeductorDetails {
    let government = deposit == Deposit::BookEntry;
    DeductorDetails {
        tan: numbers().tan,
        office: if government {
            DeductorOffice::Government
        } else {
            DeductorOffice::Other
        },
        government_challan: government.then_some(false),
        government: if government {
            GovernmentDetails {
                category: Some(GovernmentCategory::Central),
                ministry: "46".to_owned(),
                pao_code: "PAO0012".to_owned(),
                ddo_code: "DDO0345".to_owned(),
                ain: numbers().ain,
                ..GovernmentDetails::default()
            }
        } else {
            GovernmentDetails::default()
        },
        statement: Box::new(StatementContact {
            branch: "Pune works".to_owned(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        seller_years: BTreeMap::from([(2023, false)]),
        ..deductor()
    }
}

fn done(r: Outcome<()>) {
    assert_eq!(r, Outcome::Value(()));
}

fn add(api: &mut Api, like: LedgerId, id: LedgerId, name: &str, pan: Option<&str>) {
    let mut ledger = api
        .books()
        .unwrap()
        .value()
        .unwrap()
        .masters
        .ledgers
        .get(&like)
        .unwrap()
        .clone();
    ledger.id = id;
    name.clone_into(&mut ledger.name);
    ledger.party.as_mut().unwrap().pan = pan.map(|p| Pan::parse(p).unwrap());
    let r = api.execute(Command::CreateLedger(ledger));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

fn deductee(kind: DeducteeType, certificates: Vec<NatureCertificate>) -> TdsLedgerRole {
    TdsLedgerRole::Deductee {
        deductee: kind,
        certificates,
        age: PayeeAge::NotRecorded,
        non_filer_years: BTreeMap::from([(2023, false), (2024, false)]),
        non_resident: NonResidentAnswers::default(),
    }
}

fn buyer(kind: DeducteeType, declared: bool) -> TcsLedgerRole {
    TcsLedgerRole::Buyer {
        buyer: kind,
        manufacturing_declaration: declared,
        certificates: Vec::new(),
        sale_of_goods: ReceiptCollection::NotApplicable,
        non_filer_years: BTreeMap::from([(2023, false), (2024, false)]),
    }
}

/// The books: the fixture's, with more parties, two rents, and the statement's details filled.
fn books(deposit: Deposit, year: i32) -> (tempfile::TempDir, Api) {
    let start = Date::from_calendar_date(year, time::Month::April, 1).unwrap();
    let company = Company {
        pan: Some(Pan::parse("AABCF1234E").unwrap()),
        address: Address {
            lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
            pincode: Some("411026".to_owned()),
            state: Some(StateCode::new(27).unwrap()),
            country: String::new(),
        },
        fy_start: start,
        books_begin: start,
        ..company()
    };
    let (dir, mut api) = tds_file_with(&company, &details(deposit));
    add(
        &mut api,
        BUILDER,
        FACTORY,
        "Meena Machine Works",
        Some("AAACM1234F"),
    );
    add(
        &mut api,
        BUILDER,
        PLUMBER,
        "Ravi Plumber",
        Some("ABCPR1234K"),
    );
    add(
        &mut api,
        BUILDER,
        CARRIER,
        "Shree Carriers",
        Some("AAAFC1234L"),
    );
    add(
        &mut api,
        SCRAP_BUYER,
        SCRAP_BUYER_2,
        "Kabadi and Sons",
        Some("AAAFK1234M"),
    );
    add(
        &mut api,
        SCRAP_BUYER,
        SCRAP_BUYER_NO_PAN,
        "Cash Scrap",
        None,
    );
    add(
        &mut api,
        SCRAP_BUYER,
        SCRAP_BUYER_DECLARED,
        "Rerolling Mill",
        Some("AAACR1234N"),
    );
    for (id, name) in [
        (ROUND_OFF, "Round Off"),
        (MACHINE_RENT, "Machine Hire"),
        (OFFICE_RENT, "Office Rent"),
    ] {
        let ledger = ledger(id, name, ReservedGroup::IndirectExpenses);
        let r = api.execute(Command::CreateLedger(ledger));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    }
    let number = if year >= 2026 {
        "1234AB567C89D01"
    } else {
        "1234AB567C"
    };
    let certificate = |nature, rate| NatureCertificate {
        nature,
        certificate: LowerCertificate {
            number: number.to_owned(),
            rate: Rate(rate),
            from: start,
            to: Date::from_calendar_date(year + 1, time::Month::March, 31).unwrap(),
        },
    };
    let expense = |nature| TdsLedgerRole::Expense { nature };
    for (id, role) in [
        (
            BUILDER,
            deductee(
                DeducteeType::Firm,
                vec![
                    certificate(TdsNature::Contractor, Decimal::ONE),
                    certificate(TdsNature::ProfessionalFees, Decimal::ZERO),
                ],
            ),
        ),
        (CONSULTANT_NO_PAN, deductee(DeducteeType::Firm, Vec::new())),
        (FACTORY, deductee(DeducteeType::Company, Vec::new())),
        (PLUMBER, deductee(DeducteeType::IndividualHuf, Vec::new())),
        (CARRIER, deductee(DeducteeType::Firm, Vec::new())),
        (MACHINE_RENT, expense(TdsNature::RentMachinery)),
        (OFFICE_RENT, expense(TdsNature::RentLandBuilding)),
    ] {
        done(api.set_tds_ledger_role(id, Some(&role)).unwrap());
    }
    done(api.set_tds_transporter(CARRIER, year, true).unwrap());
    for (id, role) in [
        (SCRAP_BUYER, buyer(DeducteeType::Company, false)),
        (SCRAP_BUYER_2, buyer(DeducteeType::Firm, false)),
        (SCRAP_BUYER_NO_PAN, buyer(DeducteeType::Company, false)),
        (SCRAP_BUYER_DECLARED, buyer(DeducteeType::Company, true)),
    ] {
        done(api.set_tcs_ledger_role(id, Some(&role)).unwrap());
    }
    (dir, api)
}

fn on(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, month.try_into().unwrap(), day).unwrap()
}

/// Pays what is pending of `month`, as voucher `id`, with challan or book entry number `number`.
fn pay(
    api: &mut Api,
    tax: TaxKind,
    deposit: Deposit,
    (year, month): (i32, u8),
    id: u64,
    number: &str,
) {
    let first = on(year, month, 1);
    let last = on(year, month + 1, 1).previous_day().unwrap();
    let paid = match deposit {
        Deposit::BookEntry => last,
        Deposit::Challan => on(year, month + 1, 5),
    };
    // What makes the tax a whole rupee goes to a ledger; interest and a fee are on the second.
    let charged = number == "00062";
    let extra = DepositDetails {
        rounding_ledger: Some(ROUND_OFF),
        interest: Some(rs(if charged { 60 } else { 0 })),
        fee: charged.then_some(rs(200)),
        charges_ledger: Some(ROUND_OFF),
    };
    let draft = api
        .stat_payment_draft_with(
            tax,
            (first, last),
            &by_neft(BANK),
            paid,
            VoucherId(id),
            Some(extra),
        )
        .unwrap();
    let Outcome::Value(v) = draft else {
        panic!("{draft:?}")
    };
    post(api, v);
    let bsr = match deposit {
        Deposit::BookEntry => numbers().receipt,
        Deposit::Challan => "0510308".to_owned(),
    };
    done(api.set_challan(VoucherId(id), &bsr, number, paid).unwrap());
}

fn file(api: &mut Api, tax: TaxKind, year: i32, quarter: u8, options: &StatementOptions) -> String {
    api.set_clock(Clock::Fixed(on(year, 11, 20).midnight().assume_utc()));
    match api.statement_file(tax, year, quarter, options).unwrap() {
        Outcome::Value(f) => f.text,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn tds_options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        within_limit: true,
        ..StatementOptions::default()
    }
}

/// The bills of the second quarter: `(day, month, expense, party, rupees)`, in order. Rent is
/// worked from 2025-26.
fn bills(year: i32) -> Vec<(u8, u8, LedgerId, LedgerId, i64)> {
    let mut out = vec![
        // A certificate at 1% and one at nil; a company, an individual; no PAN, 20%.
        (1, 7, CONTRACT, BUILDER, 50_000),
        (2, 7, PROFESSIONAL, BUILDER, 90_000),
        (3, 7, CONTRACT, FACTORY, 1_20_000),
        (4, 7, PROFESSIONAL, FACTORY, 80_000),
        (5, 7, CONTRACT, PLUMBER, 60_000),
        (7, 7, PROFESSIONAL, CONSULTANT_NO_PAN, 60_000),
        // The transporter, with no tax, and a sum within the limit.
        (8, 7, CONTRACT, CARRIER, 75_000),
        (9, 7, PROFESSIONAL, PLUMBER, 12_345),
        (1, 8, CONTRACT, FACTORY, 45_678),
        (4, 8, CONTRACT, PLUMBER, 31_000),
        (5, 8, PROFESSIONAL, FACTORY, 33_333),
        (6, 8, CONTRACT, BUILDER, 99_999),
    ];
    if year >= 2025 {
        out.push((7, 8, MACHINE_RENT, FACTORY, 1_00_000));
        out.push((8, 8, OFFICE_RENT, PLUMBER, 80_000));
    }
    out
}

fn tds_quarter(year: i32, deposit: Deposit) -> String {
    let (_dir, mut api) = books(deposit, year);
    for (id, (day, month, expense, party, rupees)) in (1..).zip(bills(year)) {
        let v = applied(
            &api,
            journal(id, on(year, month, day), expense, party, rupees),
        );
        post(&mut api, v);
    }
    pay(&mut api, TaxKind::Tds, deposit, (year, 7), 50, "00061");
    pay(&mut api, TaxKind::Tds, deposit, (year, 8), 51, "00062");
    file(&mut api, TaxKind::Tds, year, 2, &tds_options())
}

/// Only the rows with no tax: a certificate at nil, the transporter and a sum within the limit.
fn tds_nil(year: i32) -> String {
    let (_dir, mut api) = books(Deposit::Challan, year);
    for (id, day, expense, party, rupees) in [
        (1, 2, PROFESSIONAL, BUILDER, 90_000),
        (2, 8, CONTRACT, CARRIER, 75_000),
        (3, 9, PROFESSIONAL, PLUMBER, 12_345),
    ] {
        let v = applied(&api, journal(id, on(year, 7, day), expense, party, rupees));
        post(&mut api, v);
    }
    file(&mut api, TaxKind::Tds, year, 2, &tds_options())
}

fn sell(api: &mut Api, id: u64, day: Date, party: LedgerId, rupees: i64) {
    let mut v = voucher(
        id,
        BaseVoucherKind::Sales,
        day,
        vec![
            line(party, SignedAmount::dr(rs(rupees))),
            line(SCRAP_SALES, SignedAmount::cr(rs(rupees))),
        ],
    );
    v.party = Some(party);
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!("tcs")
    };
    post(api, v);
}

fn tcs_quarter(year: i32, deposit: Deposit) -> String {
    let (_dir, mut api) = books(deposit, year);
    let mut id = 0;
    for month in [7, 8] {
        for (day, party, rupees) in [
            (1, SCRAP_BUYER, 1_00_000),
            (2, SCRAP_BUYER_2, 45_678),
            (3, SCRAP_BUYER, 1_23_456),
            (4, SCRAP_BUYER_2, 78_900),
        ] {
            id += 1;
            sell(&mut api, id, on(year, month, day), party, rupees);
        }
    }
    sell(&mut api, 9, on(year, 7, 10), SCRAP_BUYER_NO_PAN, 20_000);
    sell(
        &mut api,
        10,
        on(year, 7, 11),
        SCRAP_BUYER_DECLARED,
        2_00_000,
    );
    pay(&mut api, TaxKind::Tcs, deposit, (year, 7), 50, "00061");
    pay(&mut api, TaxKind::Tcs, deposit, (year, 8), 51, "00062");
    file(&mut api, TaxKind::Tcs, year, 2, &tcs_options())
}

fn tcs_options() -> StatementOptions {
    StatementOptions {
        sequence: 1,
        collectees_confirmed: true,
        opted_out: std::iter::once(SCRAP_BUYER_2).collect(),
        ..StatementOptions::default()
    }
}

fn tcs_nil(year: i32) -> String {
    let (_dir, mut api) = books(Deposit::Challan, year);
    sell(&mut api, 1, on(year, 7, 11), SCRAP_BUYER_DECLARED, 2_00_000);
    file(&mut api, TaxKind::Tcs, year, 2, &tcs_options())
}

#[test]
fn form_26q() {
    for year in [2023, 2024, 2025] {
        kept(
            &format!("26q-{year}-book-entry"),
            &tds_quarter(year, Deposit::BookEntry),
        );
        kept(&format!("26q-{year}-nil"), &tds_nil(year));
    }
    kept("26q-2025-challan", &tds_quarter(2025, Deposit::Challan));
}

#[test]
fn form_27eq() {
    for year in [2023, 2024, 2025] {
        kept(
            &format!("27eq-{year}-book-entry"),
            &tcs_quarter(year, Deposit::BookEntry),
        );
        kept(&format!("27eq-{year}-nil"), &tcs_nil(year));
    }
    kept("27eq-2025-challan", &tcs_quarter(2025, Deposit::Challan));
}

#[test]
fn forms_140_and_143() {
    kept(
        "140-2026-book-entry",
        &tds_quarter(2026, Deposit::BookEntry),
    );
    kept("140-2026-nil", &tds_nil(2026));
    kept(
        "143-2026-book-entry",
        &tcs_quarter(2026, Deposit::BookEntry),
    );
    kept("143-2026-nil", &tcs_nil(2026));
    kept("140-2026-challan", &tds_quarter(2026, Deposit::Challan));
    kept("143-2026-challan", &tcs_quarter(2026, Deposit::Challan));
}
