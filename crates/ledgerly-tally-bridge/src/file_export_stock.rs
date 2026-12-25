//! Units, stock groups, godowns and stock items in the import form (round s80), so a company's
//! items go out with their GST details ([`crate::file_export_gst`]) and read back through
//! [`crate::file_import`]. The tags are the ones `stock::unit`, `stock::stock_group`,
//! `stock::godown` and `stock::stock_item` read (sources in that module's docs).
//!
//! An item is left out whole, with the reason, when a number would not read back: opening stock
//! in a batch, an item kept in batches, standard-cost valuation, or an opening in a godown the
//! books do not hold. What an item holds beyond that and the form cannot carry (alternate unit,
//! standard costs, price lists, standard selling prices, bills of materials, the ineligible-ITC
//! setting, manufacturing and expiry tracking) is listed by name, as for a ledger.

use std::collections::BTreeSet;

use ledgerly_core::{StockGroupId, UnitId};
use ledgerly_model::{
    Books, Godown, Masters, StockGroup, StockItem, Unit, UnitKind, ValuationMethod,
};
use ledgerly_tally_xml::masters::{RawElement, TallyMaster};

use crate::file_export::{LeftOut, leaf, record, reference};
use crate::file_export_gst::item_tags;

fn branch(name: &str, children: Vec<RawElement>) -> RawElement {
    RawElement {
        name: name.to_owned(),
        attributes: Vec::new(),
        text: String::new(),
        children,
    }
}

fn symbol_of(m: &Masters, id: UnitId) -> Option<String> {
    m.units.get(&id).map(|u| u.symbol.clone())
}

/// Units with the ones a compound unit is made of before it.
fn units_parts_first(m: &Masters) -> Vec<&Unit> {
    let mut done: BTreeSet<UnitId> = BTreeSet::new();
    let mut out: Vec<&Unit> = Vec::new();
    for _ in 0..=m.units.len() {
        for u in m.units.values() {
            if done.contains(&u.id) {
                continue;
            }
            let ready = match &u.kind {
                UnitKind::Simple => true,
                UnitKind::Compound { first, second, .. } => {
                    done.contains(first) && done.contains(second)
                }
            };
            if ready {
                done.insert(u.id);
                out.push(u);
            }
        }
    }
    out
}

fn unit_master(m: &Masters, u: &Unit, left_out: &mut Vec<LeftOut>) -> Option<TallyMaster> {
    let object = format!("unit '{}'", u.symbol);
    let mut extra = Vec::new();
    match &u.kind {
        UnitKind::Simple => {
            extra.push(leaf("ISSIMPLEUNIT", "Yes"));
            extra.push(leaf("DECIMALPLACES", u.decimals.to_string()));
        }
        UnitKind::Compound {
            first,
            factor,
            second,
        } => {
            extra.push(leaf("ISSIMPLEUNIT", "No"));
            extra.push(leaf("BASEUNITS", symbol_of(m, *first)?));
            extra.push(leaf("ADDITIONALUNITS", symbol_of(m, *second)?));
            extra.push(leaf("CONVERSION", factor.to_string()));
            if u.decimals != 0 {
                left_out.push(LeftOut {
                    object: object.clone(),
                    reason: "its decimal places not exported: a compound unit reads back with none"
                        .to_owned(),
                });
            }
        }
    }
    if !u.formal_name.is_empty() {
        extra.push(leaf("ORIGINALNAME", u.formal_name.as_str()));
    }
    if u.uqc.is_some() {
        left_out.push(LeftOut {
            object,
            reason: "its GST unit quantity code not exported: the import form has no field for it \
                     yet"
            .to_owned(),
        });
    }
    Some(TallyMaster::Unit(record(
        reference(u.tally.as_ref(), "unit", u.id.0),
        &u.symbol,
        None,
        extra,
    )))
}

fn stock_groups_parents_first(m: &Masters) -> Vec<&StockGroup> {
    let depth = |g: &StockGroup| {
        let mut d = 0usize;
        let mut cur = g.parent;
        while let Some(p) = cur {
            d = d.saturating_add(1);
            if d > m.stock_groups.len() {
                break;
            }
            cur = m.stock_groups.get(&p).and_then(|g| g.parent);
        }
        d
    };
    let mut out: Vec<&StockGroup> = m.stock_groups.values().collect();
    out.sort_by_key(|g| (depth(g), g.id));
    out
}

fn stock_group_name(m: &Masters, id: Option<StockGroupId>) -> Option<String> {
    id.and_then(|id| m.stock_groups.get(&id))
        .map(|g| g.name.clone())
}

fn godowns_parents_first(m: &Masters) -> Vec<&Godown> {
    let depth = |g: &Godown| {
        let mut d = 0usize;
        let mut cur = g.parent;
        while let Some(p) = cur {
            d = d.saturating_add(1);
            if d > m.godowns.len() {
                break;
            }
            cur = m.godowns.get(&p).and_then(|g| g.parent);
        }
        d
    };
    let mut out: Vec<&Godown> = m.godowns.values().collect();
    out.sort_by_key(|g| (depth(g), g.id));
    out
}

/// What stops an item being written whole, if anything.
fn item_blocker(m: &Masters, item: &StockItem) -> Option<String> {
    if item.batches_enabled || item.opening.iter().any(|o| o.batch.is_some()) {
        return Some(
            "it is kept in batches, which the file import does not read back yet (pending)"
                .to_owned(),
        );
    }
    match item.valuation {
        ValuationMethod::StandardCost => {
            return Some(
                "its valuation is standard cost, whose dated costs the file import does not read"
                    .to_owned(),
            );
        }
        ValuationMethod::AverageCost
        | ValuationMethod::Fifo
        | ValuationMethod::LastPurchaseCost => {}
    }
    if item
        .opening
        .iter()
        .any(|o| !m.godowns.contains_key(&o.godown))
    {
        return Some("its opening stock is in a godown that is not in the books".to_owned());
    }
    None
}

fn costing_method(v: ValuationMethod) -> Option<&'static str> {
    match v {
        ValuationMethod::AverageCost => Some("Average Cost"),
        ValuationMethod::Fifo => Some("FIFO"),
        ValuationMethod::LastPurchaseCost => Some("Last Purchase Cost"),
        ValuationMethod::StandardCost => None,
    }
}

/// What an item holds that the form has no field for.
fn item_lost(item: &StockItem) -> Vec<&'static str> {
    let mut lost = Vec::new();
    if item.alt_unit.is_some() {
        lost.push("alternate unit");
    }
    if !item.standard_costs.is_empty() {
        lost.push("standard costs");
    }
    if !item.prices.is_empty() || !item.standard_prices.is_empty() {
        lost.push("price lists and standard selling prices");
    }
    if !item.boms.is_empty() {
        lost.push("bills of materials");
    }
    if item.ineligible_itc.is_some() {
        lost.push("the ineligible-ITC setting");
    }
    if item.track_mfg_date || item.use_expiry_dates {
        lost.push("manufacturing and expiry date tracking");
    }
    lost
}

fn opening_blocks(m: &Masters, item: &StockItem, unit: &str) -> Vec<RawElement> {
    let mut out = Vec::new();
    for o in &item.opening {
        let Some(godown) = m.godowns.get(&o.godown) else {
            continue;
        };
        out.push(branch(
            "BATCHALLOCATIONS.LIST",
            vec![
                leaf("GODOWNNAME", godown.name.as_str()),
                leaf("OPENINGBALANCE", format!("{} {unit}", o.qty.0)),
                leaf("OPENINGRATE", format!("{}/{unit}", o.rate.0)),
            ],
        ));
    }
    out
}

fn item_master(m: &Masters, item: &StockItem, left_out: &mut Vec<LeftOut>) -> Option<TallyMaster> {
    let object = format!("stock item '{}'", item.name);
    let unit = symbol_of(m, item.unit);
    let method = costing_method(item.valuation);
    let blocker = item_blocker(m, item);
    let reason = match (&unit, method, &blocker) {
        (_, _, Some(why)) => Some(why.clone()),
        (None, _, None) => Some("its unit is not in the books".to_owned()),
        (Some(_), None, None) => Some("its costing method cannot be written".to_owned()),
        (Some(_), Some(_), None) => None,
    };
    if let Some(reason) = reason {
        left_out.push(LeftOut {
            object,
            reason: format!("the whole item is left out: {reason}"),
        });
        return None;
    }
    let (Some(unit), Some(method)) = (unit, method) else {
        return None;
    };
    let mut extra = vec![
        leaf("BASEUNITS", unit.as_str()),
        leaf("COSTINGMETHOD", method),
    ];
    if !item.aliases.is_empty() {
        let names = item
            .aliases
            .iter()
            .map(|a| leaf("NAME", a.as_str()))
            .collect();
        extra.push(branch("NAME.LIST", names));
    }
    extra.extend(opening_blocks(m, item, &unit));
    let (gst, mut lost) = item_tags(item);
    extra.extend(gst);
    lost.extend(item_lost(item));
    if !lost.is_empty() {
        left_out.push(LeftOut {
            object,
            reason: format!(
                "{} not exported: the import form has no field for them yet",
                lost.join(", ")
            ),
        });
    }
    Some(TallyMaster::StockItem(record(
        reference(item.tally.as_ref(), "stockitem", item.id.0),
        &item.name,
        stock_group_name(m, item.group),
        extra,
    )))
}

/// Units, stock groups, godowns (not Main Location, which every company has) and stock items,
/// in that order, so each name a master uses is read before it.
pub(crate) fn inventory_masters(
    books: &Books,
    out: &mut Vec<TallyMaster>,
    left_out: &mut Vec<LeftOut>,
) {
    let m = &books.masters;
    for u in units_parts_first(m) {
        match unit_master(m, u, left_out) {
            Some(master) => out.push(master),
            None => left_out.push(LeftOut {
                object: format!("unit '{}'", u.symbol),
                reason: "a unit it is made of is not in the books".to_owned(),
            }),
        }
    }
    for g in stock_groups_parents_first(m) {
        out.push(TallyMaster::StockGroup(record(
            reference(g.tally.as_ref(), "stockgroup", g.id.0),
            &g.name,
            stock_group_name(m, g.parent),
            Vec::new(),
        )));
        if g.ineligible_itc.is_some() {
            left_out.push(LeftOut {
                object: format!("stock group '{}'", g.name),
                reason: "the ineligible-ITC setting not exported: the import form has no field \
                         for it yet"
                    .to_owned(),
            });
        }
    }
    for g in godowns_parents_first(m) {
        if g.id == ledgerly_model::seed_godowns::MAIN_LOCATION {
            continue;
        }
        out.push(TallyMaster::Godown(record(
            reference(g.tally.as_ref(), "godown", g.id.0),
            &g.name,
            g.parent
                .and_then(|p| m.godowns.get(&p))
                .map(|p| p.name.clone()),
            Vec::new(),
        )));
    }
    left_out.extend(
        m.godowns
            .values()
            .filter(|g| g.gst_place.is_some())
            .map(|g| LeftOut {
                object: format!("godown '{}'", g.name),
                reason: "the GSTIN it is under not exported: the import form has no field for it"
                    .to_owned(),
            }),
    );
    for item in m.stock_items.values() {
        if let Some(master) = item_master(m, item, left_out) {
            out.push(master);
        }
    }
}
