//! Round s26: the forex gain or loss on bills and ledgers in a foreign currency, and the journal
//! that adjusts it.
//!
//! Provenance: the currency FAQ
//! (<https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>, read
//! 2026-11-30):
//! - realised: "a purchase voucher as of 1-June-21 of $100 with exchange rate of Rs 77/$", paid
//!   on 2-June-21 at Rs 78/$: "the Realised Forex Loss is Rs. 100", shown in the Ledger Forex
//!   Gain/Loss Statement on the date 1-Jun-2021;
//! - unrealised: purchases of $100 on 1-Jul-2021 at Rs 70/$ and of $100 on 5-Jul-2021 at Rs 75/$,
//!   against a Forex Rate of Rs 75/$: 500 on the first ("[$100@Rs.75/$ – $100@Rs.70/$]") and NIL
//!   on the second; the columns are Date, Particulars, Forex Amount, Rate of Exchange, Forex Rate
//!   and Forex Gain/Loss;
//! - a $10,000 sale at 74.16 received at 76 leaves 18,400 of Forex Gain/Loss.
//!
//! The forex adjustment journal (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>,
//! read 2026-11-30) moves the difference to a forex gain/loss ledger under Indirect Expenses or
//! Indirect Income; "the adjusted amount will not be displayed in the Balance sheet".
//!
//! The Forex Gain/Loss column is the entry the adjustment journal makes on the forex gain/loss
//! ledger: Dr is a loss, Cr a gain. The FAQ's realised example calls the purchase paid at a higher
//! rate a loss and its unrealised example calls the purchase revalued at a higher rate a gain; both
//! raise what is owed, so this program shows both as Dr (a loss). Every expected figure is
//! `derived` by hand; the working is next to it.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::{Date, Outcome, Period, SignedAmount, VoucherId};
use ledgerly_engine::bills::{forex_bills, open_bills};
use ledgerly_engine::vouchers::post_voucher;
use ledgerly_model::{BillRefKind, Books, LedgerCurrency, Scenario, Voucher};
use ledgerly_reports::forex::{forex_adjustment, forex_gain_loss, forex_rate};
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, ForexReport, Report, ReportFilter, ReportKind, ReportParams, RowKind,
};
use s26_fixture::{
    BANK, CREDITOR, DEBTOR, FOREX, PURCHASE, SALES, T_JOURNAL, T_PAYMENT, T_PURCHASE, T_RECEIPT,
    T_SALES, USD, USD_BANK, bill, books_with_usd, dec, fx, line, on_bill, on_line, paise, rate,
    rates, voucher, with_voucher,
};
use time::macros::date;

/// Column of the Forex Gain/Loss figure.
const GAIN_LOSS: usize = 4;

fn dr(p: i64) -> SignedAmount {
    SignedAmount::dr(paise(p))
}

fn cr(p: i64) -> SignedAmount {
    SignedAmount::cr(paise(p))
}

fn posts(v: Voucher, books: &Books) -> Books {
    match post_voucher(v.clone(), books).unwrap() {
        Outcome::Value(_) => with_voucher(books.clone(), v),
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn purchase(id: u64, on: Date, name: &str, at: &str, base: i64) -> Voucher {
    let mut v = voucher(
        id,
        T_PURCHASE,
        on,
        vec![
            line(
                CREDITOR,
                cr(base),
                vec![bill(BillRefKind::New, name, cr(base))],
            ),
            line(PURCHASE, dr(base), Vec::new()),
        ],
    );
    v.party = Some(CREDITOR);
    v.rare.forex = vec![on_line(0, fx("100", at)), on_bill(0, 0, fx("100", at))].into();
    v
}

/// The FAQ's unrealised example, with a Standard Rate of 75 on 31-Jul-2021.
fn unrealised_books() -> Books {
    let b = books_with_usd(vec![
        rates(date!(2021 - 04 - 01), Some("70"), None, None),
        rates(date!(2021 - 07 - 31), Some("75"), None, None),
    ]);
    // derived: $100 at 70 = 7,000.00; $100 at 75 = 7,500.00.
    let b = posts(purchase(1, date!(2021 - 07 - 01), "P1", "70", 700_000), &b);
    posts(purchase(2, date!(2021 - 07 - 05), "P2", "75", 750_000), &b)
}

/// The FAQ's realised example: $100 bought at 77 on 1-Jun-2021, paid at 78 on 2-Jun-2021.
fn realised_books() -> Books {
    let b = books_with_usd(vec![rates(date!(2021 - 04 - 01), Some("77"), None, None)]);
    // derived: $100 at 77 = 7,700.00; $100 at 78 = 7,800.00.
    let b = posts(purchase(1, date!(2021 - 06 - 01), "S1", "77", 770_000), &b);
    let mut payment = voucher(
        2,
        T_PAYMENT,
        date!(2021 - 06 - 02),
        vec![
            line(
                CREDITOR,
                dr(780_000),
                vec![bill(BillRefKind::Against, "S1", dr(780_000))],
            ),
            line(BANK, cr(780_000), Vec::new()),
        ],
    );
    payment.rare.forex = vec![on_line(0, fx("100", "78")), on_bill(0, 0, fx("100", "78"))].into();
    posts(payment, &b)
}

/// The FAQ's export: $10,000 sold at 74.16 and received at 76.
fn export_books() -> Books {
    let b = books_with_usd(vec![rates(
        date!(2021 - 04 - 01),
        Some("74.16"),
        None,
        None,
    )]);
    // derived: $10,000 at 74.16 = 741,600.00; at 76 = 760,000.00.
    let mut sale = voucher(
        1,
        T_SALES,
        date!(2021 - 05 - 01),
        vec![
            line(
                DEBTOR,
                dr(74_160_000),
                vec![bill(BillRefKind::New, "E1", dr(74_160_000))],
            ),
            line(SALES, cr(74_160_000), Vec::new()),
        ],
    );
    sale.party = Some(DEBTOR);
    sale.rare.forex = vec![
        on_line(0, fx("10000", "74.16")),
        on_bill(0, 0, fx("10000", "74.16")),
    ]
    .into();
    let b = posts(sale, &b);
    let mut receipt = voucher(
        2,
        T_RECEIPT,
        date!(2021 - 05 - 20),
        vec![
            line(BANK, dr(76_000_000), Vec::new()),
            line(
                DEBTOR,
                cr(76_000_000),
                vec![bill(BillRefKind::Against, "E1", cr(76_000_000))],
            ),
        ],
    );
    receipt.rare.forex = vec![
        on_line(1, fx("10000", "76")),
        on_bill(1, 0, fx("10000", "76")),
    ]
    .into();
    posts(receipt, &b)
}

fn params(kind: ForexReport, as_of: Date) -> ReportParams {
    ReportParams {
        kind: ReportKind::Forex(kind),
        period: Period::new(date!(2021 - 04 - 01), as_of).unwrap(),
        as_of,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn report(books: &Books, kind: ForexReport, as_of: Date) -> Report {
    match forex_gain_loss(books, &params(kind, as_of)).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn bill_row<'a>(r: &'a Report, name: &str) -> &'a [Cell] {
    &r.rows
        .iter()
        .find(|row| row.kind == RowKind::Bill && row.label == name)
        .unwrap_or_else(|| panic!("no bill row {name} in {r:?}"))
        .cells
}

// The FAQ's order for the rate of the unadjusted forex gain/loss (currency FAQ, "Determining
// Rate of Exchange", read 2026-11-30): the Standard Rate on the date, then the buying voucher rate,
// the buying specified rate, the selling voucher rate, the selling specified rate.

#[test]
fn without_a_standard_rate_the_buying_specified_rate_is_used_when_no_voucher_has_a_rate() {
    // derived: no voucher in dollars, so neither voucher rate exists; the next in the order is
    // the buying specified rate, 74.50.
    let b = books_with_usd(vec![rates(
        date!(2021 - 07 - 31),
        None,
        Some("74"),
        Some("74.50"),
    )]);
    assert_eq!(
        forex_rate(&b, USD, date!(2021 - 07 - 31)),
        Outcome::Value(rate("74.50"))
    );
}

#[test]
fn without_a_standard_or_buying_rate_the_selling_specified_rate_is_used() {
    // derived: no voucher rates and no buying specified rate: the selling specified rate, 74.
    let b = books_with_usd(vec![rates(date!(2021 - 07 - 31), None, Some("74"), None)]);
    assert_eq!(
        forex_rate(&b, USD, date!(2021 - 07 - 31)),
        Outcome::Value(rate("74"))
    );
}

#[test]
fn a_voucher_rate_that_may_come_first_is_not_guessed() {
    // The buying voucher rate comes before the specified rates, and the help does not say which
    // voucher gives it, so with dollar vouchers on the books the rate is not worked out.
    let mut b = unrealised_books();
    b.masters.currencies.get_mut(&USD).unwrap().rates = vec![rates(
        date!(2021 - 07 - 30),
        None,
        Some("74"),
        Some("74.50"),
    )];
    match forex_rate(&b, USD, date!(2021 - 07 - 30)) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher rate"), "{u:?}"),
        Outcome::Value(r) => panic!("expected Unsupported, got {r:?}"),
    }
}

#[test]
fn a_bill_settled_in_full_in_its_currency_is_listed_with_what_is_left() {
    let bills = forex_bills(&export_books(), DEBTOR, date!(2021 - 05 - 31)).unwrap();
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].name, "E1");
    assert_eq!(bills[0].currency, USD);
    assert_eq!(bills[0].forex_open, dec("0"));
    // derived: 741,600.00 Dr less 760,000.00 Cr = 18,400.00 Cr.
    assert_eq!(bills[0].base_open, cr(1_840_000).to_signed().unwrap());
    assert_eq!(bills[0].rate, Some(rate("74.16")));
}

#[test]
fn the_rate_for_a_date_is_the_standard_rate_entered_for_that_date() {
    let b = unrealised_books();
    assert_eq!(
        forex_rate(&b, USD, date!(2021 - 07 - 31)),
        Outcome::Value(rate("75"))
    );
    match forex_rate(&b, USD, date!(2021 - 07 - 30)) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Standard Rate"), "{u:?}"),
        Outcome::Value(r) => panic!("expected Unsupported, got {r:?}"),
    }
}

#[test]
fn the_faq_unrealised_purchases_show_500_on_the_first_and_nil_on_the_second() {
    let r = report(
        &unrealised_books(),
        ForexReport::Unadjusted,
        date!(2021 - 07 - 31),
    );
    // derived: P1 owes $100, 7,000.00 in the books and 7,500.00 at 75: what is owed rises by
    // 500.00, so the forex gain/loss ledger takes 500.00 Dr.
    let p1 = bill_row(&r, "P1");
    assert_eq!(p1[0], Cell::Date(date!(2021 - 07 - 01)));
    assert_eq!(p1[GAIN_LOSS], Cell::Amount(dr(50_000)));
    // derived: P2 is 7,500.00 in the books and at 75: nil.
    assert_eq!(bill_row(&r, "P2")[GAIN_LOSS], Cell::Amount(dr(0)));
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(dr(50_000)));
}

#[test]
fn an_open_bill_with_no_standard_rate_on_the_date_is_unsupported() {
    match forex_gain_loss(
        &unrealised_books(),
        &params(ForexReport::Unadjusted, date!(2021 - 07 - 30)),
    )
    .unwrap()
    {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Standard Rate"), "{u:?}"),
        Outcome::Value(r) => panic!("expected Unsupported, got {r:?}"),
    }
}

#[test]
fn the_faq_realised_loss_is_100_under_the_bill_date() {
    // No Standard Rate is entered for 30-Jun-2021: a bill settled in full needs none.
    let r = report(
        &realised_books(),
        ForexReport::Ledger(CREDITOR),
        date!(2021 - 06 - 30),
    );
    // derived: 7,700.00 Cr less 7,800.00 Dr leaves 100.00 Dr on the bill; moving it to the
    // forex gain/loss ledger is 100.00 Dr there, the FAQ's Realised Forex Loss of Rs. 100.
    let s1 = bill_row(&r, "S1");
    assert_eq!(s1[0], Cell::Date(date!(2021 - 06 - 01)));
    assert_eq!(s1[GAIN_LOSS], Cell::Amount(dr(10_000)));
}

#[test]
fn the_faq_export_received_at_a_higher_rate_is_a_gain_of_18400() {
    let r = report(
        &export_books(),
        ForexReport::Unadjusted,
        date!(2021 - 05 - 31),
    );
    // derived: (76 - 74.16) x 10,000 = 18,400.00 left Cr on the bill; moving it is 18,400.00 Cr
    // on the forex gain/loss ledger, a gain.
    assert_eq!(bill_row(&r, "E1")[GAIN_LOSS], Cell::Amount(cr(1_840_000)));
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(cr(1_840_000)));
}

#[test]
fn the_ledger_statement_lists_only_that_ledgers_bills() {
    let b = export_books();
    let r = report(&b, ForexReport::Ledger(CREDITOR), date!(2021 - 05 - 31));
    assert!(r.rows.iter().all(|row| row.kind != RowKind::Bill), "{r:?}");
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(dr(0)));
}

fn dollar_bank_books() -> Books {
    let mut b = books_with_usd(vec![
        rates(date!(2021 - 04 - 01), Some("80"), None, None),
        rates(date!(2021 - 05 - 31), Some("75"), None, None),
    ]);
    b.masters.ledger_currencies.insert(
        USD_BANK,
        LedgerCurrency {
            ledger: USD_BANK,
            currency: USD,
            opening: None,
        },
    );
    // derived: $100 at 80 = 8,000.00.
    let mut v = voucher(
        1,
        T_JOURNAL,
        date!(2021 - 05 - 01),
        vec![
            line(USD_BANK, dr(800_000), Vec::new()),
            line(BANK, cr(800_000), Vec::new()),
        ],
    );
    v.rare.forex = vec![on_line(0, fx("100", "80"))].into();
    posts(v, &b)
}

#[test]
fn a_ledger_kept_in_dollars_is_valued_at_the_standard_rate() {
    let r = report(
        &dollar_bank_books(),
        ForexReport::Unadjusted,
        date!(2021 - 05 - 31),
    );
    // derived: $100 is 8,000.00 in the books and 7,500.00 at 75: the account is worth 500.00
    // less, so the forex gain/loss ledger takes 500.00 Dr.
    let row = r
        .rows
        .iter()
        .find(|row| row.kind == RowKind::Ledger && row.label == "Dollar Bank")
        .unwrap();
    assert_eq!(row.cells[GAIN_LOSS], Cell::Amount(dr(50_000)));
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(dr(50_000)));
}

fn adjusted(books: &Books, as_of: Date) -> Books {
    let mut v = match forex_adjustment(books, as_of, VoucherId(99), T_JOURNAL, FOREX).unwrap() {
        Outcome::Value(Some(v)) => v,
        other @ (Outcome::Value(None) | Outcome::Unsupported(_)) => {
            panic!("expected a journal, got {other:?}")
        }
    };
    // The draft has no number; the fixture's journal is numbered by hand, as the entry screen
    // would ask.
    v.number = Some("99".to_owned().into());
    posts(v, books)
}

#[test]
fn the_adjustment_journal_moves_the_realised_gain_to_the_forex_ledger() {
    let as_of = date!(2021 - 05 - 31);
    let b = adjusted(&export_books(), as_of);
    let journal = &b.vouchers.get(&VoucherId(99)).unwrap();
    let forex_line = journal
        .ledger_lines
        .iter()
        .find(|l| l.ledger == FOREX)
        .unwrap();
    // derived: the 18,400.00 Cr left on the bill goes Cr to the forex gain/loss ledger.
    assert_eq!(forex_line.amount, cr(1_840_000));
    assert_eq!(open_bills(&b, DEBTOR, as_of).unwrap(), Vec::new());
    let r = report(&b, ForexReport::Unadjusted, as_of);
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(dr(0)));
}

#[test]
fn the_adjustment_journal_revalues_open_bills_and_dollar_ledgers() {
    let as_of = date!(2021 - 07 - 31);
    let b = adjusted(&unrealised_books(), as_of);
    let forex_line = b
        .vouchers
        .get(&VoucherId(99))
        .unwrap()
        .ledger_lines
        .iter()
        .find(|l| l.ledger == FOREX)
        .unwrap()
        .amount;
    // derived: 500.00 Dr on P1, nil on P2.
    assert_eq!(forex_line, dr(50_000));
    let r = report(&b, ForexReport::Unadjusted, as_of);
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(dr(0)));
    // derived: P1 is now 7,500.00 Cr in the books, $100 at 75.
    let p1 = open_bills(&b, CREDITOR, as_of)
        .unwrap()
        .into_iter()
        .find(|o| o.name == "P1")
        .unwrap();
    assert_eq!(p1.open, cr(750_000));

    let as_of = date!(2021 - 05 - 31);
    let b = adjusted(&dollar_bank_books(), as_of);
    let r = report(&b, ForexReport::Unadjusted, as_of);
    assert_eq!(r.totals[GAIN_LOSS], Cell::Amount(dr(0)));
}

#[test]
fn nothing_to_adjust_gives_no_journal() {
    let b = books_with_usd(Vec::new());
    assert_eq!(
        forex_adjustment(&b, date!(2021 - 05 - 31), VoucherId(99), T_JOURNAL, FOREX).unwrap(),
        Outcome::Value(None)
    );
}

// The Balance Sheet: "such differences appear as Unadjusted Forex Gain/Loss in the Balance
// Sheet", and "the adjusted amount will not be displayed in the Balance sheet as it gets
// transferred to Profit and Loss Account"
// (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30). Where on
// the sheet the line stands is not documented; it is a top-level line on the side of its balance.

const FOREX_LINE: &str = "Unadjusted Forex Gain/Loss";

/// `books` with the postings of its vouchers, as the store projects them.
fn with_postings(mut books: Books) -> Books {
    books.postings = books
        .vouchers
        .values()
        .flat_map(|v| {
            v.ledger_lines.iter().map(|l| ledgerly_model::Posting {
                voucher: v.id,
                date: v.date,
                ledger: l.ledger,
                amount: l.amount,
                status: v.status,
                type_id: v.type_id,
            })
        })
        .collect();
    books
}

fn sheet_params(as_of: Date, scenario: Scenario) -> ReportParams {
    ReportParams {
        kind: ReportKind::BalanceSheet,
        scenario,
        detail: Detail::Detailed,
        ..params(ForexReport::Unadjusted, as_of)
    }
}

fn sheet(books: &Books, as_of: Date) -> Outcome<Report> {
    ledgerly_reports::balance_sheet::balance_sheet(
        &with_postings(books.clone()),
        &sheet_params(as_of, Scenario::Actual),
        &Outcome::Value(Vec::new()),
    )
    .unwrap()
}

fn row<'a>(r: &'a Report, label: &str) -> Option<&'a [Cell]> {
    r.rows
        .iter()
        .find(|row| row.label == label)
        .map(|row| row.cells.as_slice())
}

#[test]
fn the_balance_sheet_shows_the_realised_gain_as_unadjusted_forex_gain_loss() {
    let Outcome::Value(r) = sheet(&export_books(), date!(2021 - 05 - 31)) else {
        panic!("balance sheet unsupported");
    };
    // derived: the 18,400.00 Cr left on the buyer's bill is the Forex Gain/Loss report's total
    // (18,400.00 Cr), shown as a credit, on the liabilities side.
    assert_eq!(
        row(&r, FOREX_LINE).unwrap(),
        &[Cell::Amount(cr(1_840_000)), Cell::Empty]
    );
    // derived: the buyer's 18,400.00 Cr is that difference, so the buyer shows nil and is left
    // out of the detailed sheet.
    assert_eq!(row(&r, "Overseas Buyer"), None);
    // derived: liabilities 741,600.00 profit + 18,400.00 = 760,000.00 = assets (the bank).
    assert_eq!(
        r.totals,
        vec![Cell::Amount(cr(76_000_000)), Cell::Amount(dr(76_000_000))]
    );
}

#[test]
fn after_the_adjustment_journal_the_gain_is_in_the_profit_and_not_on_the_sheet() {
    let as_of = date!(2021 - 05 - 31);
    let Outcome::Value(r) = sheet(&adjusted(&export_books(), as_of), as_of) else {
        panic!("balance sheet unsupported");
    };
    assert_eq!(row(&r, FOREX_LINE), None);
    // derived: profit 741,600.00 sales + 18,400.00 forex gain = 760,000.00 Cr.
    assert_eq!(
        row(&r, "Profit and Loss A/c").unwrap(),
        &[Cell::Amount(cr(76_000_000)), Cell::Empty]
    );
}

#[test]
fn the_balance_sheet_values_open_bills_at_the_standard_rate() {
    let Outcome::Value(r) = sheet(&unrealised_books(), date!(2021 - 07 - 31)) else {
        panic!("balance sheet unsupported");
    };
    // derived: 500.00 Dr on P1 (the report's total), on the assets side; the supplier is shown at
    // $200 at 75 = 15,000.00 Cr instead of the 14,500.00 Cr in the books.
    assert_eq!(
        row(&r, FOREX_LINE).unwrap(),
        &[Cell::Empty, Cell::Amount(dr(50_000))]
    );
    assert_eq!(
        row(&r, "Overseas Supplier").unwrap(),
        &[Cell::Amount(cr(1_500_000)), Cell::Empty]
    );
}

#[test]
fn a_balance_sheet_that_needs_a_missing_standard_rate_is_unsupported() {
    match sheet(&unrealised_books(), date!(2021 - 07 - 30)) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Standard Rate"), "{u:?}"),
        Outcome::Value(r) => panic!("expected Unsupported, got {r:?}"),
    }
}

#[test]
fn a_balance_sheet_with_optional_vouchers_and_forex_is_unsupported() {
    let scenario = Scenario::Including(vec![ledgerly_model::VoucherStatus::Optional]);
    let out = ledgerly_reports::balance_sheet::balance_sheet(
        &with_postings(export_books()),
        &sheet_params(date!(2021 - 05 - 31), scenario),
        &Outcome::Value(Vec::new()),
    )
    .unwrap();
    assert!(out.is_unsupported(), "{out:?}");
}

// Ledger reports with forex details: "you can still view ledger reports with foreign currency
// transactions", with "Show Forex details" set to Yes; a ledger kept in a foreign currency has no
// outstanding tracking, and "in Party Outstanding, Rs. 18,400 will appear on account of Forex
// Gain/Loss" (the currency FAQ, read 2026-11-30).

fn ledger_report(books: &Books, kind: ForexReport, as_of: Date) -> Report {
    report(&with_postings(books.clone()), kind, as_of)
}

#[test]
fn a_ledgers_vouchers_show_their_dollar_amounts_and_rates() {
    let r = ledger_report(
        &export_books(),
        ForexReport::LedgerVouchers(DEBTOR),
        date!(2021 - 05 - 31),
    );
    let labels: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(&labels[7..], &["Forex Amount", "Rate of Exchange"]);
    let vouchers: Vec<&[Cell]> = r
        .rows
        .iter()
        .filter(|row| row.kind == RowKind::Voucher)
        .map(|row| row.cells.as_slice())
        .collect();
    // derived: the sale is $10,000.00 Dr at 74.16, the receipt $10,000.00 Cr at 76.
    assert_eq!(
        &vouchers[0][7..],
        &[
            Cell::Text("$ 10000.00 Dr".to_owned()),
            Cell::Text("74.16".to_owned())
        ]
    );
    assert_eq!(
        &vouchers[1][7..],
        &[
            Cell::Text("$ 10000.00 Cr".to_owned()),
            Cell::Text("76".to_owned())
        ]
    );
}

#[test]
fn a_ledger_kept_in_dollars_shows_its_closing_balance_in_dollars() {
    let r = ledger_report(
        &dollar_bank_books(),
        ForexReport::LedgerVouchers(USD_BANK),
        date!(2021 - 05 - 31),
    );
    let closing = r
        .rows
        .iter()
        .find(|row| row.label == "Closing Balance")
        .unwrap();
    // derived: one receipt of $100 at 80.
    assert_eq!(closing.cells[7], Cell::Text("$ 100.00 Dr".to_owned()));
}

#[test]
fn the_outstandings_in_dollars_show_the_gain_left_on_a_settled_bill() {
    let r = ledger_report(
        &export_books(),
        ForexReport::Outstanding { receivable: true },
        date!(2021 - 05 - 31),
    );
    let e1 = bill_row(&r, "E1");
    // derived: the bill is settled in dollars ($0.00 open); 18,400.00 Cr is left on account of
    // Forex Gain/Loss.
    assert_eq!(e1[1], Cell::Text("Forex Gain/Loss".to_owned()));
    assert_eq!(e1[2], Cell::Text("$ 0.00 Dr".to_owned()));
    assert_eq!(e1[4], Cell::Amount(cr(1_840_000)));
}

#[test]
fn the_outstandings_in_dollars_show_an_open_bill_with_its_dollar_amount() {
    let r = ledger_report(
        &unrealised_books(),
        ForexReport::Outstanding { receivable: false },
        date!(2021 - 07 - 31),
    );
    let p1 = bill_row(&r, "P1");
    // derived: $100 at 70 = 7,000.00 Cr open.
    assert_eq!(p1[1], Cell::Empty);
    assert_eq!(p1[2], Cell::Text("$ 100.00 Cr".to_owned()));
    assert_eq!(p1[3], Cell::Text("70".to_owned()));
    assert_eq!(p1[4], Cell::Amount(cr(700_000)));
    // derived: 7,000.00 + 7,500.00 = 14,500.00 Cr.
    assert_eq!(r.totals[4], Cell::Amount(cr(1_450_000)));
}

#[test]
fn an_optional_receipt_on_account_does_not_stop_the_outstandings_in_dollars() {
    // derived: an amount on account has no currency to show, so it stops the report; an optional
    // voucher is not in the books, so the report is the one without it.
    let show = |books: &Books| {
        ledger_report(
            books,
            ForexReport::Outstanding { receivable: true },
            date!(2021 - 05 - 31),
        )
    };
    let without = show(&export_books());
    let mut receipt = voucher(
        90,
        T_RECEIPT,
        date!(2021 - 05 - 20),
        vec![
            line(BANK, dr(100_000), Vec::new()),
            line(
                DEBTOR,
                cr(100_000),
                vec![bill(BillRefKind::OnAccount, "", cr(100_000))],
            ),
        ],
    );
    receipt.status = ledgerly_model::VoucherStatus::Optional;
    let mut books = export_books();
    books.vouchers.insert(receipt.id, receipt);
    assert_eq!(show(&books).rows, without.rows);
}

#[test]
fn a_party_with_every_dollar_bill_settled_is_not_in_the_outstandings() {
    // derived: $100 at 80 = 8,000.00 sold and received at the same rate leaves nothing in either
    // currency, so the party has nothing outstanding on 31 May; on 5 May it owes the 8,000.00.
    let fx_line = |line_no: u32| {
        vec![
            on_line(line_no, fx("100", "80")),
            on_bill(line_no, 0, fx("100", "80")),
        ]
    };
    let mut sale = voucher(
        1,
        T_SALES,
        date!(2021 - 05 - 01),
        vec![
            line(
                DEBTOR,
                dr(800_000),
                vec![bill(BillRefKind::New, "E9", dr(800_000))],
            ),
            line(SALES, cr(800_000), Vec::new()),
        ],
    );
    sale.party = Some(DEBTOR);
    sale.rare.forex = fx_line(0).into();
    let mut receipt = voucher(
        2,
        T_RECEIPT,
        date!(2021 - 05 - 20),
        vec![
            line(BANK, dr(800_000), Vec::new()),
            line(
                DEBTOR,
                cr(800_000),
                vec![bill(BillRefKind::Against, "E9", cr(800_000))],
            ),
        ],
    );
    receipt.rare.forex = fx_line(1).into();
    let books = with_voucher(with_voucher(books_with_usd(Vec::new()), sale), receipt);
    let on = |day| ledger_report(&books, ForexReport::Outstanding { receivable: true }, day);
    assert_eq!(
        on(date!(2021 - 05 - 05)).totals[4],
        Cell::Amount(dr(800_000))
    );
    let after = on(date!(2021 - 05 - 31));
    assert!(after.rows.is_empty(), "{:?}", after.rows);
}
