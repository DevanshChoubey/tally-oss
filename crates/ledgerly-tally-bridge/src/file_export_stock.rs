//! Units, stock groups, godowns and stock items in the import form (round s80), so a company's
//! items go out with their GST details ([`crate::file_export_gst`]) and read back through
//! [`crate::file_import`]. The tags are the ones `stock::unit`, `stock::stock_group`,
//! `stock::godown` and `stock::stock_item` read (sources in that module's docs).
//!
//! An item is left out whole, with the reason, when a number would not read back: an opening in a
//! godown or a batch the books do not hold. Since round s111 an item kept in batches goes out with its
//! settings, its openings in batches and their dates, and an item with its price lists, standard
//! costs and standard selling prices. An alternate unit goes out when an opening quantity can be
//! written exactly in both units, which is how the import tells which way its conversion goes
//! ([`crate::alt_unit`]); otherwise it is listed. What the form cannot carry (bills of materials,
//! the ineligible-ITC setting) is listed by name, as for a ledger.

use std::collections::BTreeSet;

use ledgerly_core::{StockGroupId, UnitId};
use ledgerly_model::{
    Batch, Books, Godown, Masters, OpeningStock, StandardCost, StockGroup, StockItem, Unit,
    UnitKind, ValuationMethod,
};
use ledgerly_tally_xml::masters::{RawElement, TallyMaster};

use crate::batch_dates::{EXPIRY_TAG, MFG_TAG};
use crate::file_export::{LeftOut, leaf, record, reference, yes_no};
use crate::file_export_gst::{file_date, item_tags};
use crate::quantity::exact_div;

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
pub(crate) fn item_blocker(m: &Masters, item: &StockItem) -> Option<String> {
    if item
        .opening
        .iter()
        .any(|o| !m.godowns.contains_key(&o.godown))
    {
        return Some("its opening stock is in a godown that is not in the books".to_owned());
    }
    if item
        .opening
        .iter()
        .any(|o| o.batch.is_some_and(|b| !m.batches.contains_key(&b)))
    {
        return Some("its opening stock is in a batch that is not in the books".to_owned());
    }
    (!m.units.contains_key(&item.unit)).then(|| "its unit is not in the books".to_owned())
}

fn costing_method(v: ValuationMethod) -> &'static str {
    match v {
        ValuationMethod::AverageCost => crate::stock::AVG_COST,
        ValuationMethod::Fifo => "FIFO",
        ValuationMethod::LastPurchaseCost => "Last Purchase Cost",
        ValuationMethod::StandardCost => "Std. Cost",
    }
}

/// What an item holds that the form has no field for.
fn item_lost(item: &StockItem) -> Vec<&'static str> {
    let mut lost = Vec::new();
    if !item.boms.is_empty() {
        lost.push("bills of materials");
    }
    if item.ineligible_itc.is_some() {
        lost.push("the ineligible-ITC setting");
    }
    lost
}

/// The manufacturing and expiry dates of `batch`, as (tag, date) pairs.
pub(crate) fn batch_dates(batch: &Batch) -> Vec<(&'static str, String)> {
    [(MFG_TAG, batch.mfg), (EXPIRY_TAG, batch.expiry)]
        .into_iter()
        .filter_map(|(tag, date)| date.map(|d| (tag, file_date(d))))
        .collect()
}

/// The symbol of an item's alternate unit and how many of the item's own make one.
fn alternate(m: &Masters, item: &StockItem) -> Option<(String, ledgerly_core::Decimal)> {
    let alt = item.alt_unit?;
    Some((symbol_of(m, alt.unit)?, alt.base_per_alt))
}

/// An opening quantity in the item's own unit, and in the alternate unit as well when that is
/// exact.
fn opening_text(
    o: &OpeningStock,
    unit: &str,
    alt: Option<&(String, ledgerly_core::Decimal)>,
) -> String {
    let own = format!("{} {unit}", o.qty.0);
    match alt.and_then(|(name, per)| Some((name, exact_div(o.qty.0, *per)?))) {
        Some((name, qty)) => format!("{own} = {qty} {name}"),
        None => own,
    }
}

fn opening_blocks(
    m: &Masters,
    item: &StockItem,
    unit: &str,
    alt: Option<&(String, ledgerly_core::Decimal)>,
) -> Vec<RawElement> {
    let mut out = Vec::new();
    for o in &item.opening {
        let Some(godown) = m.godowns.get(&o.godown) else {
            continue;
        };
        let mut fields = vec![leaf("GODOWNNAME", godown.name.as_str())];
        if let Some(batch) = o.batch.and_then(|b| m.batches.get(&b)) {
            fields.push(leaf("BATCHNAME", batch.name.as_str()));
            fields.extend(batch_dates(batch).into_iter().map(|(tag, d)| leaf(tag, d)));
        }
        fields.push(leaf("OPENINGBALANCE", opening_text(o, unit, alt)));
        fields.push(leaf("OPENINGRATE", format!("{}/{unit}", o.rate.0)));
        out.push(branch("BATCHALLOCATIONS.LIST", fields));
    }
    out
}

fn dated_rates(tag: &str, rates: &[StandardCost], unit: &str) -> Vec<RawElement> {
    rates
        .iter()
        .map(|c| {
            branch(
                tag,
                vec![
                    leaf("DATE", file_date(c.from)),
                    leaf("RATE", format!("{}/{unit}", c.rate.0)),
                ],
            )
        })
        .collect()
}

/// The price lists, standard selling prices and standard costs, as [`crate::prices`] reads them.
fn price_blocks(item: &StockItem, unit: &str) -> Vec<RawElement> {
    let [lists, prices, costs] = crate::prices::FIELDS;
    let mut out = Vec::new();
    for list in &item.prices {
        let mut fields = vec![
            leaf("DATE", file_date(list.applicable_from)),
            leaf(crate::prices::LEVEL_TAG, list.level.trim()),
        ];
        for slab in &list.slabs {
            let bound = |q: Option<ledgerly_core::Qty>| q.map(|q| format!("{} {unit}", q.0));
            let mut one = Vec::new();
            one.extend(bound(slab.from).map(|t| leaf("STARTINGFROM", t)));
            one.extend(bound(slab.less_than).map(|t| leaf("ENDINGAT", t)));
            one.push(leaf("RATE", format!("{}/{unit}", slab.rate.0)));
            one.extend(
                slab.discount_percent
                    .map(|d| leaf("DISCOUNT", d.0.to_string())),
            );
            fields.push(branch(crate::prices::REPEATED, one));
        }
        out.push(branch(lists, fields));
    }
    out.extend(dated_rates(prices, &item.standard_prices, unit));
    out.extend(dated_rates(costs, &item.standard_costs, unit));
    out
}

fn item_master(m: &Masters, item: &StockItem, left_out: &mut Vec<LeftOut>) -> Option<TallyMaster> {
    let object = format!("stock item '{}'", item.name);
    let (Some(unit), None) = (symbol_of(m, item.unit), item_blocker(m, item)) else {
        let reason =
            item_blocker(m, item).unwrap_or_else(|| "its unit is not in the books".to_owned());
        left_out.push(LeftOut {
            object,
            reason: format!("the whole item is left out: {reason}"),
        });
        return None;
    };
    let mut extra = vec![
        leaf("BASEUNITS", unit.as_str()),
        leaf("COSTINGMETHOD", costing_method(item.valuation)),
    ];
    let mut lost = Vec::new();
    // Without a quantity in both units the import cannot tell which way the conversion goes.
    let alt = alternate(m, item).filter(|(_, per)| {
        *per == ledgerly_core::Decimal::ONE
            || item
                .opening
                .iter()
                .any(|o| !o.qty.0.is_zero() && exact_div(o.qty.0, *per).is_some())
    });
    match &alt {
        Some((name, per)) => {
            extra.push(leaf("ADDITIONALUNITS", name.as_str()));
            extra.push(leaf("DENOMINATOR", "1"));
            extra.push(leaf("CONVERSION", per.to_string()));
        }
        None if item.alt_unit.is_some() => {
            lost.push("alternate unit (no opening quantity is exact in both of its units)");
        }
        None => {}
    }
    if item.batches_enabled {
        extra.push(leaf("ISBATCHWISEON", "Yes"));
        extra.push(leaf("HASMFGDATE", yes_no(item.track_mfg_date)));
        extra.push(leaf("ISPERISHABLEON", yes_no(item.use_expiry_dates)));
    }
    if !item.aliases.is_empty() {
        let names = item
            .aliases
            .iter()
            .map(|a| leaf("NAME", a.as_str()))
            .collect();
        extra.push(branch("NAME.LIST", names));
    }
    extra.extend(opening_blocks(m, item, &unit, alt.as_ref()));
    extra.extend(price_blocks(item, &unit));
    let (gst, gst_lost) = item_tags(item);
    extra.extend(gst);
    lost.extend(gst_lost);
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
