//! Round s110: the main statements written by `ledgerly export`.
//!
//! Provenance: `derived`, by hand. The books begin 1 April 2026 with Capital Cr 2,000.00, Till Dr
//! 1,500.00 and 500.00 of stock on a Stock-in-Hand ledger that states no later value. 10 June:
//! INV-1 for 1,000.00 to Asha, due 10 July.
//! Trial balance to 31 March 2027: Dr 1,500 + 500 + 1,000 = 3,000.00; Cr 2,000 + 1,000 = 3,000.00.
//! Profit: 1,000 - opening stock 500 = 500.00. Balance sheet: 2,000 + 500 = 2,500.00 against
//! 1,500 + 1,000 = 2,500.00. The files write a debit as positive and a credit as negative.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Company, EntityKind,
    Features, Ledger, LedgerLine, NegativeStockPolicy, ReservedGroup, Voucher, VoucherMode,
    VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

fn ledger(id: u64, name: &str, group: ReservedGroup, opening: SignedAmount) -> Ledger {
    let bill_wise = (group == ReservedGroup::SundryDebtors).then_some(BillWiseConfig {
        default_credit_days: None,
    });
    Ledger {
        ineligible_itc: None,
        id: LedgerId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: reserved_groups()
            .into_iter()
            .find(|g| g.reserved == Some(group))
            .map(|g| g.id),
        opening,
        bill_wise,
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

fn line(ledger: u64, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger: LedgerId(ledger),
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn company_file() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let rs = |n: i64| Paise::new(n * 100);
    let nil = SignedAmount::dr(Paise::ZERO);
    let mut run = |command| {
        let done = api.execute(command);
        assert!(matches!(done, Ok(Outcome::Value(_))), "{done:?}");
    };
    for made in [
        ledger(
            40,
            "Capital",
            ReservedGroup::CapitalAccount,
            SignedAmount::cr(rs(2_000)),
        ),
        ledger(
            41,
            "Till",
            ReservedGroup::CashInHand,
            SignedAmount::dr(rs(1_500)),
        ),
        ledger(
            42,
            "Godown stock",
            ReservedGroup::StockInHand,
            SignedAmount::dr(rs(500)),
        ),
        ledger(43, "Asha", ReservedGroup::SundryDebtors, nil),
        ledger(44, "Sales", ReservedGroup::SalesAccounts, nil),
        ledger(45, "ASHA", ReservedGroup::CashInHand, nil),
    ] {
        run(Command::CreateLedger(made));
    }
    let debit = SignedAmount::dr(rs(1_000));
    let invoice = BillAllocation {
        kind: BillRefKind::New,
        name: "INV-1".to_owned(),
        due_date: Some(date!(2026 - 07 - 10)),
        credit_days: None,
        amount: debit,
    };
    run(Command::PostVoucher(Voucher {
        id: VoucherId(1),
        type_id: default_voucher_types()
            .into_iter()
            .find(|t| t.base == BaseVoucherKind::Journal)
            .unwrap()
            .id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 06 - 10),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(43, debit, vec![invoice]),
            line(44, SignedAmount::cr(rs(1_000)), Vec::new()),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }));
    dir
}

/// Runs `export what` for the year from 1 April `year`: the exit code, the file's text when it was
/// written, and standard error.
fn export(
    dir: &tempfile::TempDir,
    what: &str,
    year: i32,
    extra: &[&str],
) -> (Option<i32>, Option<String>, String) {
    let out = dir.path().join("out.csv");
    let _absent = std::fs::remove_file(&out);
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(["export", what])
        .arg(dir.path().join("company.ledgerly"))
        .args(["--from", &format!("{year}-04-01")])
        .args(["--to", &format!("{}-03-31", year + 1)])
        .arg("--out")
        .arg(&out)
        .args(extra)
        .output()
        .unwrap();
    (
        run.status.code(),
        std::fs::read_to_string(&out).ok(),
        String::from_utf8(run.stderr).unwrap(),
    )
}

/// The file of an export that worked every figure out.
fn whole(dir: &tempfile::TempDir, what: &str, extra: &[&str]) -> String {
    let (code, text, err) = export(dir, what, 2026, extra);
    assert_eq!(code, Some(0), "{what}: {err}");
    text.unwrap()
}

/// The fields of the line labelled `label`, its indent dropped.
fn row<'a>(csv: &'a str, label: &str) -> Vec<&'a str> {
    csv.lines()
        .map(|l| l.split(',').map(str::trim).collect::<Vec<_>>())
        .find(|f| f.first() == Some(&label))
        .unwrap_or_else(|| panic!("no row {label} in\n{csv}"))
}

#[test]
fn each_statement_is_written_with_the_figures_of_the_books() {
    let dir = company_file();
    let trial = whole(&dir, "trial-balance", &[]);
    assert_eq!(row(&trial, "Total"), ["Total", "3000.00", "-3000.00"]);
    assert_eq!(row(&trial, "Till"), ["Till", "1500.00", ""]);
    let condensed = whole(&dir, "trial-balance", &["--condensed"]);
    assert!(!condensed.contains("Till"), "{condensed}");
    let sheet = whole(&dir, "balance-sheet", &[]);
    assert_eq!(row(&sheet, "Total"), ["Total", "-2500.00", "2500.00"]);
    let profit = whole(&dir, "profit-and-loss", &[]);
    assert_eq!(row(&profit, "Net profit"), ["Net profit", "500.00"]);
    let day_book = whole(&dir, "day-book", &[]);
    assert!(day_book.contains("2026-06-10"), "{day_book}");
    assert!(day_book.contains("1000.00"), "{day_book}");
}

#[test]
fn a_ledger_is_named_exactly_when_two_differ_only_in_case() {
    let dir = company_file();
    let vouchers = whole(&dir, "ledger-vouchers", &["--ledger", "Asha"]);
    assert_eq!(row(&vouchers, "Closing Balance").last(), Some(&"1000.00"));
    let other = whole(&dir, "ledger-vouchers", &["--ledger", "ASHA"]);
    assert_eq!(row(&other, "Closing Balance").last(), Some(&"0.00"));
    // Any other name that differs only in case is still found; this one could be either.
    whole(&dir, "ledger-vouchers", &["--ledger", "till"]);
    for name in ["asha", "Nobody"] {
        let (code, text, err) = export(&dir, "ledger-vouchers", 2026, &["--ledger", name]);
        assert_eq!((code, text), (Some(2), None), "{err}");
    }
}

#[test]
fn the_outstandings_are_the_customers_or_the_suppliers() {
    let dir = company_file();
    let owed = whole(&dir, "outstandings", &[]);
    let bill = row(&owed, "INV-1");
    // Its date, its due date and what is pending; more than 90 days late on 31 March 2027.
    assert_eq!(bill[1..4], ["2026-06-10", "2026-07-10", "1000.00"]);
    assert_eq!(bill[8], "1000.00", "{owed}");
    assert!(!whole(&dir, "outstandings", &["--condensed"]).contains("INV-1"));
    assert!(!whole(&dir, "outstandings", &["--payables"]).contains("INV-1"));
}

#[test]
fn a_statement_with_a_figure_missing_is_written_and_exits_3() {
    // On 1 April 2027 the stock ledger does not say what is on hand, so the trial balance of
    // 2027-28 has no figure for it nor for the profit brought forward; the till's stands.
    let dir = company_file();
    let (code, text, err) = export(&dir, "trial-balance", 2027, &[]);
    assert_eq!(code, Some(3), "{err}");
    assert!(err.contains("Godown stock"), "{err}");
    let text = text.unwrap();
    assert!(text.contains("UNSUPPORTED"), "{text}");
    assert_eq!(row(&text, "Till"), ["Till", "1500.00", ""]);
}
