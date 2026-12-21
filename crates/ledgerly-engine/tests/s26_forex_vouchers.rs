//! Round s26: vouchers with amounts in a foreign currency, and settling a bill raised in one.
//!
//! Provenance, read 2026-11-30:
//! - <https://help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/>: an
//!   amount in a foreign currency is entered with its rate and the base value is the product;
//!   bill-wise details are kept in the base currency ledger with the amounts in the foreign
//!   currency; a $10,000 sale at 74.16 received at 76 leaves 18,400 as Forex Gain/Loss
//!   ((76 - 74.16) x 10,000); bills whose rounded base values do not add up to the line's base
//!   value cannot be set off in one voucher (602.34 and 603.34 at 74.16).
//! - <https://help.tallysolutions.com/set-up-forex-rates/>: rates are base currency per unit.
//!
//! Every expected figure below is `derived` by hand from those pages; the working is next to it.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests may unwrap, index and panic (engineering rule B2)"
)]

mod s26_fixture;

use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_engine::EngineError;
use ledgerly_engine::bills::open_bills;
use ledgerly_engine::vouchers::{cancelled_form, post_voucher};
use ledgerly_model::{BillRefKind, Books, ForexAmount, LedgerCurrency, Voucher};
use s26_fixture::{
    BANK, CREDITOR, DEBTOR, FOREX, PURCHASE, SALES, T_JOURNAL, T_PAYMENT, T_PURCHASE, T_RECEIPT,
    T_SALES, USD, USD_BANK, bill, books_with_usd, fx, line, on_bill, on_line, paise, rates,
    voucher, with_voucher,
};
use time::macros::date;

fn dr(p: i64) -> SignedAmount {
    SignedAmount::dr(paise(p))
}

fn cr(p: i64) -> SignedAmount {
    SignedAmount::cr(paise(p))
}

fn adjustment() -> ForexAmount {
    fx("0", "0")
}

fn usd_books() -> Books {
    let mut b = books_with_usd(vec![rates(
        date!(2021 - 04 - 01),
        Some("74.16"),
        None,
        None,
    )]);
    b.masters.ledger_currencies.insert(
        USD_BANK,
        LedgerCurrency {
            ledger: USD_BANK,
            currency: USD,
            opening: None,
        },
    );
    b
}

/// derived: $10,000 at 74.16 = 741,600.00, so 74,160,000 paise.
fn export_sale() -> Voucher {
    let mut v = voucher(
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
    v.party = Some(DEBTOR);
    v.rare.forex = vec![
        on_line(0, fx("10000", "74.16")),
        on_bill(0, 0, fx("10000", "74.16")),
    ]
    .into();
    v
}

/// derived: $10,000 at 76 = 760,000.00, so 76,000,000 paise.
fn receipt_at_76(amount: &str, base: i64) -> Voucher {
    let mut v = voucher(
        2,
        T_RECEIPT,
        date!(2021 - 05 - 05),
        vec![
            line(BANK, dr(base), Vec::new()),
            line(
                DEBTOR,
                cr(base),
                vec![bill(BillRefKind::Against, "E1", cr(base))],
            ),
        ],
    );
    v.rare.forex = vec![
        on_line(1, fx(amount, "76")),
        on_bill(1, 0, fx(amount, "76")),
    ]
    .into();
    v
}

fn posts(v: Voucher, books: &Books) -> Voucher {
    match post_voucher(v, books) {
        Ok(Outcome::Value(events)) => match events.as_slice() {
            [ledgerly_store::Event::VoucherPosted(v)] => v.clone(),
            other => panic!("expected one posted voucher, got {other:?}"),
        },
        other => panic!("expected the voucher to post, got {other:?}"),
    }
}

fn refused(v: Voucher, books: &Books) -> EngineError {
    match post_voucher(v, books) {
        Err(e) => e,
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

fn invalid_field(e: &EngineError) -> &str {
    let EngineError::Invalid { field, .. } = e else {
        panic!("expected Invalid, got {e:?}");
    };
    field
}

#[test]
fn an_export_sale_in_dollars_posts_with_its_base_value() {
    let posted = posts(export_sale(), &usd_books());
    assert_eq!(posted.rare.forex.len(), 2);
}

#[test]
fn a_line_whose_base_value_is_not_amount_times_rate_is_refused() {
    let mut v = export_sale();
    // 10,000 x 74.16 is 741,600.00, not 741,600.01.
    v.ledger_lines[0].amount = dr(74_160_001);
    v.ledger_lines[0].bills[0].amount = dr(74_160_001);
    v.ledger_lines[1].amount = cr(74_160_001);
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn a_half_paisa_base_value_is_unsupported() {
    let mut v = export_sale();
    // derived: 0.05 x 0.1 = 0.005 rupees, exactly half a paisa; no rounding of a tie is shown.
    v.ledger_lines[0].amount = dr(1);
    v.ledger_lines[0].bills[0].amount = dr(1);
    v.ledger_lines[1].amount = cr(1);
    v.rare.forex = vec![
        on_line(0, fx("0.05", "0.1")),
        on_bill(0, 0, fx("0.05", "0.1")),
    ]
    .into();
    match post_voucher(v, &usd_books()) {
        Ok(Outcome::Unsupported(_)) => {}
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn a_line_on_a_ledger_kept_in_dollars_needs_its_dollar_amount() {
    let v = voucher(
        3,
        T_JOURNAL,
        date!(2021 - 05 - 01),
        vec![
            line(USD_BANK, dr(74_160_000), Vec::new()),
            line(BANK, cr(74_160_000), Vec::new()),
        ],
    );
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn a_line_on_a_ledger_kept_in_dollars_posts_with_its_dollar_amount() {
    let mut v = voucher(
        3,
        T_JOURNAL,
        date!(2021 - 05 - 01),
        vec![
            line(USD_BANK, dr(74_160_000), Vec::new()),
            line(BANK, cr(74_160_000), Vec::new()),
        ],
    );
    v.rare.forex = vec![on_line(0, fx("10000", "74.16"))].into();
    posts(v, &usd_books());
}

#[test]
fn an_amount_in_an_unknown_currency_is_refused() {
    let mut v = export_sale();
    v.rare.forex[0].amount.currency = ledgerly_core::CurrencyId(9);
    v.rare.forex[1].amount.currency = ledgerly_core::CurrencyId(9);
    assert!(matches!(
        refused(v, &usd_books()),
        EngineError::NotFound { .. }
    ));
}

#[test]
fn more_decimals_than_the_currency_has_is_refused() {
    let mut v = export_sale();
    // derived: 0.001 is three places; the dollar master has two.
    v.ledger_lines[0].amount = dr(7);
    v.ledger_lines[0].bills[0].amount = dr(7);
    v.ledger_lines[1].amount = cr(7);
    v.rare.forex = vec![
        on_line(0, fx("0.001", "74")),
        on_bill(0, 0, fx("0.001", "74")),
    ]
    .into();
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn bills_whose_dollar_amounts_do_not_add_up_to_the_line_are_refused() {
    // derived: the bills' base values add up (5,000 x 74.16 = 370,800.00 and 4,000 x 92.70 =
    // 370,800.00, together the line's 741,600.00), but their dollars (9,000) are not the
    // line's 10,000.
    let mut v = export_sale();
    v.ledger_lines[0].bills = vec![
        bill(BillRefKind::New, "E1", dr(37_080_000)),
        bill(BillRefKind::New, "E2", dr(37_080_000)),
    ]
    .into();
    v.rare.forex = vec![
        on_line(0, fx("10000", "74.16")),
        on_bill(0, 0, fx("5000", "74.16")),
        on_bill(0, 1, fx("4000", "92.70")),
    ]
    .into();
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn bills_whose_dollar_amounts_are_too_large_to_add_up_are_refused() {
    // Round s110. derived: 5 x 10^28 at 10^-28 is 5.00 and at 2 x 10^-28 is 10.00, so each amount
    // reads and the bills' base values add up, but the two bills come to 10^29 in the currency,
    // more than a decimal holds (about 7.9 x 10^28). Adding them stopped the program.
    let huge = "50000000000000000000000000000";
    let mut v = export_sale();
    v.ledger_lines[0].amount = dr(1_000);
    v.ledger_lines[0].bills = vec![
        bill(BillRefKind::New, "E1", dr(500)),
        bill(BillRefKind::New, "E2", dr(500)),
    ]
    .into();
    v.ledger_lines[1].amount = cr(1_000);
    v.rare.forex = vec![
        on_line(0, fx(huge, "0.0000000000000000000000000002")),
        on_bill(0, 0, fx(huge, "0.0000000000000000000000000001")),
        on_bill(0, 1, fx(huge, "0.0000000000000000000000000001")),
    ]
    .into();
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn the_faq_bills_that_round_apart_from_their_line_cannot_be_set_off_in_one_voucher() {
    // derived (FAQ): 602.34 x 74.16 = 44,669.53 and 603.34 x 74.16 = 44,743.69 add to 89,413.22,
    // but the line 1,205.68 x 74.16 = 89,413.23. Neither figure can be both.
    let mut v = voucher(
        4,
        T_PURCHASE,
        date!(2021 - 05 - 01),
        vec![
            line(
                CREDITOR,
                cr(8_941_323),
                vec![
                    bill(BillRefKind::New, "P1", cr(4_466_953)),
                    bill(BillRefKind::New, "P2", cr(4_474_370)),
                ],
            ),
            line(PURCHASE, dr(8_941_323), Vec::new()),
        ],
    );
    v.party = Some(CREDITOR);
    v.rare.forex = vec![
        on_line(0, fx("1205.68", "74.16")),
        on_bill(0, 0, fx("602.34", "74.16")),
        on_bill(0, 1, fx("603.34", "74.16")),
    ]
    .into();
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn bills_on_a_line_in_dollars_need_their_dollar_amounts() {
    let mut v = export_sale();
    v.rare.forex.truncate(1);
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn a_forex_amount_for_a_line_that_does_not_exist_is_refused() {
    let mut v = export_sale();
    v.rare.forex.push(on_line(5, fx("1", "74.16")));
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn two_forex_amounts_for_one_line_are_refused() {
    let mut v = export_sale();
    v.rare.forex.push(on_line(0, fx("10000", "74.16")));
    assert_eq!(invalid_field(&refused(v, &usd_books())), "forex amount");
}

#[test]
fn receiving_the_dollars_at_a_higher_rate_settles_the_bill_and_leaves_the_faq_gain() {
    let b = usd_books();
    let b = with_voucher(b.clone(), posts(export_sale(), &b));
    // Today this receipt is refused as settling 760,000 against 741,600 open.
    let receipt = posts(receipt_at_76("10000", 76_000_000), &b);
    let b = with_voucher(b, receipt);
    // derived: 741,600.00 Dr - 760,000.00 Cr = 18,400.00 Cr left on the bill, the FAQ's
    // (76 - 74.16) x 10,000; the dollars are fully settled.
    let open = open_bills(&b, DEBTOR, date!(2021 - 05 - 31)).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].name, "E1");
    assert_eq!(open[0].open, cr(1_840_000));
}

#[test]
fn receiving_part_of_the_dollars_leaves_the_rest_open_at_its_base_value() {
    let b = usd_books();
    let b = with_voucher(b.clone(), posts(export_sale(), &b));
    // derived: $5,000 at 76 = 380,000.00; 741,600.00 - 380,000.00 = 361,600.00 Dr open.
    let receipt = posts(receipt_at_76("5000", 38_000_000), &b);
    let b = with_voucher(b, receipt);
    let open = open_bills(&b, DEBTOR, date!(2021 - 05 - 31)).unwrap();
    assert_eq!(open[0].open, dr(36_160_000));
}

#[test]
fn receiving_more_dollars_than_the_bill_holds_is_refused() {
    let b = usd_books();
    let b = with_voucher(b.clone(), posts(export_sale(), &b));
    // derived: $10,001 at 76 = 760,076.00.
    let e = refused(receipt_at_76("10001", 76_007_600), &b);
    assert_eq!(invalid_field(&e), "bill 'E1'");
}

#[test]
fn settling_a_dollar_bill_in_rupees_alone_is_refused() {
    let b = usd_books();
    let b = with_voucher(b.clone(), posts(export_sale(), &b));
    let mut v = receipt_at_76("10000", 74_160_000);
    v.rare.forex = Vec::new().into();
    assert_eq!(invalid_field(&refused(v, &b)), "bill 'E1'");
}

#[test]
fn settling_a_rupee_bill_in_dollars_is_refused() {
    let b = usd_books();
    let mut sale = export_sale();
    sale.rare.forex = Vec::new().into();
    let b = with_voucher(b.clone(), posts(sale, &b));
    assert_eq!(
        invalid_field(&refused(receipt_at_76("10000", 76_000_000), &b)),
        "bill 'E1'"
    );
}

/// derived: the forex adjustment journal moves the 18,400.00 left on the bill to the gain/loss
/// ledger, Dr the party against the bill with no dollars.
fn adjustment_journal() -> Voucher {
    let mut v = voucher(
        6,
        T_JOURNAL,
        date!(2021 - 05 - 31),
        vec![
            line(
                DEBTOR,
                dr(1_840_000),
                vec![bill(BillRefKind::Against, "E1", dr(1_840_000))],
            ),
            line(FOREX, cr(1_840_000), Vec::new()),
        ],
    );
    v.rare.forex = vec![on_line(0, adjustment()), on_bill(0, 0, adjustment())].into();
    v
}

#[test]
fn the_adjustment_journal_closes_the_settled_bill() {
    let b = usd_books();
    let b = with_voucher(b.clone(), posts(export_sale(), &b));
    let b = with_voucher(b.clone(), posts(receipt_at_76("10000", 76_000_000), &b));
    let b = with_voucher(b.clone(), posts(adjustment_journal(), &b));
    assert_eq!(
        open_bills(&b, DEBTOR, date!(2021 - 05 - 31)).unwrap(),
        Vec::new()
    );
}

#[test]
fn a_forex_adjustment_against_a_rupee_bill_is_refused() {
    let b = usd_books();
    let mut sale = export_sale();
    sale.rare.forex = Vec::new().into();
    let b = with_voucher(b.clone(), posts(sale, &b));
    // On the side that would settle the rupee bill, so only the adjustment makes it wrong.
    let mut v = voucher(
        6,
        T_JOURNAL,
        date!(2021 - 05 - 31),
        vec![
            line(
                DEBTOR,
                cr(1_840_000),
                vec![bill(BillRefKind::Against, "E1", cr(1_840_000))],
            ),
            line(FOREX, dr(1_840_000), Vec::new()),
        ],
    );
    v.rare.forex = vec![on_line(0, adjustment()), on_bill(0, 0, adjustment())].into();
    assert_eq!(invalid_field(&refused(v, &b)), "bill 'E1'");
}

#[test]
fn a_dollar_payment_of_a_dollar_purchase_bill_settles_it() {
    // derived (FAQ realised example): $100 bought at 77 (7,700.00 Cr) and paid at 78
    // (7,800.00 Dr) leaves 100.00 Dr on the bill.
    let b = usd_books();
    let mut purchase = voucher(
        7,
        T_PURCHASE,
        date!(2021 - 05 - 01),
        vec![
            line(
                CREDITOR,
                cr(770_000),
                vec![bill(BillRefKind::New, "S1", cr(770_000))],
            ),
            line(PURCHASE, dr(770_000), Vec::new()),
        ],
    );
    purchase.party = Some(CREDITOR);
    purchase.rare.forex = vec![on_line(0, fx("100", "77")), on_bill(0, 0, fx("100", "77"))].into();
    let b = with_voucher(b.clone(), posts(purchase, &b));
    let mut payment = voucher(
        8,
        T_PAYMENT,
        date!(2021 - 05 - 10),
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
    let b = with_voucher(b.clone(), posts(payment, &b));
    let open = open_bills(&b, CREDITOR, date!(2021 - 05 - 31)).unwrap();
    assert_eq!(open[0].open, dr(10_000));
}

#[test]
fn a_cancelled_voucher_keeps_no_foreign_amounts() {
    assert_eq!(cancelled_form(&export_sale()).rare.forex, Vec::new());
}

fn settled_books() -> Books {
    let b = usd_books();
    let b = with_voucher(b.clone(), posts(export_sale(), &b));
    with_voucher(b.clone(), posts(receipt_at_76("10000", 76_000_000), &b))
}

#[test]
fn an_adjustment_larger_than_what_is_left_on_a_settled_bill_is_refused() {
    // derived: 18,400.00 Cr is left; an adjustment of 18,400.01 Dr would leave 0.01 Dr on a bill
    // with no dollars open.
    let mut v = adjustment_journal();
    v.ledger_lines[0].amount = dr(1_840_001);
    v.ledger_lines[0].bills[0].amount = dr(1_840_001);
    v.ledger_lines[1].amount = cr(1_840_001);
    assert_eq!(invalid_field(&refused(v, &settled_books())), "bill 'E1'");
}

#[test]
fn an_adjustment_on_the_same_side_as_what_is_left_on_a_settled_bill_is_refused() {
    let mut v = adjustment_journal();
    v.ledger_lines[0].amount = cr(1_840_000);
    v.ledger_lines[0].bills[0].amount = cr(1_840_000);
    v.ledger_lines[1].amount = dr(1_840_000);
    assert_eq!(invalid_field(&refused(v, &settled_books())), "bill 'E1'");
}

#[test]
fn part_of_what_is_left_on_a_settled_bill_can_be_adjusted() {
    // derived: 18,400.00 Cr less an adjustment of 400.00 Dr leaves 18,000.00 Cr.
    let mut v = adjustment_journal();
    v.ledger_lines[0].amount = dr(40_000);
    v.ledger_lines[0].bills[0].amount = dr(40_000);
    v.ledger_lines[1].amount = cr(40_000);
    let b = settled_books();
    let b = with_voucher(b.clone(), posts(v, &b));
    let open = open_bills(&b, DEBTOR, date!(2021 - 05 - 31)).unwrap();
    assert_eq!(open[0].open, cr(1_800_000));
}
