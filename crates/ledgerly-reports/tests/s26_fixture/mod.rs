//! The books the round s26 analysis tests share (all names fictional).
//!
//! The reserved chart (`ledgerly_model::seed_groups::reserved_groups`, ids 1 to 28) and the default
//! voucher types (`seed_voucher_types::default_voucher_types`: 1 Contra, 2 Payment, 3 Receipt,
//! 4 Journal, 5 Sales, 6 Purchase). Books begin on 1 April 2026.
//!
//! Ledgers and opening balances:
//!
//! ```text
//! 101 Proprietor Capital   Capital Account (2)     Cr 2,00,000
//! 102 Term Loan            Secured Loans (24)
//! 103 Overdraft A/c        Bank OD A/c (17)
//! 104 Supplier One         Sundry Creditors (26)
//! 105 Cash                 Cash-in-Hand (18)       Dr   50,000
//! 106 First Bank           Bank Accounts (16)      Dr 1,50,000
//! 107 Customer One         Sundry Debtors (27)
//! 108 Furniture            Fixed Assets (7)
//! 109 Sales                Sales Accounts (14)
//! 110 Purchases            Purchase Accounts (13)
//! 111 Freight Inward       Direct Expenses (5)
//! 112 Rent                 Indirect Expenses (8)
//! ```
//!
//! Vouchers (`rs` = rupees):
//!
//! ```text
//! 1  10 Apr  Purchase  Purchases Dr 1,20,000 / Supplier One Cr 1,20,000
//! 2  05 May  Sales     Customer One Dr 3,00,000 / Sales Cr 3,00,000
//! 3  01 Jun  Receipt   First Bank Dr 2,00,000 / Customer One Cr 2,00,000
//! 4  30 Jun  Payment   Rent Dr 30,000 / Cash Cr 30,000
//! 5  01 Jul  Payment   Furniture Dr 60,000 / First Bank Cr 60,000
//! 6  15 Jul  Receipt   First Bank Dr 1,00,000 / Term Loan Cr 1,00,000
//! 7  01 Aug  Payment   Freight Inward Dr 10,000 / Cash Cr 10,000
//! 8  20 Aug  Payment   Supplier One Dr 20,000 / Overdraft A/c Cr 20,000
//! 9  25 Aug  Contra    First Bank Dr 5,000 / Cash Cr 5,000
//! ```
//!
//! Closing stock on 30 September 2026 (item 1, injected): 40,000. Opening stock: none.
#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "test code: each test binary uses part of the fixture; rule B2 lets tests unwrap"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, GroupId, LedgerId, Outcome, Paise, Period, Qty, SignedAmount, StateCode,
    StockItemId, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Ledger, Masters, NegativeStockPolicy, Posting,
    VoucherStatus,
};
use ledgerly_reports::{ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use ledgerly_stock::{StockValuation, ValuationStatus};
use rust_decimal::Decimal;
use time::macros::date;

pub(crate) const CAPITAL_GROUP: GroupId = GroupId(2);
pub(crate) const CURRENT_ASSETS: GroupId = GroupId(3);
pub(crate) const CURRENT_LIABILITIES: GroupId = GroupId(4);
pub(crate) const DIRECT_EXPENSES: GroupId = GroupId(5);
pub(crate) const FIXED_ASSETS: GroupId = GroupId(7);
pub(crate) const INDIRECT_EXPENSES: GroupId = GroupId(8);
pub(crate) const LOANS: GroupId = GroupId(11);
pub(crate) const PURCHASE_ACCOUNTS: GroupId = GroupId(13);
pub(crate) const SALES_ACCOUNTS: GroupId = GroupId(14);
pub(crate) const BANK_ACCOUNTS: GroupId = GroupId(16);
pub(crate) const BANK_OD: GroupId = GroupId(17);
pub(crate) const CASH_IN_HAND: GroupId = GroupId(18);
pub(crate) const SECURED_LOANS: GroupId = GroupId(24);
pub(crate) const SUNDRY_CREDITORS: GroupId = GroupId(26);
pub(crate) const SUNDRY_DEBTORS: GroupId = GroupId(27);

pub(crate) const CAPITAL: LedgerId = LedgerId(101);
pub(crate) const TERM_LOAN: LedgerId = LedgerId(102);
pub(crate) const OVERDRAFT: LedgerId = LedgerId(103);
pub(crate) const SUPPLIER: LedgerId = LedgerId(104);
pub(crate) const CASH: LedgerId = LedgerId(105);
pub(crate) const BANK: LedgerId = LedgerId(106);
pub(crate) const CUSTOMER: LedgerId = LedgerId(107);
pub(crate) const FURNITURE: LedgerId = LedgerId(108);
pub(crate) const SALES: LedgerId = LedgerId(109);
pub(crate) const PURCHASES: LedgerId = LedgerId(110);
pub(crate) const FREIGHT: LedgerId = LedgerId(111);
pub(crate) const RENT: LedgerId = LedgerId(112);

pub(crate) const CONTRA: VoucherTypeId = VoucherTypeId(1);
pub(crate) const PAYMENT: VoucherTypeId = VoucherTypeId(2);
pub(crate) const RECEIPT: VoucherTypeId = VoucherTypeId(3);
pub(crate) const JOURNAL: VoucherTypeId = VoucherTypeId(4);
pub(crate) const SALES_TYPE: VoucherTypeId = VoucherTypeId(5);
pub(crate) const PURCHASE_TYPE: VoucherTypeId = VoucherTypeId(6);

/// `n` rupees.
pub(crate) fn rs(n: i64) -> Paise {
    Paise::new(n * 100)
}

/// The report period: 1 April to 30 September 2026 (183 days).
pub(crate) fn period() -> Period {
    Period::new(date!(2026 - 04 - 01), date!(2026 - 09 - 30)).unwrap()
}

/// The last day of the period.
pub(crate) fn as_of() -> Date {
    date!(2026 - 09 - 30)
}

fn ledger(id: LedgerId, name: &str, group: GroupId, opening: SignedAmount) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: vec![],
        group: Some(group),
        opening,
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

/// The masters described above.
pub(crate) fn masters() -> Masters {
    let mut m = Masters::default();
    for g in reserved_groups() {
        m.groups.insert(g.id, g);
    }
    for t in default_voucher_types() {
        m.voucher_types.insert(t.id, t);
    }
    let zero = SignedAmount::dr(Paise::ZERO);
    for l in [
        ledger(
            CAPITAL,
            "Proprietor Capital",
            CAPITAL_GROUP,
            SignedAmount::cr(rs(200_000)),
        ),
        ledger(TERM_LOAN, "Term Loan", SECURED_LOANS, zero),
        ledger(OVERDRAFT, "Overdraft A/c", BANK_OD, zero),
        ledger(SUPPLIER, "Supplier One", SUNDRY_CREDITORS, zero),
        ledger(CASH, "Cash", CASH_IN_HAND, SignedAmount::dr(rs(50_000))),
        ledger(
            BANK,
            "First Bank",
            BANK_ACCOUNTS,
            SignedAmount::dr(rs(150_000)),
        ),
        ledger(CUSTOMER, "Customer One", SUNDRY_DEBTORS, zero),
        ledger(FURNITURE, "Furniture", FIXED_ASSETS, zero),
        ledger(SALES, "Sales", SALES_ACCOUNTS, zero),
        ledger(PURCHASES, "Purchases", PURCHASE_ACCOUNTS, zero),
        ledger(FREIGHT, "Freight Inward", DIRECT_EXPENSES, zero),
        ledger(RENT, "Rent", INDIRECT_EXPENSES, zero),
    ] {
        m.ledgers.insert(l.id, l);
    }
    m
}

/// One voucher of two lines: `dr` debited and `cr` credited with `amount`.
pub(crate) fn two_lines(
    id: u64,
    on: Date,
    type_id: VoucherTypeId,
    dr: LedgerId,
    cr: LedgerId,
    amount: Paise,
) -> [Posting; 2] {
    let p = |ledger, amount| Posting {
        voucher: VoucherId(id),
        date: on,
        ledger,
        amount,
        status: VoucherStatus::Regular,
        type_id,
    };
    [
        p(dr, SignedAmount::dr(amount)),
        p(cr, SignedAmount::cr(amount)),
    ]
}

/// The postings of the nine vouchers above.
pub(crate) fn postings() -> Vec<Posting> {
    [
        two_lines(
            1,
            date!(2026 - 04 - 10),
            PURCHASE_TYPE,
            PURCHASES,
            SUPPLIER,
            rs(120_000),
        ),
        two_lines(
            2,
            date!(2026 - 05 - 05),
            SALES_TYPE,
            CUSTOMER,
            SALES,
            rs(300_000),
        ),
        two_lines(
            3,
            date!(2026 - 06 - 01),
            RECEIPT,
            BANK,
            CUSTOMER,
            rs(200_000),
        ),
        two_lines(4, date!(2026 - 06 - 30), PAYMENT, RENT, CASH, rs(30_000)),
        two_lines(
            5,
            date!(2026 - 07 - 01),
            PAYMENT,
            FURNITURE,
            BANK,
            rs(60_000),
        ),
        two_lines(
            6,
            date!(2026 - 07 - 15),
            RECEIPT,
            BANK,
            TERM_LOAN,
            rs(100_000),
        ),
        two_lines(7, date!(2026 - 08 - 01), PAYMENT, FREIGHT, CASH, rs(10_000)),
        two_lines(
            8,
            date!(2026 - 08 - 20),
            PAYMENT,
            SUPPLIER,
            OVERDRAFT,
            rs(20_000),
        ),
        two_lines(9, date!(2026 - 08 - 25), CONTRA, BANK, CASH, rs(5_000)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The books: masters, no vouchers (the reports read postings), the postings above.
pub(crate) fn books() -> Books {
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Fixture Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: vec![],
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Proprietorship,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters: masters(),
        vouchers: BTreeMap::new().into(),
        postings: postings().into(),
        stock_moves: vec![].into(),
    }
}

/// One stock valuation of `value` on `on` (item 1, a final value).
pub(crate) fn stock(on: Date, value: Paise) -> Outcome<Vec<StockValuation>> {
    Outcome::Value(vec![StockValuation {
        item: StockItemId(1),
        as_of: on,
        qty: Qty(Decimal::ONE),
        value,
        rate: None,
        status: ValuationStatus::Final,
    }])
}

/// No stock on `on`.
pub(crate) fn no_stock() -> Outcome<Vec<StockValuation>> {
    Outcome::Value(vec![])
}

/// Parameters of `kind` for the period, condensed or detailed.
pub(crate) fn params(kind: ReportKind, detail: Detail) -> ReportParams {
    ReportParams {
        kind,
        period: period(),
        as_of: as_of(),
        scenario: ledgerly_model::Scenario::Actual,
        detail,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}
