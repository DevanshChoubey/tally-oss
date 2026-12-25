//! S23: `ledgerly export gstr9` writes the GSTR-9 working of a financial year as tab-separated
//! text, and refuses a year that has not ended.
//!
//! Provenance: `derived` by hand from FORM GSTR-9 (Notification 74/2018-Central Tax, rows 4A-5N
//! and table 17; Notification 12/2024-Central Tax para 39, rows 4G1 and 5C1 and 4H "Sub-total (A
//! to G1 above)"; both read 2026-11-29) and CGST Act s.44 with Rule 80 (the return is for the
//! financial year, 1 April to 31 March, furnished after it ends). The one voucher is an exempt
//! sale of 5,000.00 on 15 Oct 2025 to an unregistered buyer in the State: GSTR-1 table 8 exempt,
//! so 5D "Exempted" is 5,000.00, and with no taxable supply 4A and 4B are nil. The company has
//! not said whether it is an e-commerce operator, so 4G1 is not worked out, nor 4H which adds it up; 4K/4L have no filing
//! record, so 4N and 5N are not worked out either.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

/// A fictional Maharashtra GSTIN with a valid check character.
const GSTIN: &str = "27ABCDE1234F1Z0";
const CUSTOMER: LedgerId = LedgerId(10);
const SALES: LedgerId = LedgerId(20);

fn state() -> StateCode {
    StateCode::new(27).unwrap()
}

fn gstin() -> Gstin {
    Gstin::parse(GSTIN).unwrap()
}

fn group_id(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn vtype(base: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group_id(group)),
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

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Annual Works".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(),
            state: state(),
            effective_from: date!(2025 - 04 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// An exempt sale (HSN 3917, recorded as exempt) to a walk-in customer, with no tax line.
fn sale(id: u64, on: Date, paise: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Sales),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(CUSTOMER),
        place_of_supply: Some(state()),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(CUSTOMER, SignedAmount::dr(Paise::new(paise))),
            line(SALES, SignedAmount::cr(Paise::new(paise))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn company_file() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let mut customer = ledger(CUSTOMER, "Walk-in", ReservedGroup::SundryDebtors);
    customer.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(state()),
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut sales = ledger(SALES, "Sales", ReservedGroup::SalesAccounts);
    sales.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("3917").unwrap()),
        taxability: Taxability::Exempt,
        rate_percent: None,
        nature: None,
        reverse_charge: false,
    });
    for l in [customer, sales] {
        assert!(matches!(
            api.execute(Command::CreateLedger(l)),
            Ok(Outcome::Value(_))
        ));
    }
    (dir, api)
}

fn post(api: &mut Api, v: Voucher) {
    let r = api.execute(Command::PostVoucher(v));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

fn run(dir: &tempfile::TempDir, on: &str) -> std::process::Output {
    let path = dir.path().join("company.ledgerly");
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "gstr9",
            path.to_str().unwrap(),
            "--gstin",
            GSTIN,
            "--year",
            "2025",
            "--on",
            on,
        ])
        .output()
        .unwrap()
}

fn books_with_one_exempt_sale() -> tempfile::TempDir {
    let (dir, mut api) = company_file();
    post(&mut api, sale(1, date!(2025 - 10 - 15), 500_000));
    drop(api);
    dir
}

#[test]
fn the_years_working_is_written_row_by_row() {
    let dir = books_with_one_exempt_sale();
    let out = run(&dir, "2026-11-21");
    // The company can say whether it pays tax as an operator and has not, so 4G1 is the user's to
    // put right and the working is written in part (exit code 3). Expected 0 before round s110,
    // when the books had no place for the answer.
    let named = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{named}");
    assert!(named.contains("4G1 not worked out"), "{named}");
    let text = String::from_utf8(out.stdout).unwrap();
    for want in [
        "# GSTR-9 2025-26 for 27ABCDE1234F1Z0",
        "5D\ttaxable value\t5000.00",
        "5E\ttaxable value\t0.00",
        "4A\ttaxable value\t0.00",
        "4B\tintegrated tax\t0.00",
    ] {
        assert!(text.lines().any(|l| l == want), "{want} not in\n{text}");
    }
    for skipped in [
        "# 4G1 not worked out",
        "# 4H not worked out",
        "# 4N not worked out",
        "# 5N not worked out",
    ] {
        assert!(
            text.lines().any(|l| l.starts_with(skipped)),
            "{skipped} not in\n{text}"
        );
    }
    assert!(
        !text
            .lines()
            .any(|l| l.starts_with("4H\t") || l.starts_with("4N\t")),
        "4H and 4N have no figure\n{text}"
    );
}

/// The company, which has said that it is no e-commerce operator, with the one exempt sale.
fn answered_books(service: bool) -> tempfile::TempDir {
    let (dir, mut api) = company_file();
    if service {
        let mut sales = ledger(SALES, "Sales", ReservedGroup::SalesAccounts);
        sales.gst = Some(GstClassification {
            hsn: Some(Hsn::parse("999293").unwrap()),
            taxability: Taxability::Exempt,
            rate_percent: None,
            nature: None,
            reverse_charge: false,
        });
        assert!(matches!(
            api.execute(Command::AlterLedger(sales)),
            Ok(Outcome::Value(_))
        ));
    }
    post(&mut api, sale(1, date!(2025 - 10 - 15), 500_000));
    let gstin = Gstin::parse(GSTIN).unwrap();
    assert!(matches!(
        api.set_pays_as_operator(&gstin, Some(false)),
        Ok(Outcome::Value(()))
    ));
    dir
}

#[test]
fn a_year_with_the_operator_question_answered_exits_0() {
    // provenance: derived: a company that is no operator reports nil in 4G1 ("E-commerce operator
    // to report"), so 4H "Sub-total (A to G1 above)" is the sum of 4A to 4G: nil here. What is
    // left out (the amendments and their totals) is so for every company.
    // The sale is a service (SAC 999293), so table 17 is complete without a unit or quantity:
    // FORM GSTR-9, instruction for tables 17 and 18, "UQC details to be furnished only for supply
    // of goods" (CGST Rules, Part B Forms,
    // <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-21).
    let out = run(&answered_books(true), "2026-11-21");
    let named = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{named}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.lines().any(|l| l == "4H\ttaxable value\t0.00"),
        "{text}"
    );
}

#[test]
fn goods_sold_without_a_quantity_exit_3_and_name_table_17() {
    // provenance: derived, from the same instruction: goods need a unit quantity code, and an
    // accounting invoice has none, so table 17 is not complete though the HSN code is there. Table
    // 17 counts towards the exit code since commit a24f9284 ("CLI: export gstr9 exits 3 when this
    // year's books hold a part back"); this sale was first expected to exit 0.
    let out = run(&answered_books(false), "2026-11-21");
    let named = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{named}");
    assert!(named.contains("17 not worked out"), "{named}");
    assert!(named.contains("unit quantity code"), "{named}");
    assert!(!named.contains("4G1"), "{named}");
}

#[test]
fn a_year_that_has_not_ended_is_refused() {
    let dir = books_with_one_exempt_sale();
    let out = run(&dir, "2026-03-31");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "no working is written");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("GSTR-9"), "{err}");
}

#[test]
fn a_year_short_of_an_hsn_code_exits_3_and_names_the_table() {
    // provenance: derived — round s110: the same sale from a ledger with no HSN code. Table 17
    // needs one and the user can enter it, so a script is told by exit code 3. The rows no books
    // can give (the amendments and their totals) are missing in every year, also where the exit
    // code is 0, and are not named on standard error.
    let (dir, mut api) = company_file();
    let mut sales = ledger(SALES, "Sales", ReservedGroup::SalesAccounts);
    sales.gst = Some(GstClassification {
        hsn: None,
        taxability: Taxability::Exempt,
        rate_percent: None,
        nature: None,
        reverse_charge: false,
    });
    assert!(matches!(
        api.execute(Command::AlterLedger(sales)),
        Ok(Outcome::Value(_))
    ));
    post(&mut api, sale(1, date!(2025 - 10 - 15), 500_000));
    drop(api);
    let out = run(&dir, "2026-11-21");
    let named = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(3), "{named}");
    assert!(named.contains("17 not worked out"), "{named}");
    assert!(!named.contains("4K"), "{named}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.lines().any(|l| l == "5D\ttaxable value\t5000.00"),
        "{text}"
    );
}
