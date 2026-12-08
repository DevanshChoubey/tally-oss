//! Shared books for the round s26 multi-currency tests: a debtor and a creditor kept bill-wise
//! in rupees, sales, purchase, a rupee bank, a dollar bank kept in USD, and a forex gain or loss
//! ledger under Indirect Expenses, with the voucher types the tests post. Each ledger sits under
//! its reserved group (Sundry Debtors, Sundry Creditors, Sales, Purchase, Bank Accounts).

#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "test fixture: rule B2 lets tests unwrap; not every test uses every item"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CurrencyId, Date, Decimal, LedgerId, Paise, Rate, SignedAmount, StateCode, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books, Company,
    Currency, EntityKind, Features, ForexAmount, ForexTarget, Ledger, LedgerLine, LineForex,
    Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod, RateOfExchange, RestartPeriod,
    Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

pub(crate) const DEBTOR: LedgerId = LedgerId(10);
pub(crate) const CREDITOR: LedgerId = LedgerId(11);
pub(crate) const SALES: LedgerId = LedgerId(20);
pub(crate) const PURCHASE: LedgerId = LedgerId(21);
pub(crate) const BANK: LedgerId = LedgerId(30);
pub(crate) const USD_BANK: LedgerId = LedgerId(31);
pub(crate) const FOREX: LedgerId = LedgerId(40);

pub(crate) const T_SALES: VoucherTypeId = VoucherTypeId(1);
pub(crate) const T_RECEIPT: VoucherTypeId = VoucherTypeId(2);
pub(crate) const T_JOURNAL: VoucherTypeId = VoucherTypeId(3);
pub(crate) const T_PURCHASE: VoucherTypeId = VoucherTypeId(4);
pub(crate) const T_PAYMENT: VoucherTypeId = VoucherTypeId(5);

pub(crate) const USD: CurrencyId = CurrencyId(1);

pub(crate) fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

pub(crate) fn rate(text: &str) -> Rate {
    Rate(dec(text))
}

pub(crate) fn paise(p: i64) -> Paise {
    Paise::new(p)
}

pub(crate) fn ledger(id: LedgerId, name: &str, bill_wise: bool) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_string(),
        aliases: Vec::new(),
        group: Some(ledgerly_core::GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: bill_wise.then_some(BillWiseConfig {
            default_credit_days: None,
        }),
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

pub(crate) fn usd() -> Currency {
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
    }
}

pub(crate) fn rates(
    date: Date,
    standard: Option<&str>,
    selling: Option<&str>,
    buying: Option<&str>,
) -> RateOfExchange {
    RateOfExchange {
        date,
        standard: standard.map(rate),
        selling: selling.map(rate),
        buying: buying.map(rate),
        tt_buying: None,
    }
}

fn vtype(id: VoucherTypeId, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id,
        name: format!("{base:?}"),
        base,
        abbreviation: String::new(),
        numbering: NumberingConfig {
            method: NumberingMethod::Manual,
            prevent_renumbering: false,
            prefix: String::new(),
            suffix: String::new(),
            width: 0,
            restart: RestartPeriod::Never,
            series: Vec::new(),
            start: 1,
            prefill_zero: true,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

/// The books with no currency and no voucher.
pub(crate) fn books() -> Books {
    use ledgerly_model::ReservedGroup as R;
    let mut masters = Masters::default();
    for g in ledgerly_model::seed_groups::reserved_groups() {
        masters.groups.insert(g.id, g);
    }
    let reserved = |kind| {
        ledgerly_model::seed_groups::reserved_groups()
            .into_iter()
            .find(|g| g.reserved == Some(kind))
            .map(|g| g.id)
    };
    let in_group = |mut l: Ledger, kind| {
        l.group = reserved(kind);
        l
    };
    for l in [
        in_group(ledger(DEBTOR, "Overseas Buyer", true), R::SundryDebtors),
        in_group(
            ledger(CREDITOR, "Overseas Supplier", true),
            R::SundryCreditors,
        ),
        in_group(ledger(SALES, "Export Sales", false), R::SalesAccounts),
        in_group(
            ledger(PURCHASE, "Import Purchase", false),
            R::PurchaseAccounts,
        ),
        in_group(ledger(BANK, "Bank", false), R::BankAccounts),
        in_group(ledger(USD_BANK, "Dollar Bank", false), R::BankAccounts),
        in_group(ledger(FOREX, "Forex Gain/Loss", false), R::IndirectExpenses),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    for (id, base) in [
        (T_SALES, BaseVoucherKind::Sales),
        (T_RECEIPT, BaseVoucherKind::Receipt),
        (T_JOURNAL, BaseVoucherKind::Journal),
        (T_PURCHASE, BaseVoucherKind::Purchase),
        (T_PAYMENT, BaseVoucherKind::Payment),
    ] {
        masters.voucher_types.insert(id, vtype(id, base));
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: ledgerly_core::CompanyId(1),
            name: "Exporters".to_string(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2021 - 04 - 01),
            books_begin: date!(2021 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features {
                bill_wise: true,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

/// The books with the dollar currency, holding `rates`.
pub(crate) fn books_with_usd(rates: Vec<RateOfExchange>) -> Books {
    let mut b = books();
    b.masters
        .currencies
        .insert(USD, Currency { rates, ..usd() });
    b
}

pub(crate) fn fx(amount: &str, at: &str) -> ForexAmount {
    ForexAmount {
        currency: USD,
        amount: dec(amount),
        rate: rate(at),
    }
}

pub(crate) fn bill(kind: BillRefKind, name: &str, amount: SignedAmount) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_string(),
        due_date: None,
        credit_days: None,
        amount,
    }
}

pub(crate) fn line(
    ledger: LedgerId,
    amount: SignedAmount,
    bills: Vec<BillAllocation>,
) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

pub(crate) fn voucher(
    id: u64,
    type_id: VoucherTypeId,
    date: Date,
    lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(id.to_string().into()),
        series: None,
        date,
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
        ledger_lines: lines,
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

pub(crate) fn on_line(line: u32, amount: ForexAmount) -> LineForex {
    LineForex {
        target: ForexTarget::Line(line),
        amount,
    }
}

pub(crate) fn on_bill(line: u32, bill: u32, amount: ForexAmount) -> LineForex {
    LineForex {
        target: ForexTarget::Bill(line, bill),
        amount,
    }
}

/// Puts `v` into the books as if posted (no postings projected; the tests that need postings
/// build them).
pub(crate) fn with_voucher(mut b: Books, v: Voucher) -> Books {
    b.vouchers.insert(v.id, v);
    b
}
