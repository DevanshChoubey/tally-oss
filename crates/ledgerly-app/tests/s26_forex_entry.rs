//! S26: an amount in a foreign currency typed on a voucher line, `$500 @ 82`.
//!
//! Source, read 2026-11-30:
//! <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>: the
//! amount is typed "along with the foreign currency symbol" and then the rate of exchange against
//! the base currency; its worked figures read as amount, rate, base amount ("$602.34 @ INR
//! 74.16" is INR 44,669.53). Ledgers can be kept in a currency; bill-wise details stay on
//! base-currency ledgers, with the bill amounts in the foreign currency.
//!
//! Provenance: `derived` by hand from those rules, next to each assertion.
//!
//! Seen failing (2026-11-30): the six draft tests, after only `DraftError::Forex` was added, on
//! behaviour (`$` refused as a bad character, or `Ok` where a refusal was expected). The screen
//! test `enter_on_a_foreign_amount_keeps_it_and_the_contra_posts` failed with the amount text
//! rewritten to "41000.00" on Enter (the dollars and the rate lost), as the app capture
//! `contra.forex` showed; `submit_amount` now keeps a foreign amount as typed.
//!
//! The payment tests (2026-11-30): `a_payment_puts_the_foreign_amount_on_the_particular_not_the_account`
//! passed on its first run (it pins the line index of a single-entry particular). The two
//! account tests failed first: a Dollar Account as the account of a payment was refused with
//! "type its amount in US Dollar", though the account line has no amount field to type one in,
//! and particulars at two rates were not refused. The account line now takes the particulars'
//! total in its currency at their one rate.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_app::screens::voucher_entry::{
    DraftError, DraftRow, EntryKind, LedgerRef, VoucherDraft, eval_amount,
};
use ledgerly_core::{
    CurrencyId, Decimal, DrCr, FinancialYear, GroupId, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, VoucherTypeId,
};
use ledgerly_model::{
    Address, BillRefKind, BillWiseConfig, Books, Company, Currency, EntityKind, Features,
    ForexAmount, ForexTarget, Group, Ledger, LedgerCurrency, LineForex, Masters,
    NegativeStockPolicy, Voucher,
};
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const DOLLAR: LedgerId = LedgerId(2);
const PARTY: LedgerId = LedgerId(3);
const SALES: LedgerId = LedgerId(4);
const USD: CurrencyId = CurrencyId(1);
const GROUP: GroupId = GroupId(1);
const JOURNAL: VoucherTypeId = VoucherTypeId(1);

fn ledger(id: LedgerId, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GROUP),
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

/// Cash and sales in rupees, a Dollar Account kept in USD and a bill-wise party in rupees.
fn books() -> Books {
    let mut masters = Masters::default();
    masters.groups.insert(
        GROUP,
        Group {
            ineligible_itc: None,
            id: GROUP,
            name: "Current Assets".to_owned(),
            aliases: Vec::new(),
            parent: None,
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            tally: None,
        },
    );
    let mut party = ledger(PARTY, "Gulf Agro Imports");
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    for l in [
        ledger(CASH, "Cash"),
        ledger(DOLLAR, "Dollar Account"),
        party,
        ledger(SALES, "Export sales"),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    masters.currencies.insert(
        USD,
        Currency {
            id: USD,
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
        },
    );
    masters.ledger_currencies.insert(
        DOLLAR,
        LedgerCurrency {
            ledger: DOLLAR,
            currency: USD,
            opening: None,
        },
    );
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: ledgerly_core::CompanyId(1),
            name: "Test Exports".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn row(ledger: LedgerId, side: DrCr, amount: &str) -> DraftRow {
    DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger)),
        ledger_text: String::new(),
        side,
        amount_text: amount.to_owned(),
        ..DraftRow::empty(DrCr::Dr)
    }
}

fn journal(rows: Vec<DraftRow>) -> VoucherDraft {
    VoucherDraft {
        status: ledgerly_model::VoucherStatus::Regular,
        type_id: JOURNAL,
        kind: EntryKind::Journal,
        date_text: "12-11".to_owned(),
        narration: String::new(),
        rows,
        mode_text: String::new(),
        inst_no_text: String::new(),
        inst_date_text: String::new(),
        double_entry: false,
        number_text: String::new(),
        number_prefill: None,
        registration: ledgerly_app::screens::gstin_choice::GstinChoice::default(),
    }
}

fn build(d: &VoucherDraft) -> Result<Voucher, DraftError> {
    let b = books();
    d.build_voucher(&b.masters, fy(), b.company.books_begin)
        .map(|o| match o {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
        })
}

fn usd(amount: &str, rate: &str) -> ForexAmount {
    ForexAmount {
        currency: USD,
        amount: amount.parse::<Decimal>().unwrap(),
        rate: Rate(rate.parse::<Decimal>().unwrap()),
    }
}

#[test]
fn a_foreign_amount_is_worth_its_amount_times_the_rate() {
    // derived: 500 x 82 = 41,000.00; the FAQ's 602.34 x 74.16 = 44,669.5344, shown as 44,669.53.
    assert_eq!(eval_amount("$500 @ 82"), Ok(Paise::new(4_100_000)));
    assert_eq!(eval_amount("$ 602.34 @ 74.16"), Ok(Paise::new(4_466_953)));
}

#[test]
fn a_foreign_amount_needs_its_rate() {
    // derived: the FAQ asks for the rate of exchange after the amount; no page says which rate a
    // voucher fills in, so an amount without one is not valued.
    let err = eval_amount("$500").unwrap_err();
    assert!(err.to_string().contains("rate"), "{err}");
}

#[test]
fn the_voucher_carries_the_foreign_amount_of_the_line() {
    // derived: Dollar Account Dr $500 at 82 = 41,000.00 against Cash Cr 41,000.00; the voucher
    // keeps the $500 at 82 on line 0.
    let v = build(&journal(vec![
        row(DOLLAR, DrCr::Dr, "$500 @ 82"),
        row(CASH, DrCr::Cr, "41000"),
    ]))
    .unwrap();
    assert_eq!(
        v.ledger_lines[0].amount,
        SignedAmount::dr(Paise::new(4_100_000))
    );
    assert_eq!(
        v.rare.forex,
        vec![LineForex {
            target: ForexTarget::Line(0),
            amount: usd("500", "82"),
        }]
    );
}

#[test]
fn a_symbol_no_currency_has_is_refused_by_line() {
    let err = build(&journal(vec![
        row(CASH, DrCr::Dr, "\u{20ac}100 @ 90"),
        row(SALES, DrCr::Cr, "9000"),
    ]))
    .unwrap_err();
    assert!(matches!(&err, DraftError::Forex { line: 1, .. }), "{err:?}");
    assert!(err.to_string().contains('\u{20ac}'), "{err}");
}

#[test]
fn a_ledger_kept_in_a_currency_takes_its_amount_in_it() {
    // derived: the Dollar Account is kept in USD, so a plain rupee amount on it is refused.
    let err = build(&journal(vec![
        row(DOLLAR, DrCr::Dr, "41000"),
        row(CASH, DrCr::Cr, "41000"),
    ]))
    .unwrap_err();
    assert!(matches!(&err, DraftError::Forex { line: 1, .. }), "{err:?}");
    assert!(err.to_string().contains("USD"), "{err}");
}

#[test]
fn the_bill_of_a_foreign_line_takes_the_foreign_amount() {
    // derived: Gulf Agro Imports Dr $1,000 at 83 = 83,000.00, bill-wise details accepted with
    // nothing typed: the whole line is one On Account reference, and that reference carries the
    // $1,000 at 83 (bill amounts in the foreign currency, adding up to the line's).
    let mut party = row(PARTY, DrCr::Dr, "$1000 @ 83");
    party.bills_done = true;
    let v = build(&journal(vec![party, row(SALES, DrCr::Cr, "83000")])).unwrap();
    assert_eq!(v.ledger_lines[0].bills.len(), 1);
    assert_eq!(v.ledger_lines[0].bills[0].kind, BillRefKind::OnAccount);
    assert_eq!(
        v.rare.forex,
        vec![
            LineForex {
                target: ForexTarget::Line(0),
                amount: usd("1000", "83"),
            },
            LineForex {
                target: ForexTarget::Bill(0, 0),
                amount: usd("1000", "83"),
            },
        ]
    );
}

/// The forex sample company, saved under the test's own temporary folder.
fn forex_sample(name: &str) -> ledgerly_api::Api {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s26_forex_entry");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    ledgerly_sample::forex::create_with_forex(
        &path,
        ledgerly_core::Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

#[test]
fn enter_on_a_foreign_amount_keeps_it_and_the_contra_posts() {
    // derived: F4, Dollar Account (kept in USD) Dr $500 at 82 = 41,000.00, then Saptagiri Cr
    // 41,000.00. Enter on the amount moves on but keeps the amount as typed in dollars, so the
    // voucher carries $500 at 82 on line 0 and the engine posts it.
    use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
    use ledgerly_model::BaseVoucherKind;
    let mut api = forex_sample("contra");
    let b = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let contra = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Contra)
        .unwrap()
        .id;
    let mut s = match VoucherEntryScreen::open(&b, contra, fy(), date!(2026 - 11 - 20)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.set_ledger_text(0, "Dollar Account");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Amount(0), "{:?}", s.error_text());
    s.set_amount_text(0, "$500 @ 82");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    assert_eq!(s.draft().rows[0].amount_text, "$500 @ 82");
    s.set_ledger_text(1, "Saptagiri Commercial Bank");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Amount(1), "{:?}", s.error_text());
    s.set_amount_text(1, "41000");
    s.submit(&b.masters);
    // Round s32: the bank line's bank details open after its amount; the type is required.
    assert_eq!(s.focus(), Field::BankMode(1), "{:?}", s.error_text());
    "Other".clone_into(&mut s.draft_mut().rows[1].bank.mode);
    s.submit(&b.masters);
    s.submit(&b.masters);
    s.submit(&b.masters);
    let v = match s
        .draft()
        .build_voucher(&b.masters, fy(), b.company.books_begin)
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(
        v.ledger_lines[1].amount,
        SignedAmount::cr(Paise::new(4_100_000))
    );
    let dollar = b.masters.currencies.values().next().unwrap().id;
    assert_eq!(
        v.rare.forex,
        vec![LineForex {
            target: ForexTarget::Line(0),
            amount: ForexAmount {
                currency: dollar,
                amount: "500".parse::<Decimal>().unwrap(),
                rate: Rate("82".parse::<Decimal>().unwrap()),
            },
        }]
    );
    match api.execute(ledgerly_api::Command::PostVoucher(v)).unwrap() {
        Outcome::Value(r) => assert!(r.posted.is_some()),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn payment(rows: Vec<DraftRow>) -> VoucherDraft {
    VoucherDraft {
        kind: EntryKind::Payment,
        ..journal(rows)
    }
}

/// The account line of a single-entry voucher has no amount of its own.
fn account(ledger: LedgerId) -> DraftRow {
    DraftRow {
        ledger: Some(LedgerRef::Chosen(ledger)),
        ledger_text: String::new(),
        side: DrCr::Cr,
        amount_text: String::new(),
        ..DraftRow::empty(DrCr::Cr)
    }
}

#[test]
fn a_payment_puts_the_foreign_amount_on_the_particular_not_the_account() {
    // derived: Cash pays Gulf Agro Imports $100 at 80 = 8,000.00; the particular is line 1, its
    // one bill (On Account) bill 0, and the cash account line 0 carries no foreign amount.
    let mut party = row(PARTY, DrCr::Dr, "$100 @ 80");
    party.bills_done = true;
    let v = build(&payment(vec![account(CASH), party])).unwrap();
    assert_eq!(v.ledger_lines[0].ledger, CASH);
    assert_eq!(
        v.rare.forex,
        vec![
            LineForex {
                target: ForexTarget::Line(1),
                amount: usd("100", "80"),
            },
            LineForex {
                target: ForexTarget::Bill(1, 0),
                amount: usd("100", "80"),
            },
        ]
    );
}

#[test]
fn an_account_kept_in_a_currency_takes_the_particulars_foreign_total() {
    // derived: the Dollar Account (kept in USD) pays $60 at 80 and $40 at 80 of export sales
    // returns: the account line is $100 at 80 = 4,800.00 + 3,200.00 = 8,000.00.
    let v = build(&payment(vec![
        account(DOLLAR),
        row(SALES, DrCr::Dr, "$60 @ 80"),
        row(CASH, DrCr::Dr, "$40 @ 80"),
    ]))
    .unwrap();
    assert_eq!(
        v.ledger_lines[0].amount,
        SignedAmount::cr(Paise::new(800_000))
    );
    assert!(
        v.rare.forex.contains(&LineForex {
            target: ForexTarget::Line(0),
            amount: usd("100", "80"),
        }),
        "{:?}",
        v.rare.forex
    );
}

#[test]
fn an_account_kept_in_a_currency_refuses_particulars_in_rupees_or_at_two_rates() {
    // derived: the account's amount in USD is the particulars' total only when every one is in
    // USD at one rate; otherwise there is no one rate for the account line.
    for second in ["3200", "$40 @ 81"] {
        let err = build(&payment(vec![
            account(DOLLAR),
            row(SALES, DrCr::Dr, "$60 @ 80"),
            row(CASH, DrCr::Dr, second),
        ]))
        .unwrap_err();
        assert!(matches!(&err, DraftError::Forex { line: 1, .. }), "{err:?}");
        assert!(err.to_string().contains("one rate"), "{err}");
    }
}
