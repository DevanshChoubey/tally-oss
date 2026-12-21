//! Round s26: a party ledger's opening balance broken up bill by bill, each bill in dollars at its
//! own rate.
//!
//! Source: the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30), on a party whose invoices of the previous year were raised "at different Foreign
//! Exchange Rates": bill-wise details can be entered "in foreign currency for the Opening Balance
//! of party master", each "with the Rate of Exchange so that the Opening Balance reflects in the
//! base currency", and the total can be broken up "into multiple bills". The same FAQ's example
//! of a bill of $10,000 sold at 74.16 and received at 76 leaves a forex gain of
//! (76 - 74.16) x 10,000 = 18,400. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, ApiError, Command, CreatedId, CurrencyCommand};
use ledgerly_core::{
    CurrencyId, Date, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Currency, ForexAmount,
    ForexTarget, LedgerLine, LineForex, OpeningBill, ReservedGroup, Voucher, VoucherMode,
    VoucherStatus,
};
use s23_fixture::{company_file, ok, plain, vtype};
use time::macros::date;

const PARTY: LedgerId = LedgerId(90);
const BANK: LedgerId = LedgerId(91);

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

fn rate(text: &str) -> Rate {
    Rate(text.parse::<Decimal>().unwrap())
}

fn dollars(currency: CurrencyId, amount: i64, at: &str) -> ForexAmount {
    ForexAmount {
        currency,
        amount: Decimal::from(amount),
        rate: rate(at),
    }
}

/// A company with dollars and a bill-wise overseas customer with no opening balance.
fn books() -> (tempfile::TempDir, Api, CurrencyId) {
    let (dir, mut api) = company_file();
    api.enable_projections().unwrap();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id, got {:?}", made.created);
    };
    let mut party = plain(PARTY, "Overseas Buyer", ReservedGroup::SundryDebtors);
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api.execute(Command::CreateLedger(party)));
    ok(api.execute(Command::CreateLedger(plain(
        BANK,
        "Bank",
        ReservedGroup::BankAccounts,
    ))));
    (dir, api, id)
}

fn bill(name: &str, on: Date, rupees_paise: i64, fx: Option<ForexAmount>) -> OpeningBill {
    OpeningBill {
        name: name.to_owned(),
        date: on,
        due_date: None,
        amount: SignedAmount::dr(Paise::new(rupees_paise)),
        forex: fx,
    }
}

fn set(
    api: &mut Api,
    bills: Vec<OpeningBill>,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    api.execute(Command::Currency(CurrencyCommand::SetOpeningBills {
        ledger: PARTY,
        bills,
    }))
}

fn refusal(out: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> String {
    match out {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

fn the_books(api: &Api) -> ledgerly_model::Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn opening_bills_in_dollars_at_their_own_rates_make_the_opening_balance_and_are_open_bills() {
    let (_dir, mut api, usd) = books();
    // provenance: derived. $1,000 at 74.16 is 74,160.00; $500 at 75.20 is 37,600.00; the
    // opening balance they make is 74,160.00 + 37,600.00 = 1,11,760.00 Dr.
    ok(set(
        &mut api,
        vec![
            bill(
                "EXP/101",
                date!(2026 - 02 - 10),
                7_416_000,
                Some(dollars(usd, 1000, "74.16")),
            ),
            bill(
                "EXP/102",
                date!(2026 - 03 - 15),
                3_760_000,
                Some(dollars(usd, 500, "75.20")),
            ),
        ],
    ));
    let b = the_books(&api);
    assert_eq!(
        b.masters.ledgers[&PARTY].opening,
        SignedAmount::dr(Paise::new(11_176_000))
    );
    let open = ok(api.open_bills(PARTY, date!(2026 - 04 - 01)));
    let listed: Vec<_> = open
        .iter()
        .map(|o| (o.name.as_str(), o.date, o.open))
        .collect();
    assert_eq!(
        listed,
        vec![
            (
                "EXP/101",
                date!(2026 - 02 - 10),
                SignedAmount::dr(Paise::new(7_416_000))
            ),
            (
                "EXP/102",
                date!(2026 - 03 - 15),
                SignedAmount::dr(Paise::new(3_760_000))
            ),
        ]
    );
    let fx = ledgerly_engine::bills::forex_bills(&b, PARTY, date!(2026 - 04 - 01)).unwrap();
    let fx: Vec<_> = fx
        .iter()
        .map(|f| (f.name.as_str(), f.forex_open, f.rate))
        .collect();
    assert_eq!(
        fx,
        vec![
            ("EXP/101", Decimal::from(1000), Some(rate("74.16"))),
            ("EXP/102", Decimal::from(500), Some(rate("75.20"))),
        ]
    );
}

/// A journal dated 10 Apr 2026: Bank Dr, the party Cr against `name`, both `fx`.
fn receipt(name: &str, rupees_paise: i64, fx: ForexAmount) -> Voucher {
    let amount = SignedAmount::cr(Paise::new(rupees_paise));
    Voucher {
        id: VoucherId(0),
        type_id: vtype(BaseVoucherKind::Journal),
        number: None,
        rare: ledgerly_model::RareFields {
            forex: vec![
                LineForex {
                    target: ForexTarget::Line(1),
                    amount: fx,
                },
                LineForex {
                    target: ForexTarget::Bill(1, 0),
                    amount: fx,
                },
            ]
            .into(),
            ..ledgerly_model::RareFields::EMPTY
        }
        .into(),
        date: date!(2026 - 04 - 10),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            LedgerLine {
                ledger: BANK,
                amount: SignedAmount::dr(Paise::new(rupees_paise)),
                bills: Vec::new().into(),
                cost: Vec::new().into(),
                rare: ledgerly_model::LineRare::new(),
            },
            LedgerLine {
                ledger: PARTY,
                amount,
                bills: vec![BillAllocation {
                    kind: BillRefKind::Against,
                    name: name.to_owned(),
                    due_date: None,
                    credit_days: None,
                    amount,
                }]
                .into(),
                cost: Vec::new().into(),
                rare: ledgerly_model::LineRare::new(),
            },
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

#[test]
fn an_opening_bill_in_dollars_settled_at_another_rate_keeps_the_forex_gain() {
    let (_dir, mut api, usd) = books();
    // provenance: derived from the FAQ's example: $10,000 at 74.16 is 7,41,600.00; received at
    // 76 it is 7,60,000.00, and (76 - 74.16) x 10,000 = 18,400.00 is left Cr on the bill.
    ok(set(
        &mut api,
        vec![bill(
            "EXP/100",
            date!(2026 - 03 - 01),
            74_160_000,
            Some(dollars(usd, 10_000, "74.16")),
        )],
    ));
    ok(api.execute(Command::PostVoucher(receipt(
        "EXP/100",
        76_000_000,
        dollars(usd, 10_000, "76"),
    ))));
    let b = the_books(&api);
    let fx = ledgerly_engine::bills::forex_bills(&b, PARTY, date!(2026 - 04 - 30)).unwrap();
    assert_eq!(fx.len(), 1);
    assert_eq!(
        (fx[0].forex_open, fx[0].base_open),
        (Decimal::ZERO, Paise::new(-1_840_000))
    );
}

#[test]
fn an_opening_bill_whose_dollars_at_its_rate_are_not_its_rupees_is_refused() {
    let (_dir, mut api, usd) = books();
    // provenance: derived. $1,000 at 74.16 is 74,160.00, not 74,000.00.
    let why = refusal(set(
        &mut api,
        vec![bill(
            "EXP/101",
            date!(2026 - 02 - 10),
            7_400_000,
            Some(dollars(usd, 1000, "74.16")),
        )],
    ));
    assert!(why.contains("74160") && why.contains("74000"), "{why}");
}

#[test]
fn an_opening_bill_dated_on_or_after_the_day_the_books_begin_is_refused() {
    let (_dir, mut api, usd) = books();
    let why = refusal(set(
        &mut api,
        vec![bill(
            "EXP/101",
            date!(2026 - 04 - 01),
            7_416_000,
            Some(dollars(usd, 1000, "74.16")),
        )],
    ));
    assert!(
        why.contains("before the books begin on 1 Apr 2026"),
        "{why}"
    );
}

#[test]
fn two_opening_bills_of_one_name_are_refused() {
    let (_dir, mut api, _usd) = books();
    let why = refusal(set(
        &mut api,
        vec![
            bill("EXP/101", date!(2026 - 02 - 10), 10_000, None),
            bill("EXP/101", date!(2026 - 02 - 11), 20_000, None),
        ],
    ));
    assert!(why.contains("EXP/101"), "{why}");
}

#[test]
fn a_ledger_with_opening_bills_keeps_its_opening_and_its_bill_wise_tracking() {
    let (_dir, mut api, usd) = books();
    ok(set(
        &mut api,
        vec![bill(
            "EXP/101",
            date!(2026 - 02 - 10),
            7_416_000,
            Some(dollars(usd, 1000, "74.16")),
        )],
    ));
    let b = the_books(&api);
    let mut altered = b.masters.ledgers[&PARTY].clone();
    altered.opening = SignedAmount::dr(Paise::new(5_000_000));
    let why = refusal(api.execute(Command::AlterLedger(altered)));
    assert!(why.contains("made of its opening bills"), "{why}");
    let mut altered = b.masters.ledgers[&PARTY].clone();
    altered.bill_wise = None;
    let why = refusal(api.execute(Command::AlterLedger(altered)));
    assert!(why.contains("opening bills"), "{why}");
    // No bills removes the break-up and keeps the opening balance; the bill-wise ledger then has
    // an opening balance with no bills again, and its bills cannot be listed.
    ok(set(&mut api, Vec::new()));
    let b = the_books(&api);
    assert!(b.masters.opening_bills.is_empty());
    assert_eq!(
        b.masters.ledgers[&PARTY].opening,
        SignedAmount::dr(Paise::new(7_416_000))
    );
    assert!(api.open_bills(PARTY, date!(2026 - 04 - 01)).is_err());
}

#[test]
fn opening_bills_survive_reopening_the_company_file() {
    let (dir, mut api, usd) = books();
    ok(set(
        &mut api,
        vec![bill(
            "EXP/101",
            date!(2026 - 02 - 10),
            7_416_000,
            Some(dollars(usd, 1000, "74.16")),
        )],
    ));
    let before = the_books(&api).masters.opening_bills;
    drop(api);
    let path = dir.path().join("company.ledgerly");
    let api = Api::open(&path).unwrap();
    assert_eq!(the_books(&api).masters.opening_bills, before);
    assert_eq!(before[&PARTY].bills.len(), 1);
}

#[test]
fn an_opening_bill_that_a_voucher_settles_cannot_be_taken_away() {
    // derived: $10,000 of EXP/100 are received on 10 April. With the bill renamed, removed or made
    // $9,000 the receipt settles nothing, or more than there is, and no report of the party's
    // bills could be drawn. A second bill beside it changes nothing for the receipt.
    let (_dir, mut api, usd) = books();
    let day = date!(2026 - 03 - 01);
    let exp = |name: &str, amount: i64| {
        let paise = amount * 7_416;
        bill(name, day, paise, Some(dollars(usd, amount, "74.16")))
    };
    ok(set(&mut api, vec![exp("EXP/100", 10_000)]));
    ok(api.execute(Command::PostVoucher(receipt(
        "EXP/100",
        74_160_000,
        dollars(usd, 10_000, "74.16"),
    ))));
    for changed in [
        vec![exp("EXP/200", 10_000)],
        Vec::new(),
        vec![exp("EXP/100", 9_000)],
    ] {
        let why = refusal(set(&mut api, changed));
        assert!(why.contains("change that voucher first"), "{why}");
    }
    // A name is kept without the spaces round it, as the voucher gives it.
    ok(set(
        &mut api,
        vec![exp(" EXP/100 ", 10_000), exp("EXP/200", 500)],
    ));
    let b = the_books(&api);
    let open = ledgerly_engine::bills::open_bills(&b, PARTY, date!(2026 - 04 - 30)).unwrap();
    let names: Vec<&str> = open.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["EXP/200"]);
}

#[test]
fn an_opening_bills_due_date_ages_it_and_is_not_before_the_bill() {
    // derived: a bill of 1 March due on 31 March 2026 is an open bill with that due date.
    let (_dir, mut api, _usd) = books();
    let due_on = |due| OpeningBill {
        due_date: Some(due),
        ..bill("OB/1", date!(2026 - 03 - 01), 100_000, None)
    };
    let why = refusal(set(&mut api, vec![due_on(date!(2026 - 02 - 28))]));
    assert!(why.contains("before the bill's date"), "{why}");
    let due = date!(2026 - 03 - 31);
    ok(set(&mut api, vec![due_on(due)]));
    let b = the_books(&api);
    let open = ledgerly_engine::bills::open_bills(&b, PARTY, date!(2026 - 04 - 30)).unwrap();
    assert_eq!(open[0].due, Some(due));
}
