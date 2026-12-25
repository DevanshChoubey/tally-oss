//! S23: `ledgerly export cmp08` writes the CMP-08 working as tab-separated text.
//!
//! Provenance: `derived` by hand: CGST Rules rule 7 and Maharashtra GST Rules rule 7 (half per
//! cent of the turnover in the State for a manufacturer, for each of central and State tax),
//! CGST Act s.170 (rounded off to the nearest rupee), Rule 62(1)(i) (due on the 18th of the month
//! after the quarter), Compensation Cess Act s.8(1) proviso (no cess), all read 2026-11-28.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command, CompositionCategory};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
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

fn company(composition: bool) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Composition Works".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(),
            state: state(),
            effective_from: date!(2026 - 04 - 01),
            composition,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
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

/// A bill of supply of drip laterals (HSN 3917) to a walk-in customer, with no tax line.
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

fn company_file(composition: bool) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(composition), clock).unwrap();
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
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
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

#[test]
fn the_quarters_working_is_written_row_by_row() {
    // provenance: derived — 0.5% of 1,00,150.00 = 500.75, rounded to 501.00 for central and for
    // State tax; row 2 nil (no purchase); row 3 = 1 + 2; due 18 October 2026.
    let (dir, mut api) = company_file(true);
    post(&mut api, sale(1, date!(2026 - 08 - 10), 10_015_000));
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    drop(api);
    let path = dir.path().join("company.ledgerly");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "cmp08",
            path.to_str().unwrap(),
            "--gstin",
            GSTIN,
            "--quarter",
            "2026-07-01",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    for expected in [
        "1\tvalue\t100150.00",
        "1\tintegrated tax\t0.00",
        "1\tcentral tax\t501.00",
        "1\tstate/UT tax\t501.00",
        "1\tcess\t0.00",
        "2\tvalue\t0.00",
        "2\tcentral tax\t0.00",
        "3\tvalue\t100150.00",
        "3\tcentral tax\t501.00",
        "3\tstate/UT tax\t501.00",
        "3\tcess\t0.00",
        "due\t\t2026-10-18",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "no line {expected:?} in\n{text}"
        );
    }
    assert!(!text.contains("1(a)"), "{text}");
}

#[test]
fn with_no_category_the_export_refuses() {
    // provenance: derived — the category is the CMP-02 declaration; the books cannot supply it.
    let (dir, mut api) = company_file(true);
    post(&mut api, sale(1, date!(2026 - 08 - 10), 10_015_000));
    drop(api);
    let path = dir.path().join("company.ledgerly");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "cmp08",
            path.to_str().unwrap(),
            "--gstin",
            GSTIN,
            "--quarter",
            "2026-07-01",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("category"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
}

#[test]
fn a_change_of_type_is_recorded_shown_and_removed() {
    // provenance: derived — round s110: the lines are the registration's first type and the
    // change, each with its first day.
    let (dir, api) = company_file(true);
    drop(api);
    let path = dir.path().join("company.ledgerly");
    let file = path.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
            .args(args)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let change = ["--gstin", GSTIN, "--from", "2026-08-16"];
    let mut args = vec!["gst-type", "change", file];
    args.extend(change);
    args.extend(["--to", "regular"]);
    let (code, _, notes) = run(&args);
    assert_eq!(code, Some(0), "{notes}");
    assert!(notes.contains("ITC-01"), "{notes}");
    let (_, shown, _) = run(&["gst-type", "show", file]);
    assert_eq!(
        shown,
        format!("{GSTIN}\t2026-04-01\tcomposition\n{GSTIN}\t2026-08-16\tregular\n")
    );
    let mut args = vec!["gst-type", "remove", file];
    args.extend(change);
    let (code, _, why) = run(&args);
    assert_eq!(code, Some(0), "{why}");
    let (code, _, why) = run(&args);
    assert_eq!(code, Some(2), "{why}");
    assert!(why.contains("no change is recorded"), "{why}");
}

#[test]
fn a_quarter_with_a_part_not_worked_out_exits_3_and_names_it() {
    // provenance: derived — round s110: no source says how a debit note on a customer adds to row
    // 1, so row 1 is refused, and row 3, which adds it up, with it. Row 2 is nil (no purchase) and
    // is still written. A script is told by exit code 3, and each part is on standard error.
    let (dir, mut api) = company_file(true);
    let mut note = sale(1, date!(2026 - 08 - 10), 100_000);
    note.type_id = vtype(BaseVoucherKind::DebitNote);
    note.mode = VoucherMode::AsVoucher;
    note.number = Some("DN/0001".into());
    note.rare.customer_debit_note = true;
    post(&mut api, note);
    api.set_composition_category(CompositionCategory::Manufacturer)
        .unwrap();
    drop(api);
    let path = dir.path().join("company.ledgerly");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "cmp08",
            path.to_str().unwrap(),
            "--gstin",
            GSTIN,
            "--quarter",
            "2026-07-01",
        ])
        .output()
        .unwrap();
    let named = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(3), "{named}");
    assert!(named.contains("1 not worked out"), "{named}");
    assert!(named.contains("DN/0001"), "{named}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.lines().any(|l| l == "2\tvalue\t0.00"), "{text}");
    assert!(
        text.lines().any(|l| l.starts_with("# 1 not worked out")),
        "{text}"
    );
}
