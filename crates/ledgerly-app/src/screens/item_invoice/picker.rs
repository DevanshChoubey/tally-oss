//! Type-ahead for stock items and ledgers, and the labels the lists show.

use super::{Field, InvoiceKind, ItemInvoiceScreen, PICKER_LIMIT, Pick};
use crate::screens::voucher_entry::{
    LedgerHit, PickerItem, is_under, search_ledgers, search_ledgers_preferring,
};
use ledgerly_core::format::format_inr;
use ledgerly_core::{DrCr, LedgerId, SignedAmount, StockItemId};
use ledgerly_model::{Ledger, Masters, ReservedGroup};
use std::collections::BTreeMap;

/// The groups whose ledgers are never the sales or purchase ledger of an invoice.
const NOT_AN_ACCOUNT: [ReservedGroup; 6] = [
    ReservedGroup::SundryDebtors,
    ReservedGroup::SundryCreditors,
    ReservedGroup::CashInHand,
    ReservedGroup::BankAccounts,
    ReservedGroup::BankOd,
    ReservedGroup::DutiesAndTaxes,
];

/// A stock item offered by the type-ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemHit {
    /// The item.
    pub id: StockItemId,
    /// Its name.
    pub name: String,
    /// The alias that matched, when the name itself did not match as well.
    pub via_alias: Option<String>,
    /// Symbol of the item's unit, when the unit exists.
    pub unit: Option<String>,
}

/// 0 exact, 1 prefix, 2 a word starts with it, 3 contains it; `None` for no match. The one
/// ranking of every type-ahead, without its scattered-letters rung ([`crate::ui::rank`]).
fn item_rank(candidate: &str, query: &str) -> Option<u8> {
    crate::ui::rank::match_rank_close(candidate, query).map(crate::ui::rank::MatchRank::number)
}

/// Stock items whose name or alias matches `query`, best match first then by name, at most 50.
/// An empty query lists every item.
#[must_use]
pub fn search_items(masters: &Masters, query: &str) -> Vec<ItemHit> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<((u8, usize, String, StockItemId), ItemHit)> = Vec::new();
    for item in masters.stock_items.values() {
        let name_lower = item.name.to_lowercase();
        let mut best: Option<(u8, Option<String>)> = if q.is_empty() {
            Some((4, None))
        } else {
            item_rank(&name_lower, &q).map(|r| (r, None))
        };
        // An empty query matches by name alone: no alias was typed, so none can be the reason.
        for alias in item.aliases.iter().filter(|_| !q.is_empty()) {
            if let Some(r) = item_rank(&alias.to_lowercase(), &q)
                && best.as_ref().is_none_or(|(b, _)| r < *b)
            {
                best = Some((r, Some(alias.clone())));
            }
        }
        let Some((rank, via_alias)) = best else {
            continue;
        };
        let unit = masters.units.get(&item.unit).map(|u| u.symbol.clone());
        found.push((
            (
                rank,
                if q.is_empty() {
                    0
                } else {
                    crate::ui::rank::length_key(&name_lower)
                },
                name_lower,
                item.id,
            ),
            ItemHit {
                id: item.id,
                name: item.name.clone(),
                via_alias,
                unit,
            },
        ));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.truncate(PICKER_LIMIT);
    found.into_iter().map(|(_, hit)| hit).collect()
}

/// The ledgers matching `query`, without the "create" entry: on this screen Alt+C opens the create
/// form instead (the `create` submodule).
pub(super) fn ledger_hits(
    masters: &Masters,
    query: &str,
    recents: &[LedgerId],
    balances: &BTreeMap<LedgerId, SignedAmount>,
) -> Vec<LedgerHit> {
    search_ledgers(masters, query, recents, balances)
        .into_iter()
        .filter_map(|item| match item {
            PickerItem::Ledger(hit) => Some(hit),
            PickerItem::Create { .. } => None,
        })
        .collect()
}
fn ledger_label(hit: &LedgerHit) -> String {
    let balance = hit.balance.map(|balance| {
        let side = match balance.side {
            DrCr::Dr => "Dr",
            DrCr::Cr => "Cr",
        };
        format!("{} {side}", format_inr(balance.amount))
    });
    crate::screens::voucher_entry::ledger_row_label(hit, balance)
}

fn item_label(hit: &ItemHit) -> String {
    let mut parts = vec![hit.name.clone()];
    if let Some(alias) = &hit.via_alias {
        parts.push(format!("(alias {alias})"));
    }
    if let Some(unit) = &hit.unit {
        parts.push(format!("per {unit}"));
    }
    parts.join("   ")
}

impl ItemInvoiceScreen {
    /// The ledgers the field `pick` lists for `query`, best first ([`search_ledgers_preferring`]).
    ///
    /// - Party: cash and bank ledgers and the parties (Sundry Debtors and Sundry Creditors),
    ///   "Select Cash or Bank for cash sales and the party name for credit sales"
    ///   (<https://help.tallysolutions.com/sales-of-goods-services/>, read 2026-12-01), and for
    ///   a purchase "For credit purchases, select the supplier ledger"
    ///   (<https://help.tallysolutions.com/tally-prime/purchase-process/purchase-goods-and-services-tally/>,
    ///   read 2026-12-01).
    /// - Sales or purchase ledger: the ledgers under Sales Accounts for a sale or credit note,
    ///   Purchase Accounts for a purchase or debit note. The product lists a ledger here when its
    ///   "Inventory values are affected" option is on
    ///   (<https://help.tallysolutions.com/tally-prime/accounting-and-inventory/accounting-faq/>,
    ///   read 2026-12-01), which our masters do not keep; the group is the nearest rule we have
    ///   (PARITY-GAPS, "UX review (s29)").
    /// - Particulars: every ledger.
    ///
    /// Other ledgers are not hidden: they follow the usual ones once a name is typed, as the
    /// product shows a ledger it does not list by default when it is typed.
    pub(super) fn field_choices(
        &self,
        masters: &Masters,
        pick: Pick,
        query: &str,
    ) -> Vec<LedgerHit> {
        let usual: &[ReservedGroup] = match (pick, self.draft.caption_kind()) {
            (Pick::Party, _) => &[
                ReservedGroup::SundryDebtors,
                ReservedGroup::SundryCreditors,
                ReservedGroup::CashInHand,
                ReservedGroup::BankAccounts,
                ReservedGroup::BankOd,
            ],
            (Pick::Account, InvoiceKind::Sales | InvoiceKind::CreditNote) => {
                &[ReservedGroup::SalesAccounts]
            }
            (Pick::Account, InvoiceKind::Purchase | InvoiceKind::DebitNote) => {
                &[ReservedGroup::PurchaseAccounts]
            }
            (Pick::Particular(_) | Pick::Item(_), _) => {
                return ledger_hits(masters, query, &self.recents, &self.balances);
            }
        };
        // The goods' value never goes to a party, cash, bank or tax ledger, so the sales or
        // purchase ledger is never one of those, typed or not. A company with no sales or
        // purchase ledger yet is offered every other ledger.
        let account = matches!(pick, Pick::Account);
        let suits = |l: &Ledger| !account || !is_under(masters, l, &NOT_AN_ACCOUNT);
        let no_usual = account
            && !masters
                .ledgers
                .values()
                .any(|l| is_under(masters, l, usual));
        search_ledgers_preferring(masters, query, &self.recents, &self.balances, |l| {
            if no_usual {
                suits(l)
            } else {
                is_under(masters, l, usual)
            }
        })
        .into_iter()
        .filter_map(|item| match item {
            PickerItem::Ledger(hit) => Some(hit),
            PickerItem::Create { .. } => None,
        })
        .filter(|hit| masters.ledgers.get(&hit.id).is_none_or(suits))
        .collect()
    }

    fn pick_kind(&self) -> Option<Pick> {
        match self.focus {
            Field::Party => self.draft.party.is_none().then_some(Pick::Party),
            Field::Account => self.draft.account.is_none().then_some(Pick::Account),
            Field::Item(i) => self
                .draft
                .rows
                .get(i)
                .filter(|r| r.item.is_none())
                .map(|_| Pick::Item(i)),
            Field::Ledger(i) => self
                .draft
                .particulars
                .get(i)
                .filter(|r| r.ledger.is_none())
                .map(|_| Pick::Particular(i)),
            Field::Date
            | Field::Number
            | Field::ReceivedIn
            | Field::Place
            | Field::Reference
            | Field::ReferenceDate
            | Field::SupplyDate
            | Field::Accepted
            | Field::DeliveryAddress
            | Field::DeliveryState
            | Field::Delivery(_)
            | Field::Qty(_)
            | Field::Billed(_)
            | Field::Rate(_)
            | Field::Discount(_)
            | Field::Amount(_)
            | Field::LedgerAmount(_)
            | Field::BillKind(_)
            | Field::BillName(_)
            | Field::BillAmount(_)
            | Field::Export(_)
            | Field::Narration => None,
        }
    }

    /// The lines of the open type-ahead list; empty when none is open.
    #[must_use]
    pub fn pick_labels(&self, masters: &Masters) -> Vec<String> {
        let Some(kind) = self.pick_kind() else {
            return Vec::new();
        };
        match kind {
            Pick::Party => {
                let hits = self.field_choices(masters, Pick::Party, &self.draft.party_text);
                hits.iter().map(ledger_label).collect()
            }
            Pick::Account => {
                let hits = self.field_choices(masters, Pick::Account, &self.draft.account_text);
                hits.iter().map(ledger_label).collect()
            }
            Pick::Item(i) => {
                let text = self.draft.rows.get(i).map_or("", |r| r.item_text.as_str());
                search_items(masters, text).iter().map(item_label).collect()
            }
            Pick::Particular(i) => {
                let text = self
                    .draft
                    .particulars
                    .get(i)
                    .map_or("", |r| r.ledger_text.as_str());
                let hits = self.field_choices(masters, Pick::Particular(i), text);
                hits.iter().map(ledger_label).collect()
            }
        }
    }

    /// The lines of the list as drawn: the choices, then "Create" with the typed name
    /// (`design/mock-v2/index.html`, `taDraw`).
    pub(super) fn list_rows(&self, masters: &Masters) -> Vec<String> {
        if self.on_port_code() {
            return self.port_rows();
        }
        let mut rows = self.pick_labels(masters);
        if let Some(name) = self.typed_name() {
            let key = match self.pick_kind() {
                Some(Pick::Item(_)) => "invoice.create_item_row",
                Some(Pick::Party | Pick::Account | Pick::Particular(_)) | None => {
                    "voucher.create_ledger_row"
                }
            };
            rows.push(self.tr.tf(key, &[("name", name)]));
        }
        rows
    }

    /// Whether the highlighted line is "Create".
    pub(super) fn on_create_row(&self, masters: &Masters) -> bool {
        self.typed_name().is_some() && self.pick_index >= self.pick_labels(masters).len()
    }

    /// What was typed in the field with the keyboard, while it holds no master yet.
    fn typed_name(&self) -> Option<&str> {
        let text = match self.pick_kind()? {
            Pick::Party => self.draft.party_text.as_str(),
            Pick::Account => self.draft.account_text.as_str(),
            Pick::Item(i) => self.draft.rows.get(i)?.item_text.as_str(),
            Pick::Particular(i) => self.draft.particulars.get(i)?.ledger_text.as_str(),
        };
        Some(text.trim()).filter(|t| !t.is_empty())
    }

    /// `true` while the field that has the keyboard holds an unfinished search.
    pub(super) fn searching(&self) -> bool {
        let text = match self.pick_kind() {
            Some(Pick::Party) => self.draft.party_text.as_str(),
            Some(Pick::Account) => self.draft.account_text.as_str(),
            Some(Pick::Item(i)) => self.draft.rows.get(i).map_or("", |r| r.item_text.as_str()),
            Some(Pick::Particular(i)) => self
                .draft
                .particulars
                .get(i)
                .map_or("", |r| r.ledger_text.as_str()),
            None => return false,
        };
        !text.trim().is_empty()
    }

    pub(super) fn clear_search(&mut self) {
        match self.pick_kind() {
            Some(Pick::Party) => self.set_party_text(""),
            Some(Pick::Account) => self.set_account_text(""),
            Some(Pick::Item(i)) => self.set_item_text(i, ""),
            Some(Pick::Particular(i)) => self.set_particular_text(i, ""),
            None => {}
        }
    }
}
