//! Price lists, standard rates and a party's price level from an export (round s111), and what an
//! import again does with the ones here.
//!
//! # Sources
//!
//! - `STANDARDPRICELIST.LIST` and `STANDARDCOSTLIST.LIST`, each with `DATE` and `RATE`, on a stock
//!   item (<https://help.tallysolutions.com/sample-xml/>, read 2026-12-25). The page writes the date
//!   day first (`14092016`); an export writes `YYYYMMDD`. A date of this century is one of the two
//!   and never both, since 20 is no month.
//! - `FULLPRICELIST.LIST` with `DATE`, `PRICELEVEL` and `PRICELEVELLIST.LIST` entries of
//!   `STARTINGFROM`, `ENDINGAT`, `RATE` (`100.00/Nos`) and `DISCOUNT` (0 for none): TallyPrime 7.2,
//!   2026-12-16, the captures `master-feature-data/stock-items-fullpricelist` and
//!   `stock-items-every-field` of github.com/ComplyEaze/bridge at `3b34a8dd`, read 2026-12-25. An
//!   empty bound is a blank From or Less Than. The two bounds are the import sheet's "From" of Item
//!   Quantities, alias "Starting From", and its "Less than", alias "Ending At"
//!   (<https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//!   2026-12-25), whose sample workbook runs slabs 0 to 100, 100 to 200 and 200 to blank: From is in
//!   the slab and Less Than is not. A bound with a number was not seen in an export.
//! - `PRICELEVEL` on a ledger is the party's price level: the name a voucher and a price list carry,
//!   pending an observed ledger that has one.
//!
//! # An import again
//!
//! "Price Lists can be imported as a part of Stock Item masters. However, updating a Price List is
//! not supported currently" (<https://help.tallysolutions.com/import-data-faq/>, read 2026-12-25). So
//! a list the item has here for the same level and date stays as it is, and one that differs from
//! the export's is named; a level or date the item has no list for is added; a list entered here is
//! never taken away. Standard rates and a party's price level follow the same rule.

use std::str::FromStr;

use ledgerly_core::{Date, Decimal, Qty, Rate};
use ledgerly_model::{
    AltUnit, Masters, PartyDetails, PriceList, PriceSlab, StandardCost, StockItem,
};
use ledgerly_tally_xml::masters::RawElement;
use ledgerly_tally_xml::vouchers::{parse_quantity, parse_rate_text, parse_tally_date};

use crate::alt_unit::says_nothing;
use crate::mapping::extra_text;
use crate::quantity::{read_qty, read_rate};
use crate::stock::{children, clean};

/// The fields of a stock item this module reads.
pub(crate) const FIELDS: [&str; 3] = [
    "FULLPRICELIST.LIST",
    "STANDARDPRICELIST.LIST",
    "STANDARDCOSTLIST.LIST",
];
/// The price lists again, directly under the item, in an answer that asks for every field.
pub(crate) const REPEATED: &str = "PRICELEVELLIST.LIST";
/// The price level of a ledger.
pub(crate) const LEVEL_TAG: &str = "PRICELEVEL";

/// What an item's export gives of prices, and what of it was not taken.
#[derive(Debug, Default)]
pub(crate) struct ItemPrices {
    pub(crate) lists: Vec<PriceList>,
    pub(crate) standard_prices: Vec<StandardCost>,
    pub(crate) standard_costs: Vec<StandardCost>,
    pub(crate) notes: Vec<String>,
}

/// `YYYYMMDD`, or the day first as the help's sample has it.
fn date_of(text: &str) -> Option<Date> {
    let text = text.trim();
    if let Ok(date) = parse_tally_date(text) {
        return Some(date);
    }
    let (day, rest) = text.split_at_checked(2)?;
    let (month, year) = rest.split_at_checked(2)?;
    parse_tally_date(&format!("{year}{month}{day}")).ok()
}

fn rate_of(text: &str, item: &StockItem, m: &Masters) -> Result<Rate, String> {
    let written = parse_rate_text("RATE", text).map_err(|e| e.to_string())?;
    let rate = read_rate(&written, item.unit, item, m)?;
    if rate.0 < Decimal::ZERO {
        return Err(format!("its rate {text} is below zero"));
    }
    Ok(rate)
}

/// The dated rates of the lists called `tag`.
fn dated(
    what: &str,
    tag: &'static str,
    extra: &[RawElement],
    item: &StockItem,
    m: &Masters,
    notes: &mut Vec<String>,
) -> Vec<StandardCost> {
    let mut out: Vec<StandardCost> = Vec::new();
    for entry in children(extra, tag) {
        let date = extra_text(&entry.children, "DATE").unwrap_or_default();
        let read = match (date_of(date), extra_text(&entry.children, "RATE")) {
            (None, _) => Err(format!("'{date}' is not a date")),
            (Some(_), None) => Err("it has no rate".to_owned()),
            (Some(from), Some(text)) => {
                rate_of(text, item, m).map(|rate| StandardCost { from, rate })
            }
        };
        match read {
            Ok(one) if out.iter().any(|o| o.from == one.from) => {
                notes.push(format!("a second {what} from {} is not imported", one.from));
            }
            Ok(one) => out.push(one),
            Err(why) => notes.push(format!("a {what} is not imported: {why}")),
        }
    }
    out.sort_by_key(|c| c.from);
    out
}

/// One bound of a slab; `None` when it is blank.
fn bound(
    fields: &[RawElement],
    tag: &str,
    item: &StockItem,
    m: &Masters,
) -> Result<Option<Qty>, String> {
    let Some(text) = extra_text(fields, tag) else {
        return Ok(None);
    };
    let written = parse_quantity(tag, text).map_err(|e| e.to_string())?;
    let read = read_qty(&written, item, m)?;
    Ok(Some(Qty(read.base)))
}

fn slab(entry: &RawElement, item: &StockItem, m: &Masters) -> Result<PriceSlab, String> {
    let fields = &entry.children;
    let rate = extra_text(fields, "RATE").ok_or("a quantity range has no rate")?;
    let discount = match extra_text(fields, "DISCOUNT") {
        None => None,
        Some(text) => Some(
            Decimal::from_str(text.trim_end_matches('%').trim())
                .map_err(|_| format!("its discount '{text}' is not a number"))?,
        ),
    };
    Ok(PriceSlab {
        from: bound(fields, "STARTINGFROM", item, m)?,
        less_than: bound(fields, "ENDINGAT", item, m)?,
        rate: rate_of(rate, item, m)?,
        discount_percent: discount.filter(|d| !d.is_zero()).map(Rate),
    })
}

fn list(entry: &RawElement, item: &StockItem, m: &Masters) -> Result<PriceList, String> {
    let fields = &entry.children;
    let level = extra_text(fields, LEVEL_TAG)
        .filter(|t| !says_nothing(t))
        .map(clean)
        .ok_or("it names no price level")?;
    let date = extra_text(fields, "DATE").unwrap_or_default();
    let applicable_from = date_of(date).ok_or_else(|| format!("'{date}' is not a date"))?;
    let slabs = children(fields, REPEATED)
        .map(|s| slab(s, item, m))
        .collect::<Result<Vec<_>, _>>()?;
    let read = PriceList {
        level,
        applicable_from,
        slabs,
    };
    // The rules a list typed here meets: a rate in every list, no two ranges for one quantity.
    let alone = StockItem {
        prices: vec![read.clone()],
        standard_prices: Vec::new(),
        ..item.clone()
    };
    ledgerly_stock::prices::check_item(&alone).map_err(|e| e.to_string())?;
    Ok(read)
}

/// The prices the export gives `item`, whose units are set.
pub(crate) fn read(extra: &[RawElement], item: &StockItem, m: &Masters) -> ItemPrices {
    let mut out = ItemPrices::default();
    for entry in children(extra, FIELDS[0]) {
        match list(entry, item, m) {
            Ok(one) if has(&out.lists, &one).is_some() => out.notes.push(format!(
                "a second price list {} is not imported",
                name(&one)
            )),
            Ok(one) => out.lists.push(one),
            Err(why) => out
                .notes
                .push(format!("a price list is not imported: {why}")),
        }
    }
    if out.lists.is_empty() && children(extra, REPEATED).next().is_some() {
        out.notes.push(
            "its prices are given with no level or date they apply from, so they are not imported"
                .to_owned(),
        );
    }
    let notes = &mut out.notes;
    out.standard_prices = dated("standard selling price", FIELDS[1], extra, item, m, notes);
    out.standard_costs = dated("standard cost", FIELDS[2], extra, item, m, notes);
    out
}

fn name(list: &PriceList) -> String {
    format!("{} from {}", list.level.trim(), list.applicable_from)
}

fn has<'a>(lists: &'a [PriceList], one: &PriceList) -> Option<&'a PriceList> {
    lists
        .iter()
        .find(|l| l.level.trim() == one.level.trim() && l.applicable_from == one.applicable_from)
}

/// The lists `held` here with those of `given` for a level and date that has none.
fn merged_lists(
    held: &[PriceList],
    given: &[PriceList],
    notes: &mut Vec<String>,
) -> Vec<PriceList> {
    let mut out = held.to_vec();
    for one in given {
        match has(held, one) {
            None => out.push(one.clone()),
            Some(kept) if kept.slabs == one.slabs => {}
            Some(_) => notes.push(format!(
                "its price list {} differs in the export; the one here is kept",
                name(one)
            )),
        }
    }
    out
}

fn merged_rates(
    what: &str,
    held: &[StandardCost],
    given: &[StandardCost],
    notes: &mut Vec<String>,
) -> Vec<StandardCost> {
    let mut out = held.to_vec();
    for one in given {
        match held.iter().find(|h| h.from == one.from) {
            None => out.push(*one),
            Some(kept) if kept.rate.0 == one.rate.0 => {}
            Some(kept) => notes.push(format!(
                "its {what} from {} is {} in the export; {} is kept",
                one.from, one.rate.0, kept.rate.0
            )),
        }
    }
    out
}

/// Gives `after`, an item as an export has it, the prices `held` has here with those of the export
/// it has none for (see the module docs). Returns what was kept against the export.
pub(crate) fn keep(held: &StockItem, after: &mut StockItem) -> Vec<String> {
    let mut notes = Vec::new();
    after.prices = merged_lists(&held.prices, &after.prices, &mut notes);
    after.standard_prices = merged_rates(
        "standard selling price",
        &held.standard_prices,
        &after.standard_prices,
        &mut notes,
    );
    after.standard_costs = merged_rates(
        "standard cost",
        &held.standard_costs,
        &after.standard_costs,
        &mut notes,
    );
    notes
}

/// The alternate unit of an item after an import again: the one here, which cannot be changed
/// once a voucher uses the item ("Once you have set the alternate unit, you cannot alter it",
/// <https://help.tallysolutions.com/units-of-measurement/>, read 2026-12-25), or the export's when
/// there is none.
pub(crate) fn keep_alternate(
    held: Option<AltUnit>,
    given: Option<AltUnit>,
) -> (Option<AltUnit>, Option<String>) {
    match (held, given) {
        (Some(h), Some(g)) if h != g => (
            Some(h),
            Some("its alternate unit differs in the export; the one here is kept".to_owned()),
        ),
        (Some(h), _) => (Some(h), None),
        (None, g) => (g, None),
    }
}

/// The price level the export gives a party.
pub(crate) fn party_level(extra: &[RawElement]) -> Option<String> {
    extra_text(extra, LEVEL_TAG)
        .filter(|t| !says_nothing(t))
        .map(clean)
}

/// Sets `level` on a party read from an export, or says that there is no party to hold it.
pub(crate) fn set_level(level: Option<String>, party: &mut Option<PartyDetails>) -> Option<String> {
    let level = level?;
    match party {
        Some(p) => {
            p.price_level = Some(level);
            None
        }
        None => Some(format!(
            "its price level '{level}' is not imported: the ledger has no party details to hold it"
        )),
    }
}

/// The price level of a party after an import again: the one here, or the export's when it has
/// none.
pub(crate) fn keep_level(
    held: Option<String>,
    given: Option<String>,
) -> (Option<String>, Option<String>) {
    match (held, given) {
        (Some(h), Some(g)) if h.trim() != g.trim() => {
            let note = format!("its price level is '{g}' in the export; '{h}' is kept");
            (Some(h), Some(note))
        }
        (Some(h), _) => (Some(h), None),
        (None, g) => (g, None),
    }
}

/// The price level a ledger's party has.
pub(crate) fn level_of(party: Option<&PartyDetails>) -> Option<String> {
    party.and_then(|p| p.price_level.clone())
}

/// What a pull again keeps of prices, alternate units and price levels against the export
/// `fresh`, each with its object.
pub(crate) fn kept_against(fresh: &Masters, base: &Masters) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (id, held) in &base.stock_items {
        let Some(given) = fresh.stock_items.get(id) else {
            continue;
        };
        let mut notes = keep(held, &mut given.clone());
        notes.extend(keep_alternate(held.alt_unit, given.alt_unit).1);
        out.extend(
            notes
                .into_iter()
                .map(|n| (format!("stock item '{}'", held.name), n)),
        );
    }
    for (id, held) in &base.ledgers {
        let given = fresh.ledgers.get(id).and_then(|l| l.party.as_ref());
        let note = keep_level(level_of(held.party.as_ref()), level_of(given)).1;
        out.extend(note.map(|n| (format!("ledger '{}'", held.name), n)));
    }
    out
}
