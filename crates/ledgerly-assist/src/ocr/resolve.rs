//! Resolving what was read against the company's masters. Nothing is invented: an id is given only
//! when exactly one master fits.

use ledgerly_core::{Decimal, Gstin, LedgerId, Rate, StockItemId};
use ledgerly_model::{Masters, TaxLedgerKind};

use super::RejectedField;
use crate::proposal::Transcribed;

pub(super) fn add_unique(list: &mut Vec<String>, name: String) {
    if !list.contains(&name) {
        list.push(name);
    }
}

fn normalise(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// How the party read from the bill relates to the party ledgers.
#[derive(Debug, PartialEq, Eq)]
enum PartyMatch {
    Resolved(LedgerId),
    /// The name and the GSTIN point at different ledgers.
    Conflict,
    /// More than one ledger fits.
    Ambiguous,
    NoMatch,
}

fn classify_party(by_gstin: &[LedgerId], by_name: &[LedgerId]) -> PartyMatch {
    match (by_gstin, by_name) {
        ([g], names) if names.is_empty() || names.contains(g) => PartyMatch::Resolved(*g),
        ([_], _) => PartyMatch::Conflict,
        ([], [n]) => PartyMatch::Resolved(*n),
        ([], []) => PartyMatch::NoMatch,
        _ => PartyMatch::Ambiguous,
    }
}

/// Party ledgers whose GSTIN on file is the one read from the bill.
fn party_ids_by_gstin(masters: &Masters, gstin: &Gstin) -> Vec<LedgerId> {
    masters
        .ledgers
        .iter()
        .filter(|(_, l)| {
            l.party
                .as_ref()
                .is_some_and(|p| p.gstins().any(|on_file| on_file == gstin))
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Party ledgers whose name or alias is the name read from the bill (case and spacing ignored).
fn party_ids_by_name(masters: &Masters, name: &str) -> Vec<LedgerId> {
    let wanted = normalise(name);
    masters
        .ledgers
        .iter()
        .filter(|(_, l)| l.party.is_some())
        .filter(|(_, l)| {
            normalise(&l.name) == wanted || l.aliases.iter().any(|a| normalise(a) == wanted)
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Finds the party ledger. A valid GSTIN on file is a stronger key than a name. Nothing is
/// invented: no match means the party name is suggested for creation.
pub(super) fn resolve_party(
    masters: &Masters,
    name: Option<&Transcribed<String>>,
    gstin: Option<&Transcribed<String>>,
    rejected: &mut Vec<RejectedField>,
    create_ledgers: &mut Vec<String>,
) -> Option<LedgerId> {
    let by_gstin = gstin
        .and_then(|g| Gstin::parse(&g.value).ok())
        .map_or_else(Vec::new, |g| party_ids_by_gstin(masters, &g));
    let by_name = name.map_or_else(Vec::new, |n| party_ids_by_name(masters, &n.value));
    match classify_party(&by_gstin, &by_name) {
        PartyMatch::Resolved(id) => Some(id),
        PartyMatch::Conflict => {
            rejected.push(RejectedField {
                field: "party".to_owned(),
                text: name.map_or_else(String::new, |n| n.value.clone()),
                reason: "the party name and the GSTIN on the bill match different ledgers; \
                         choose the party yourself"
                    .to_owned(),
            });
            None
        }
        PartyMatch::Ambiguous => None,
        PartyMatch::NoMatch => {
            if let Some(n) = name {
                add_unique(create_ledgers, n.value.clone());
            }
            None
        }
    }
}

/// How a tax head on the bill relates to the tax ledgers.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TaxMatch {
    One(LedgerId),
    Ambiguous,
    NoMatch,
}

/// Finds the tax ledger of this kind. With a rate read from the bill, a ledger fixed to that rate
/// is preferred, else a ledger with no fixed rate; a ledger fixed to another rate never fits.
/// Without a rate on the bill, only a ledger with no fixed rate can be chosen: a ledger fixed to a
/// rate cannot be shown to fit a line that states no rate.
pub(super) fn resolve_tax(
    masters: &Masters,
    kind: TaxLedgerKind,
    rate: Option<Decimal>,
) -> TaxMatch {
    let of_kind: Vec<(LedgerId, Option<Rate>)> = masters
        .ledgers
        .iter()
        .filter_map(|(id, l)| {
            l.tax
                .filter(|t| t.kind == kind)
                .map(|t| (*id, t.rate_percent))
        })
        .collect();
    let ids_where = |keep: &dyn Fn(Option<Rate>) -> bool| -> Vec<LedgerId> {
        of_kind
            .iter()
            .filter(|entry| keep(entry.1))
            .map(|entry| entry.0)
            .collect()
    };
    let pool = match rate {
        Some(wanted) => {
            let exact = ids_where(&|r| r == Some(Rate(wanted)));
            if exact.is_empty() {
                ids_where(&|r| r.is_none())
            } else {
                exact
            }
        }
        None => ids_where(&|r| r.is_none()),
    };
    match pool.as_slice() {
        [one] => TaxMatch::One(*one),
        [] => TaxMatch::NoMatch,
        _ => TaxMatch::Ambiguous,
    }
}

/// The one stock item whose name or alias is exactly `name`, case and spacing ignored. None when
/// no item or more than one fits: a near match is never taken.
pub(super) fn resolve_item(masters: &Masters, name: &str) -> Option<StockItemId> {
    let wanted = normalise(name);
    let mut found = masters.stock_items.values().filter(|item| {
        normalise(&item.name) == wanted || item.aliases.iter().any(|a| normalise(a) == wanted)
    });
    match (found.next(), found.next()) {
        (Some(one), None) => Some(one.id),
        _ => None,
    }
}
