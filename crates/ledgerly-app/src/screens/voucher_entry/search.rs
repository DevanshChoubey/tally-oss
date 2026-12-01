//! The ledger type-ahead: ranking ledgers for a typed query ([`search_ledgers`]).

use std::collections::BTreeMap;

use ledgerly_core::{LedgerId, SignedAmount};
use ledgerly_model::{Ledger, Masters, ReservedGroup};

/// How many type-ahead items are listed at most.
const PICKER_LIMIT: usize = 50;

/// A ledger offered by the type-ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerHit {
    /// The ledger.
    pub id: LedgerId,
    /// Its name.
    pub name: String,
    /// The alias that matched, when the name itself did not match as well.
    pub via_alias: Option<String>,
    /// GSTIN, for parties that have one.
    pub gstin: Option<String>,
    /// Current balance as supplied by the host; `None` when not supplied.
    pub balance: Option<SignedAmount>,
    /// Whether the ledger is among the recently used.
    pub recent: bool,
    /// The name of the group the ledger is under, which the list shows on the right of the row
    /// (UX review F-06); `None` when the ledger has no group.
    pub group: Option<String>,
}

/// One line of the type-ahead list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerItem {
    /// An existing ledger.
    Ledger(LedgerHit),
    /// "Create a ledger with the typed name".
    Create {
        /// The typed name.
        name: String,
    },
}

/// How well the lowercase `candidate` matches the lowercase `query`: 0 exact, 1 prefix, 2 a word
/// starts with it, 3 contains it, 4 its letters appear in order. `None` for no match. The one
/// ranking of every type-ahead ([`crate::ui::rank`]).
fn match_rank(candidate: &str, query: &str) -> Option<u8> {
    crate::ui::rank::match_rank(candidate, query).map(crate::ui::rank::MatchRank::number)
}

/// The best rank of a ledger's name (given lowercase as `name_lower`) or aliases for the
/// lowercase `q`, and the alias that gave it when it beat the name. An empty query matches
/// everything with rank 5.
fn best_match(ledger: &Ledger, name_lower: &str, q: &str) -> Option<(u8, Option<String>)> {
    if q.is_empty() {
        return Some((5, None));
    }
    let mut best = match_rank(name_lower, q).map(|r| (r, None));
    for alias in &ledger.aliases {
        if let Some(r) = match_rank(&alias.to_lowercase(), q)
            && best.as_ref().is_none_or(|(b, _)| r < *b)
        {
            best = Some((r, Some(alias.clone())));
        }
    }
    best
}

/// Ledgers matching `query` (name or alias; exact, prefix, word, substring, then in-order
/// letters), at most 50.
///
/// Order: an exact name or alias match first; then ledgers in `recents` (most recent first);
/// then the rest by match quality and name. An empty query lists every ledger, recents first.
/// When the query is not exactly an existing name, a [`PickerItem::Create`] item ends the list.
#[must_use]
pub fn search_ledgers(
    masters: &Masters,
    query: &str,
    recents: &[LedgerId],
    balances: &BTreeMap<LedgerId, SignedAmount>,
) -> Vec<PickerItem> {
    search_ledgers_where(masters, query, recents, balances, |_| true)
}

/// [`search_ledgers`] for a field whose usual ledgers are the ones `usual` accepts. An empty
/// query lists only those; a typed query lists the usual ledgers that match first, then the other
/// ledgers that match. This is how the accounting product treats ledgers a field does not list by
/// default: "You need to either select Show More or start typing Cash or Bank to see the ledger
/// options" (<https://help.tallysolutions.com/tally-prime/accounting/payments-and-receipts-tally/>,
/// read 2026-12-01). Nothing is refused here; the engine decides what may be posted.
#[must_use]
pub fn search_ledgers_preferring(
    masters: &Masters,
    query: &str,
    recents: &[LedgerId],
    balances: &BTreeMap<LedgerId, SignedAmount>,
    usual: impl Fn(&Ledger) -> bool,
) -> Vec<PickerItem> {
    if query.trim().is_empty() {
        let listed = search_ledgers_where(masters, query, recents, balances, &usual);
        // A company with none of the usual ledgers gets every ledger, never an empty list.
        return if listed.is_empty() {
            search_ledgers(masters, query, recents, balances)
        } else {
            listed
        };
    }
    let mut items = search_ledgers_where(masters, query, recents, balances, &usual);
    let create = match items.last() {
        Some(PickerItem::Create { .. }) => items.pop(),
        Some(PickerItem::Ledger(_)) | None => None,
    };
    let others = search_ledgers_where(masters, query, recents, balances, |l| !usual(l));
    items.extend(
        others
            .into_iter()
            .filter(|item| matches!(item, PickerItem::Ledger(_))),
    );
    items.truncate(PICKER_LIMIT);
    items.extend(create);
    items
}

/// The type-ahead line for a ledger (UX review F-06): the name, then on the right in the quiet
/// ink its group, the alias that matched, `balance` (already written by the caller from the
/// figure the host supplied) and the GSTIN, joined with " · ". The list painter splits the name
/// from the rest at the first three spaces ([`crate::screens::voucher_sheet::split_entry`]).
#[must_use]
pub fn ledger_row_label(hit: &LedgerHit, balance: Option<String>) -> String {
    let mut rest: Vec<String> = Vec::new();
    rest.extend(hit.group.clone());
    if let Some(alias) = &hit.via_alias {
        rest.push(format!("alias {alias}"));
    }
    rest.extend(balance);
    rest.extend(hit.gstin.clone());
    if rest.is_empty() {
        hit.name.clone()
    } else {
        format!("{}   {}", hit.name, rest.join(" · "))
    }
}

/// Whether `ledger` sits under one of the reserved groups `under` (directly or through
/// sub-groups).
#[must_use]
pub fn is_under(masters: &Masters, ledger: &Ledger, under: &[ReservedGroup]) -> bool {
    let mut group = ledger.group;
    // A parent loop cannot hold more groups than there are, so the walk always ends.
    for _ in 0..=masters.groups.len() {
        let Some(g) = group.and_then(|id| masters.groups.get(&id)) else {
            return false;
        };
        if g.reserved.is_some_and(|r| under.contains(&r)) {
            return true;
        }
        group = g.parent;
    }
    false
}

/// [`search_ledgers`] over the ledgers `keep` accepts (the Account field of a payment, receipt
/// or contra lists only cash and bank ledgers, [`is_cash_or_bank`]). The Create item is still
/// offered only when no ledger at all has the typed name, so a name is never offered twice.
#[must_use]
pub fn search_ledgers_where(
    masters: &Masters,
    query: &str,
    recents: &[LedgerId],
    balances: &BTreeMap<LedgerId, SignedAmount>,
    keep: impl Fn(&Ledger) -> bool,
) -> Vec<PickerItem> {
    type SortKey = (u8, usize, u8, usize, String, LedgerId);
    let typed = query.trim();
    let q = typed.to_lowercase();
    let mut exists = false;
    let mut scored: Vec<(SortKey, &Ledger, Option<String>)> = Vec::new();
    for ledger in masters.ledgers.values() {
        let name_lower = ledger.name.to_lowercase();
        exists = exists || name_lower == q;
        if !keep(ledger) {
            continue;
        }
        let Some((rank, via_alias)) = best_match(ledger, &name_lower, &q) else {
            continue;
        };
        let recent_pos = recents.iter().position(|r| *r == ledger.id);
        let key = (
            u8::from(rank != 0),
            recent_pos.unwrap_or(usize::MAX),
            rank,
            // Within a rank the shorter name first: "sal" lists Sales before Salaries (F-06). An
            // empty query lists by name alone.
            if q.is_empty() {
                0
            } else {
                crate::ui::rank::length_key(&name_lower)
            },
            name_lower,
            ledger.id,
        );
        scored.push((key, ledger, via_alias));
    }
    // Only the best PICKER_LIMIT are listed: partition them out before sorting, so a company with
    // tens of thousands of ledgers does not pay a full sort on every frame. Keys end in the ledger
    // id, so they are distinct and the order is total.
    if scored.len() > PICKER_LIMIT {
        let _partitioned = scored.select_nth_unstable_by(PICKER_LIMIT, |a, b| a.0.cmp(&b.0));
        scored.truncate(PICKER_LIMIT);
    }
    scored.sort_by_cached_key(|entry| entry.0.clone());
    let mut items: Vec<PickerItem> = scored
        .into_iter()
        .map(|(key, ledger, via_alias)| {
            PickerItem::Ledger(LedgerHit {
                id: ledger.id,
                name: ledger.name.clone(),
                via_alias,
                gstin: ledger
                    .party
                    .as_ref()
                    .and_then(|p| p.gstin.as_ref())
                    .map(|g| g.as_str().to_owned()),
                balance: balances.get(&ledger.id).copied(),
                recent: key.1 != usize::MAX,
                group: ledger
                    .group
                    .and_then(|g| masters.groups.get(&g))
                    .map(|g| g.name.clone()),
            })
        })
        .collect();
    if !q.is_empty() && !exists {
        items.push(PickerItem::Create {
            name: typed.to_owned(),
        });
    }
    items
}

/// Whether `ledger` sits under Cash-in-Hand, Bank Accounts or Bank OD A/c (directly or through
/// sub-groups): the ledgers a single-entry Account field and a contra line take.
///
/// The accounting product's pages say to "select the Cash ledger under Account" or "Under
/// Account, select the required Bank ledger" for a payment
/// (<https://help.tallysolutions.com/payments-and-receipts-tally/>), "Select the Cash ledger under
/// Account" for a receipt (<https://help.tallysolutions.com/record-receipt-transactions/>) and
/// "Select the Cash/Bank ledger account ... in the Account field" for a contra
/// (<https://help.tallysolutions.com/record-contra-entry/>), all read 2026-11-27. No page lists
/// the field's choices outright, so the three reserved groups that hold cash and bank accounts
/// are a derived rule.
#[must_use]
pub fn is_cash_or_bank(masters: &Masters, ledger: &Ledger) -> bool {
    let mut group = ledger.group;
    // A parent loop cannot hold more groups than there are, so the walk always ends.
    for _ in 0..=masters.groups.len() {
        let Some(g) = group.and_then(|id| masters.groups.get(&id)) else {
            return false;
        };
        match g.reserved {
            Some(
                ReservedGroup::CashInHand | ReservedGroup::BankAccounts | ReservedGroup::BankOd,
            ) => {
                return true;
            }
            Some(_) | None => group = g.parent,
        }
    }
    false
}
