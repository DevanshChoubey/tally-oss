//! Round s26: currency masters through the API. A currency, its rates of exchange and a ledger
//! kept in it are saved, survive reopening the company file, and keep the projections in step
//! with the event log.
//!
//! Sources, read 2026-11-30: <https://help.tallysolutions.com/create-alter-or-delete-currencies/>,
//! <https://help.tallysolutions.com/set-up-forex-rates/> and the forex FAQ
//! <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>. All data
//! is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, CreatedId, CurrencyCommand};
use ledgerly_core::{CurrencyId, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount};
use ledgerly_engine::currency::DatedRates;
use ledgerly_model::{Currency, ForexAmount, LedgerCurrency, RateOfExchange, ReservedGroup};
use s23_fixture::{company_file, ok, plain};
use time::macros::date;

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

#[test]
fn a_currency_with_rates_and_a_ledger_kept_in_it_survive_reopening() {
    let (dir, mut api) = company_file();
    api.enable_projections().unwrap();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id, got {:?}", made.created);
    };
    ok(api.execute(Command::Currency(CurrencyCommand::SetRates {
        date: date!(2026 - 03 - 31),
        rates: vec![DatedRates {
            currency: id,
            standard: Some(rate("74.16")),
            selling: Some(rate("74")),
            buying: Some(rate("74.50")),
            tt_buying: None,
        }],
    })));
    let bank = LedgerId(90);
    ok(api.execute(Command::CreateLedger(plain(
        bank,
        "Dollar Account",
        ReservedGroup::BankAccounts,
    ))));
    // derived: $1,000 at 74.16 = 74,160.00.
    let mut altered = plain(bank, "Dollar Account", ReservedGroup::BankAccounts);
    altered.opening = SignedAmount::dr(Paise::new(7_416_000));
    let entry = LedgerCurrency {
        ledger: bank,
        currency: id,
        opening: Some(ForexAmount {
            currency: id,
            amount: Decimal::from(1000),
            rate: rate("74.16"),
        }),
    };
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(altered),
            currency: Some(entry),
        })),
    );
    let path = dir.path().join("company.ledgerly");
    drop(api);
    let api = Api::open(&path).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    let c = &books.masters.currencies[&id];
    assert_eq!(c.formal_name, "USD");
    assert_eq!(
        c.rates,
        vec![RateOfExchange {
            date: date!(2026 - 03 - 31),
            standard: Some(rate("74.16")),
            selling: Some(rate("74")),
            buying: Some(rate("74.50")),
            tt_buying: None,
        }]
    );
    assert_eq!(books.masters.ledger_currencies[&bank], entry);
    assert_eq!(
        books.masters.ledgers[&bank].opening,
        SignedAmount::dr(Paise::new(7_416_000))
    );
    assert!(api.verify().unwrap().is_ok());
    assert!(api.rebuild_check().unwrap().is_match());
}

#[test]
fn deleting_a_ledger_kept_in_a_currency_removes_its_currency_entry() {
    let (_dir, mut api) = company_file();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id");
    };
    let bank = LedgerId(90);
    let l = plain(bank, "Dollar Account", ReservedGroup::BankAccounts);
    ok(api.execute(Command::CreateLedger(l.clone())));
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(l),
            currency: Some(LedgerCurrency {
                ledger: bank,
                currency: id,
                opening: None,
            }),
        })),
    );
    ok(api.execute(Command::DeleteLedger(bank)));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    assert!(books.masters.ledger_currencies.is_empty());
    // With no ledger kept in it, the currency can go.
    ok(api.execute(Command::Currency(CurrencyCommand::Delete(id))));
}

#[test]
fn a_voucher_with_dollar_amounts_is_kept_through_reopening() {
    let (dir, mut api) = company_file();
    api.enable_projections().unwrap();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id");
    };
    let usd_bank = LedgerId(90);
    let bank = LedgerId(91);
    let l = plain(usd_bank, "Dollar Account", ReservedGroup::BankAccounts);
    ok(api.execute(Command::CreateLedger(l.clone())));
    ok(api.execute(Command::CreateLedger(plain(
        bank,
        "Rupee Account",
        ReservedGroup::BankAccounts,
    ))));
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(l),
            currency: Some(LedgerCurrency {
                ledger: usd_bank,
                currency: id,
                opening: None,
            }),
        })),
    );
    let forex = dollar_contra_forex(id);
    let v = dollar_contra(usd_bank, bank, forex.clone());
    ok(api.execute(Command::PostVoucher(v)));
    let path = dir.path().join("company.ledgerly");
    drop(api);
    let api = Api::open(&path).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    let kept: Vec<_> = books.vouchers.values().map(|v| v.forex.clone()).collect();
    assert_eq!(kept, vec![forex]);
    assert!(api.verify().unwrap().is_ok());
    assert!(api.rebuild_check().unwrap().is_match());
}

#[test]
fn a_cancelled_dollar_voucher_keeps_no_dollar_amounts_after_reopening() {
    let (dir, mut api) = company_file();
    api.enable_projections().unwrap();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id");
    };
    let (usd_bank, bank) = (LedgerId(90), LedgerId(91));
    let l = plain(usd_bank, "Dollar Account", ReservedGroup::BankAccounts);
    ok(api.execute(Command::CreateLedger(l.clone())));
    ok(api.execute(Command::CreateLedger(plain(
        bank,
        "Rupee Account",
        ReservedGroup::BankAccounts,
    ))));
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(l),
            currency: Some(LedgerCurrency {
                ledger: usd_bank,
                currency: id,
                opening: None,
            }),
        })),
    );
    let v = dollar_contra(usd_bank, bank, dollar_contra_forex(id));
    ok(api.execute(Command::PostVoucher(v)));
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    let vid = *books.vouchers.keys().next().unwrap();
    ok(api.execute(Command::CancelVoucher(vid)));
    let path = dir.path().join("company.ledgerly");
    drop(api);
    let mut api = Api::open(&path).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported");
    };
    assert_eq!(books.vouchers.get(&vid).unwrap().forex, Vec::new());
    assert!(api.rebuild_check().unwrap().is_match());
    // No voucher uses the dollar now; only the ledger kept in it blocks the delete.
    let refused = api.execute(Command::Currency(CurrencyCommand::Delete(id)));
    assert!(
        matches!(
            refused,
            Err(ledgerly_api::ApiError::Engine(
                ledgerly_engine::EngineError::InUseByMaster { .. }
            ))
        ),
        "{refused:?}"
    );
}

#[test]
fn the_home_late_bills_figure_does_not_count_a_dollar_bill_as_an_ordinary_one() {
    use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig};
    let (_dir, mut api) = company_file();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id");
    };
    let buyer = LedgerId(92);
    let mut l = plain(buyer, "Overseas Buyer", ReservedGroup::SundryDebtors);
    l.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api.execute(Command::CreateLedger(l)));
    // derived: $10,000 at 74.16 = 741,600.00.
    let mut v = dollar_contra(buyer, s23_fixture::SALES, Vec::new());
    v.type_id = s23_fixture::vtype(BaseVoucherKind::Journal);
    v.ledger_lines[0].amount = SignedAmount::dr(Paise::new(74_160_000));
    v.ledger_lines[1].amount = SignedAmount::cr(Paise::new(74_160_000));
    v.ledger_lines[0].bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: "E1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(Paise::new(74_160_000)),
    }]
    .into();
    let usd_10000 = ForexAmount {
        currency: id,
        amount: Decimal::from(10_000),
        rate: rate("74.16"),
    };
    v.forex = vec![
        ledgerly_model::LineForex {
            target: ledgerly_model::ForexTarget::Line(0),
            amount: usd_10000,
        },
        ledgerly_model::LineForex {
            target: ledgerly_model::ForexTarget::Bill(0, 0),
            amount: usd_10000,
        },
    ]
    .into();
    ok(api.execute(Command::PostVoucher(v)));
    let figures = api.home_figures(date!(2026 - 06 - 30)).unwrap();
    assert!(
        matches!(figures.receivables_overdue, Outcome::Unsupported(_)),
        "{:?}",
        figures.receivables_overdue
    );
}

fn dollar_contra_forex(id: CurrencyId) -> Vec<ledgerly_model::LineForex> {
    vec![ledgerly_model::LineForex {
        target: ledgerly_model::ForexTarget::Line(0),
        amount: ForexAmount {
            currency: id,
            amount: Decimal::from(100),
            rate: rate("80"),
        },
    }]
}

/// A contra from the rupee account to the dollar account carrying `forex`.
fn dollar_contra(
    usd_bank: LedgerId,
    bank: LedgerId,
    forex: Vec<ledgerly_model::LineForex>,
) -> ledgerly_model::Voucher {
    use ledgerly_model::{BaseVoucherKind, LedgerLine, Voucher};
    let line = |ledger, amount| LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    };
    // derived: $100 at 80 = 8,000.00.
    Voucher {
        id: ledgerly_core::VoucherId(0),
        type_id: s23_fixture::vtype(BaseVoucherKind::Contra),
        number: None,
        series: None,
        date: date!(2026 - 05 - 01),
        supply_date: None,
        payment_date: None,
        status: ledgerly_model::VoucherStatus::Regular,
        mode: ledgerly_model::VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(usd_bank, SignedAmount::dr(Paise::new(800_000))),
            line(bank, SignedAmount::cr(Paise::new(800_000))),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: std::collections::BTreeMap::new().into(),
        price_level: None,
        forex: forex.into(),
        additional_costs: Vec::new().into(),
    }
}

/// The currency FAQ, "How to Specify Opening Balance of ledger configured with foreign
/// currency?" (read 2026-11-30): the currency's rate is entered "as on 31-Mar-2021" for books
/// beginning 1-Apr-2021, and "the rate of exchange provided in the currency master as on the date
/// previous to the Books beginning from date" should be the same as the rate of the ledger's
/// opening balance. A ledger's opening at another rate, or with no rate in the master that day,
/// is refused.
///
/// Seen failing (2026-11-30): both openings were saved.
// provenance: derived: the books begin 1 Apr 2026, so the day before is 31 Mar 2026; $1,000 at
// 80 = 80,000.00, but the master's rates that day are 74.16, 74 and 74.50.
#[test]
fn an_opening_at_a_rate_other_than_the_masters_on_the_day_before_the_books_begin_is_refused() {
    let (_dir, mut api) = company_file();
    let made = ok(api.execute(Command::Currency(CurrencyCommand::Create(usd()))));
    let Some(CreatedId::Currency(id)) = made.created else {
        panic!("expected a currency id");
    };
    let bank = LedgerId(90);
    ok(api.execute(Command::CreateLedger(plain(
        bank,
        "Dollar Account",
        ReservedGroup::BankAccounts,
    ))));
    let attempt = |api: &mut Api| {
        let mut altered = plain(bank, "Dollar Account", ReservedGroup::BankAccounts);
        altered.opening = SignedAmount::dr(Paise::new(8_000_000));
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(altered),
            currency: Some(LedgerCurrency {
                ledger: bank,
                currency: id,
                opening: Some(ForexAmount {
                    currency: id,
                    amount: Decimal::from(1000),
                    rate: rate("80"),
                }),
            }),
        }))
    };
    // No rate in the master on 31 Mar 2026.
    let none = attempt(&mut api);
    assert!(none.is_err(), "saved with no rate: {none:?}");
    ok(api.execute(Command::Currency(CurrencyCommand::SetRates {
        date: date!(2026 - 03 - 31),
        rates: vec![DatedRates {
            currency: id,
            standard: Some(rate("74.16")),
            selling: Some(rate("74")),
            buying: Some(rate("74.50")),
            tt_buying: None,
        }],
    })));
    let other = attempt(&mut api);
    let Err(e) = other else {
        panic!("saved at another rate: {other:?}");
    };
    assert!(e.to_string().contains("31 Mar 2026"), "{e}");
}
