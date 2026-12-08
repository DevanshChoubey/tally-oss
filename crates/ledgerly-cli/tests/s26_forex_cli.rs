//! S26: `ledgerly export forex` writes the Unadjusted Forex Gain/Loss statement, and
//! `ledgerly forex-adjust` posts the journal that moves the gain or loss to the forex ledger.
//!
//! Sources, read 2026-11-30:
//! <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/> (the
//! statement's columns, and a ledger valued at the Forex Rate) and
//! <https://help.tallysolutions.com/account-for-forex-gain-or-loss/> (the adjustment journal
//! moves the amount to the forex gain/loss ledger, so it leaves the Balance Sheet).
//!
//! Provenance: `derived` by hand from the one contra below: $100 into the Dollar Bank at 80 =
//! 8,000.00 on 1-May-2026; the Standard Rate on 31-May-2026 is 75, so the $100 is worth 7,500.00
//! and the account carries 500.00 more than it is worth: the forex ledger takes 500.00 Dr. The
//! CSV writes a debit as a positive rupee amount (ledgerly-reports export module docs).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::path::PathBuf;

use ledgerly_api::{Api, Command, CreatedId, CurrencyCommand, DatedRates};
use ledgerly_core::{CurrencyId, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Currency, ForexAmount, ForexTarget, LedgerCurrency, LedgerLine, LineForex,
    ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{company_file, ok, plain, vtype};
use time::macros::date;

const USD_BANK: LedgerId = LedgerId(90);
const BANK: LedgerId = LedgerId(91);
const FOREX: LedgerId = LedgerId(92);

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

fn usd() -> Currency {
    Currency {
        id: CurrencyId(0),
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: true,
        suffix_symbol: false,
        space_between: true,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: Vec::new(),
        tally: None,
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

/// The company file: the Dollar Bank kept in USD, a rupee bank, the forex gain/loss ledger, a
/// Standard Rate of 75 on 31-May-2026 and $100 moved in at 80 on 1-May-2026.
fn books_file() -> (tempfile::TempDir, PathBuf) {
    let (dir, mut api) = company_file();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(usd)) = made.created else {
        panic!("expected a currency id, got {:?}", made.created);
    };
    ok(api.execute(Command::Currency(CurrencyCommand::SetRates {
        date: date!(2026 - 05 - 31),
        rates: vec![DatedRates {
            currency: usd,
            standard: Some(rate("75")),
            selling: None,
            buying: None,
            tt_buying: None,
        }],
    })));
    let dollar_bank = plain(USD_BANK, "Dollar Bank", ReservedGroup::BankAccounts);
    ok(api.execute(Command::CreateLedger(dollar_bank.clone())));
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(dollar_bank),
            currency: Some(LedgerCurrency {
                ledger: USD_BANK,
                currency: usd,
                opening: None,
            }),
        })),
    );
    ok(api.execute(Command::CreateLedger(plain(
        BANK,
        "Rupee Bank",
        ReservedGroup::BankAccounts,
    ))));
    ok(api.execute(Command::CreateLedger(plain(
        FOREX,
        "Forex Gain/Loss",
        ReservedGroup::IndirectExpenses,
    ))));
    let contra = Voucher {
        id: VoucherId(0),
        type_id: vtype(BaseVoucherKind::Contra),
        number: None,
        series: None,
        date: date!(2026 - 05 - 01),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(USD_BANK, SignedAmount::dr(Paise::new(800_000))),
            line(BANK, SignedAmount::cr(Paise::new(800_000))),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: std::collections::BTreeMap::new().into(),
        price_level: None,
        forex: vec![LineForex {
            target: ForexTarget::Line(0),
            amount: ForexAmount {
                currency: usd,
                amount: Decimal::from(100),
                rate: rate("80"),
            },
        }]
        .into(),
        additional_costs: Vec::new().into(),
    };
    ok(api.execute(Command::PostVoucher(contra)));
    drop(api);
    let file = dir.path().join("company.ledgerly");
    (dir, file)
}

fn ledgerly(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn export(file: &std::path::Path, out: &std::path::Path, extra: &[&str]) -> std::process::Output {
    let mut args = vec![
        "export",
        "forex",
        file.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    ledgerly(&args)
}

/// The CSV line whose first field, with the row indent trimmed, is `label`.
fn row<'a>(csv: &'a str, label: &str) -> Option<Vec<&'a str>> {
    csv.lines()
        .map(|l| l.split(',').collect::<Vec<_>>())
        .find(|f| f.first().map(|s| s.trim()) == Some(label))
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn the_unadjusted_statement_values_the_dollar_account_at_the_standard_rate() {
    // provenance: derived (module note) — 8,000.00 in the books, 7,500.00 at 75: 500.00 Dr.
    let (dir, file) = books_file();
    let out_path = dir.path().join("forex.csv");
    let out = export(&file, &out_path, &["--as-of", "2026-05-31"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let csv = std::fs::read_to_string(&out_path).unwrap();
    let bank = row(&csv, "Dollar Bank").unwrap_or_else(|| panic!("no Dollar Bank in\n{csv}"));
    assert_eq!(bank.last(), Some(&"500.00"), "{csv}");
}

#[test]
fn a_day_without_a_standard_rate_writes_nothing() {
    // No Standard Rate is entered for 30-May-2026, so the Forex Rate is not known.
    let (dir, file) = books_file();
    let out_path = dir.path().join("forex.csv");
    let out = export(&file, &out_path, &["--as-of", "2026-05-30"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("unsupported"), "{}", stderr(&out));
    assert!(!out_path.exists());
}

#[test]
fn forex_adjust_posts_the_journal_and_the_statement_is_then_nil() {
    let (dir, file) = books_file();
    let out = ledgerly(&[
        "forex-adjust",
        file.to_str().unwrap(),
        "--as-of",
        "2026-05-31",
        "--forex-ledger",
        "Forex Gain/Loss",
    ]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let api = Api::open(&file).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    // provenance: derived (module note) — the journal takes 500.00 Dr to the forex ledger and
    // 500.00 Cr to the Dollar Bank, dated the as-of day.
    let journal = books
        .vouchers
        .values()
        .find(|v| v.ledger_lines.iter().any(|l| l.ledger == FOREX))
        .unwrap();
    assert_eq!(journal.date, date!(2026 - 05 - 31));
    let amount_on = |ledger| {
        journal
            .ledger_lines
            .iter()
            .find(|l| l.ledger == ledger)
            .unwrap()
            .amount
    };
    assert_eq!(amount_on(FOREX), SignedAmount::dr(Paise::new(50_000)));
    assert_eq!(amount_on(USD_BANK), SignedAmount::cr(Paise::new(50_000)));
    drop(api);
    let out_path = dir.path().join("forex.csv");
    let out = export(&file, &out_path, &["--as-of", "2026-05-31"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let csv = std::fs::read_to_string(&out_path).unwrap();
    // derived: the books now carry 7,500.00, the value at 75, so nothing is left to adjust.
    if let Some(bank) = row(&csv, "Dollar Bank") {
        assert_eq!(bank.last(), Some(&"0.00"), "{csv}");
    }
    let again = ledgerly(&[
        "forex-adjust",
        file.to_str().unwrap(),
        "--as-of",
        "2026-05-31",
        "--forex-ledger",
        "Forex Gain/Loss",
    ]);
    assert_eq!(again.status.code(), Some(0), "{}", stderr(&again));
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("nothing to adjust"),
        "{}",
        String::from_utf8_lossy(&again.stdout)
    );
}

#[test]
fn forex_adjust_names_an_unknown_forex_ledger() {
    let (_dir, file) = books_file();
    let out = ledgerly(&[
        "forex-adjust",
        file.to_str().unwrap(),
        "--as-of",
        "2026-05-31",
        "--forex-ledger",
        "Exchange Difference",
    ]);
    assert_ne!(out.status.code(), Some(0));
    assert!(
        stderr(&out).contains("Exchange Difference"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn the_ledger_vouchers_carry_the_dollar_amount() {
    // provenance: derived (module note) — the contra's line on the Dollar Bank is $100 at 80.
    let (dir, file) = books_file();
    let out_path = dir.path().join("vouchers.csv");
    let out = export(
        &file,
        &out_path,
        &[
            "--ledger",
            "Dollar Bank",
            "--vouchers",
            "--from",
            "2026-04-01",
            "--as-of",
            "2026-05-31",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let csv = std::fs::read_to_string(&out_path).unwrap();
    assert!(csv.contains("$ 100.00 Dr"), "{csv}");
    assert!(csv.contains(",80"), "{csv}");
}
