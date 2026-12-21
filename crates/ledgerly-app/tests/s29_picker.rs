//! Round s29, UX review F-06: the ledger type-ahead ranks "Sales" above "Salaries", shows each
//! ledger's group, and lists the ledgers each field takes.
//!
//! Provenance:
//! - Ranking: `derived` from the shared rule in `ui::rank` (exact, prefix, word start, inside,
//!   scattered; the shorter name first within a rung). The review's example: "sal" puts Sales
//!   before Salaries.
//! - Which ledgers a field lists, from the product's help pages, read 2026-12-01:
//!   - Party: "Select Cash or Bank for cash sales and the party name for credit sales"
//!     (<https://help.tallysolutions.com/sales-of-goods-services/>).
//!   - Sales ledger: a ledger is listed when "Inventory values are affected" is on
//!     (<https://help.tallysolutions.com/tally-prime/accounting-and-inventory/accounting-faq/>);
//!     our masters keep no such option, so the Sales Accounts group stands for it.
//!   - A ledger a field does not list by default shows once typed: "start typing Cash or Bank to
//!     see the ledger options"
//!     (<https://help.tallysolutions.com/tally-prime/accounting/payments-and-receipts-tally/>).
//! - The group on the right of every row: the review's presentation rule (F-06), already the
//!   mock's for ledger rows (`design/mock-v2/index.html`, `taSource`, `s: groupOf(l.group).name`).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_app::screens::item_invoice::{Field, ItemInvoiceScreen};
use ledgerly_app::screens::voucher_entry::{PickerItem, search_ledgers};
use ledgerly_core::{
    CompanyId, Date, FinancialYear, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Ledger, Masters,
    NegativeStockPolicy, NumberingConfig, NumberingMethod, ReservedGroup, RestartPeriod,
    VoucherType,
};
use time::macros::date;

const SALARIES: LedgerId = LedgerId(1);
const SALES: LedgerId = LedgerId(2);
const SHARMA: LedgerId = LedgerId(3);
const CAPITAL: LedgerId = LedgerId(4);
const CASH: LedgerId = LedgerId(5);
const T_SALES: VoucherTypeId = VoucherTypeId(1);
const TODAY: Date = date!(2026 - 11 - 21);

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn group_name(kind: ReservedGroup) -> String {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .name
}

fn ledger(id: LedgerId, name: &str, under: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(under)),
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

fn books() -> Books {
    let mut masters = Masters::default();
    for g in reserved_groups() {
        masters.groups.insert(g.id, g);
    }
    for l in [
        ledger(SALARIES, "Salaries", ReservedGroup::IndirectExpenses),
        ledger(SALES, "Sales", ReservedGroup::SalesAccounts),
        ledger(SHARMA, "Sharma Traders", ReservedGroup::SundryDebtors),
        ledger(
            CAPITAL,
            "Ananya Kulkarni, capital",
            ReservedGroup::CapitalAccount,
        ),
        ledger(CASH, "Cash", ReservedGroup::CashInHand),
    ] {
        masters.ledgers.insert(l.id, l);
    }
    let sales = VoucherType {
        id: T_SALES,
        name: "Sales".to_owned(),
        base: BaseVoucherKind::Sales,
        abbreviation: "Sal".to_owned(),
        numbering: NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: false,
            prefix: String::new(),
            suffix: String::new(),
            width: 4,
            restart: RestartPeriod::Yearly,
            series: Vec::new(),
            start: 1,
            prefill_zero: true,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    };
    masters.voucher_types.insert(sales.id, sales);
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Picker Traders".to_owned(),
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

fn open(b: &Books) -> ItemInvoiceScreen {
    match ItemInvoiceScreen::open(b, T_SALES, FinancialYear::april(2026).unwrap(), TODAY).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

fn names(items: &[PickerItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|i| match i {
            PickerItem::Ledger(h) => Some(h.name.clone()),
            PickerItem::Create { .. } => None,
        })
        .collect()
}

/// The invoice with the party chosen, on the sales ledger field.
fn on_sales_ledger(b: &Books) -> ItemInvoiceScreen {
    let m = &b.masters;
    let mut s = open(b);
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text("sharma");
    s.submit(m);
    while s.focus() != Field::Account {
        assert!(
            matches!(s.focus(), Field::Place | Field::Reference),
            "{:?}",
            s.focus()
        );
        s.submit(m);
    }
    s
}

#[test]
fn sal_lists_sales_before_salaries() {
    let b = books();
    let items = search_ledgers(&b.masters, "sal", &[], &BTreeMap::new());
    let listed = names(&items);
    let sales = listed.iter().position(|n| n == "Sales").unwrap();
    let salaries = listed.iter().position(|n| n == "Salaries").unwrap();
    assert!(sales < salaries, "{listed:?}");
}

#[test]
fn every_ledger_row_names_its_group() {
    let b = books();
    let mut s = on_sales_ledger(&b);
    s.set_account_text("sal");
    let labels = s.pick_labels(&b.masters);
    let first = labels.first().unwrap();
    assert!(first.starts_with("Sales   "), "{labels:?}");
    assert!(
        first.contains(&group_name(ReservedGroup::SalesAccounts)),
        "{labels:?}"
    );
    let salaries = labels.iter().find(|l| l.starts_with("Salaries")).unwrap();
    assert!(
        salaries.contains(&group_name(ReservedGroup::IndirectExpenses)),
        "{labels:?}"
    );
}

#[test]
fn enter_on_sal_in_the_sales_ledger_picks_sales() {
    let b = books();
    let mut s = on_sales_ledger(&b);
    s.set_account_text("sal");
    s.submit(&b.masters);
    assert_eq!(s.draft().account, Some(SALES));
}

#[test]
fn the_sales_ledger_lists_only_sales_accounts_until_something_is_typed() {
    let b = books();
    let mut s = on_sales_ledger(&b);
    s.set_account_text("");
    let labels = s.pick_labels(&b.masters);
    assert_eq!(labels.len(), 1, "{labels:?}");
    assert!(labels[0].starts_with("Sales   "), "{labels:?}");
}

#[test]
fn the_party_lists_parties_and_cash_not_capital() {
    let b = books();
    let mut s = open(&b);
    s.set_party_text("");
    let labels = s.pick_labels(&b.masters);
    assert!(
        labels.iter().any(|l| l.starts_with("Sharma Traders")),
        "{labels:?}"
    );
    assert!(labels.iter().any(|l| l.starts_with("Cash")), "{labels:?}");
    assert!(
        !labels.iter().any(|l| l.starts_with("Ananya")),
        "{labels:?}"
    );
    assert!(
        !labels.iter().any(|l| l.starts_with("Salaries")),
        "{labels:?}"
    );
    // Typed, a ledger the field does not list by default is offered after the usual ones.
    s.set_party_text("ananya");
    let labels = s.pick_labels(&b.masters);
    assert!(labels.iter().any(|l| l.starts_with("Ananya")), "{labels:?}");
}

#[test]
fn the_sales_ledger_never_offers_cash_or_a_party() {
    // provenance: derived (round s110). The goods' value of an invoice goes to neither cash nor
    // the party, so typing their names finds nothing here; and a company with no sales ledger is
    // offered the other ledgers, Capital and Salaries, not Cash and Sharma Traders.
    let mut b = books();
    let mut s = on_sales_ledger(&b);
    for typed in ["cash", "sharma"] {
        s.set_account_text(typed);
        assert_eq!(s.pick_labels(&b.masters), Vec::<String>::new(), "{typed}");
    }
    b.masters.ledgers.remove(&SALES);
    s.set_account_text("");
    let labels = s.pick_labels(&b.masters);
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(labels[0].starts_with("Ananya"), "{labels:?}");
    assert!(labels[1].starts_with("Salaries"), "{labels:?}");
}
