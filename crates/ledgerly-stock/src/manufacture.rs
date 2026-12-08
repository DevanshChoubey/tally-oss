//! Bills of materials and the manufacturing journal (round s25).
//!
//! Sources, read 2026-11-29:
//! - The manage inventory in manufacturing page
//!   (<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>): a stock item has
//!   bills of materials, each with a Name of BOM and a Unit of manufacture; each line an item, a
//!   godown and the quantity "required to create the unit of manufacture", with an optional type
//!   (Co-Product, By-Product, Scrap) whose Rate (%) is "the percentage of the cost of production".
//! - The manufacturing journal page (<https://help.tallysolutions.com/manufacturing-journal/>):
//!   the components of the BOM fill the Components (Consumption) side; the Rate of each component
//!   is entered; co-products, by-products and scrap take a "% of Cost Allocation"; the Effective
//!   Cost is the total Cost of Components plus the additional cost. The page's additional cost
//!   Percentage is not built: it does not say what the percentage is of; the value form of the
//!   release 4.9 and 6.5 pages is.
//! - The release 6.3 manufacturing journal voucher page
//!   (<https://help.tallysolutions.com/article/te9rel63/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
//!   "Amount = Effective Cost x % of Cost Allocation", "Rate = Amount/Quantity", "Allocation to
//!   Primary Item = Effective Cost - Total cost of co-products/by-products/scrap" and "Effective
//!   Rate of Primary Item = Allocation to Primary Item/quantity of the primary item".
//! - The release 4.9 manufacturing journal voucher page
//!   (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/02_Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
//!   the additional cost incurred is entered, and its example takes 20,00,000 of components and
//!   20,000 of additional cost to an Effective Cost of 20,20,000; the release 6.5 page
//!   (<https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>):
//!   its value is added to the stock item cost and not posted to the ledger
//!   ([`ledgerly_model::AdditionalCost`]).
//!
//! Worked out here, not stated: the BOM quantities scale with the quantity made (each line is for
//! the unit of manufacture). No page says how a scaled quantity or an allocation rounds, so a
//! scaled quantity finer than its unit allows gives no fill, and an amount or rate that is not
//! exact (whole paise for an amount, a rate that gives the amount back exactly) is not worked
//! out. A manufacturing journal is a stock journal whose Destination lines carry a "% of Cost
//! Allocation" ([`ledgerly_model::LineRefs::cost_allocation`]) or that carries an additional cost;
//! the one Destination line without an allocation is the primary item, and an item on both sides
//! (a transfer) is refused there.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, Decimal, GodownId, Outcome, Paise, Qty, Rate, StockItemId, Unsupported, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    AdditionalCost, BomLineKind, GodownAllocation, InventoryLine, JournalSide, LineRefs, Masters,
    StockItem, Voucher, VoucherMode, VoucherStatus,
};

use crate::StockError;

/// One line of a bill of materials scaled to the quantity made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BomFill {
    /// The item consumed or made.
    pub item: StockItemId,
    /// The godown of the BOM line.
    pub godown: GodownId,
    /// The quantity, in the item's base unit.
    pub qty: Qty,
    /// What the line is, with its Rate (%) of the cost.
    pub kind: BomLineKind,
}

/// A manufacturing journal with the amounts the engine worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manufactured {
    /// The voucher with every line's amount (and the rate of each line made) filled in.
    pub voucher: Voucher,
    /// The total Cost of Components: each component's quantity times its typed rate.
    pub cost_of_components: Paise,
    /// The total additional cost.
    pub additional_cost: Paise,
    /// The Effective Cost: the Cost of Components plus the additional cost.
    pub effective_cost: Paise,
    /// The Allocation to Primary Item: the Effective Cost less the allocated lines.
    pub primary_allocation: Paise,
    /// The Effective Rate of the primary item: its allocation over its quantity.
    pub primary_rate: Rate,
}

fn invalid(field: &str, reason: String) -> StockError {
    StockError::Invalid {
        field: field.to_owned(),
        reason,
    }
}

fn unsupported<T>(what: &str, reason: String) -> Outcome<T> {
    Outcome::Unsupported(Unsupported {
        what: what.to_owned(),
        reason,
    })
}

/// The Rate (%) of a line made with part of the cost; `None` for a component.
fn cost_percent(kind: BomLineKind) -> Option<Rate> {
    match kind {
        BomLineKind::Component => None,
        BomLineKind::CoProduct { cost_percent }
        | BomLineKind::ByProduct { cost_percent }
        | BomLineKind::Scrap { cost_percent } => Some(cost_percent),
    }
}

/// Checks an item's bills of materials before it is saved.
///
/// # Errors
/// [`StockError::Invalid`] for a blank Name of BOM or one given twice (names compare trimmed and
/// ignoring case), a Unit of manufacture that is not above zero, a BOM with no component, a line
/// of the item itself, of an item or godown that does not exist or with a quantity not above
/// zero, a Rate (%) not above zero, percentages that reach 100 (the item would take no cost), or
/// one item both consumed and made.
pub fn check_boms(item: &StockItem, masters: &Masters) -> Result<(), StockError> {
    const FIELD: &str = "bill of materials";
    let mut names = BTreeSet::new();
    for bom in &item.boms {
        let name = bom.name.trim();
        if name.is_empty() {
            return Err(invalid(FIELD, "the Name of BOM is blank".to_owned()));
        }
        if !names.insert(name.to_lowercase()) {
            return Err(invalid(
                FIELD,
                format!("the BOM {name} is given twice; one name per BOM"),
            ));
        }
        if bom.unit_of_manufacture.0 <= Decimal::ZERO {
            return Err(invalid(
                FIELD,
                format!("{name}: the Unit of manufacture must be above zero"),
            ));
        }
        if !bom
            .lines
            .iter()
            .any(|l| matches!(l.kind, BomLineKind::Component))
        {
            return Err(invalid(FIELD, format!("{name}: the BOM has no component")));
        }
        let mut percent = Decimal::ZERO;
        let mut consumed = BTreeSet::new();
        let mut made = BTreeSet::new();
        for line in &bom.lines {
            let it = check_bom_line(item, name, line, masters)?;
            match cost_percent(line.kind) {
                None => {
                    consumed.insert(line.item);
                }
                Some(p) => {
                    if p.0 <= Decimal::ZERO {
                        return Err(invalid(
                            FIELD,
                            format!("{name}: the Rate (%) of {} must be above zero", it.name),
                        ));
                    }
                    made.insert(line.item);
                    percent = percent
                        .checked_add(p.0)
                        .ok_or_else(|| invalid(FIELD, format!("{name}: the Rate (%) overflows")))?;
                }
            }
            if consumed.contains(&line.item) && made.contains(&line.item) {
                return Err(invalid(
                    FIELD,
                    format!("{name}: {} is both consumed and made", it.name),
                ));
            }
        }
        if percent >= Decimal::ONE_HUNDRED {
            return Err(invalid(
                FIELD,
                format!(
                    "{name}: the Rate (%) of the lines made total {percent}, so 100 per cent or more \
                     of the cost leaves nothing for {}",
                    item.name
                ),
            ));
        }
    }
    Ok(())
}

/// One BOM line's item, godown and quantity checked; the line's item.
fn check_bom_line<'m>(
    item: &StockItem,
    name: &str,
    line: &ledgerly_model::BomLine,
    masters: &'m Masters,
) -> Result<&'m StockItem, StockError> {
    const FIELD: &str = "bill of materials";
    if line.item == item.id {
        return Err(invalid(
            FIELD,
            format!("{name}: a line names the item itself"),
        ));
    }
    let Some(it) = masters.stock_items.get(&line.item) else {
        return Err(invalid(
            FIELD,
            format!("{name}: stock item {} does not exist", line.item.0),
        ));
    };
    if !masters.godowns.contains_key(&line.godown) {
        return Err(invalid(
            FIELD,
            format!(
                "{name}: the godown {} of {} does not exist",
                line.godown.0, it.name
            ),
        ));
    }
    if line.qty.0 <= Decimal::ZERO {
        return Err(invalid(
            FIELD,
            format!("{name}: the quantity of {} must be above zero", it.name),
        ));
    }
    Ok(it)
}

/// The lines of `item`'s BOM `bom` for making `qty` (in the item's base unit): each line's
/// quantity is `qty / unit of manufacture` times the line's. `Unsupported` for an unknown BOM name
/// or a scaled quantity finer than the line item's unit allows.
///
/// # Errors
/// [`StockError::Invalid`] for a quantity not above zero, an overflow, or a line whose item or
/// unit does not exist.
pub fn fill(
    item: &StockItem,
    bom: &str,
    qty: Qty,
    masters: &Masters,
) -> Result<Outcome<Vec<BomFill>>, StockError> {
    const WHAT: &str = "the bill of materials fill";
    if qty.0 <= Decimal::ZERO {
        return Err(invalid(
            "quantity",
            "the quantity made must be above zero".to_owned(),
        ));
    }
    let wanted = bom.trim().to_lowercase();
    let Some(b) = item
        .boms
        .iter()
        .find(|b| b.name.trim().to_lowercase() == wanted)
    else {
        return Ok(unsupported(
            WHAT,
            format!("{} has no BOM named {}", item.name, bom.trim()),
        ));
    };
    let overflow = || invalid("quantity", "the scaled quantity overflows".to_owned());
    let mut out = Vec::new();
    for line in &b.lines {
        let it = masters.stock_items.get(&line.item).ok_or_else(|| {
            invalid(
                "bill of materials",
                format!("stock item {} does not exist", line.item.0),
            )
        })?;
        let unit = masters.units.get(&it.unit).ok_or_else(|| {
            invalid(
                "bill of materials",
                format!("the unit of {} does not exist", it.name),
            )
        })?;
        let scaled = line
            .qty
            .0
            .checked_mul(qty.0)
            .and_then(|v| v.checked_div(b.unit_of_manufacture.0))
            .ok_or_else(overflow)?
            .normalize();
        if scaled.scale() > u32::from(unit.decimals) {
            return Ok(unsupported(
                WHAT,
                format!(
                    "{} of {} would be {scaled} {}, finer than the unit allows ({} decimal \
                     places); no page says how it rounds",
                    b.name.trim(),
                    it.name,
                    unit.symbol,
                    unit.decimals
                ),
            ));
        }
        out.push(BomFill {
            item: line.item,
            godown: line.godown,
            qty: Qty(scaled),
            kind: line.kind,
        });
    }
    Ok(Outcome::Value(out))
}

/// Whether a voucher is a manufacturing journal: some line carries a "% of Cost Allocation", or
/// it carries an additional cost.
#[must_use]
pub fn is_manufacturing(v: &Voucher) -> bool {
    !v.additional_costs.is_empty()
        || v.inventory_lines
            .iter()
            .any(|l| l.refs.cost_allocation.is_some())
}

/// The total additional cost of `v`.
///
/// # Errors
/// [`StockError::Invalid`] for an amount not above zero, a ledger that does not exist, or an
/// overflow.
fn additional_cost(v: &Voucher, masters: &Masters) -> Result<Paise, StockError> {
    const FIELD: &str = "additional cost";
    let mut total = Paise::ZERO;
    for a in &v.additional_costs {
        if !masters.ledgers.contains_key(&a.ledger) {
            return Err(invalid(
                FIELD,
                format!("the additional cost ledger {} does not exist", a.ledger.0),
            ));
        }
        if a.amount <= Paise::ZERO {
            return Err(invalid(
                FIELD,
                "an additional cost must be above zero".to_owned(),
            ));
        }
        total = total
            .checked_add(a.amount)
            .map_err(|_| invalid(FIELD, "the additional costs overflow".to_owned()))?;
    }
    Ok(total)
}

/// `rupees` as paise when it is a whole number of paise.
fn exact_paise(rupees: Decimal) -> Option<Paise> {
    let paise = rupees.checked_mul(Decimal::ONE_HUNDRED)?;
    if !paise.fract().is_zero() {
        return None;
    }
    i64::try_from(paise.trunc()).ok().map(Paise::new)
}

/// `amount / qty` when multiplying it back gives `amount` exactly.
///
/// The check is on whole numbers, since a decimal division rounds at 28 digits and the rounded
/// quotient can multiply back to the amount (1,800.00 / 7): with the quantity as `m / 10^s`, the
/// rate is `paise x 10^s / (100 x m)`, which ends only when that fraction, reduced, has no prime
/// factor but 2 and 5 below the line.
fn exact_rate(amount: Paise, qty: Qty) -> Option<Rate> {
    let q = qty.0.normalize();
    let m = q.mantissa();
    if m <= 0 {
        return None;
    }
    let num = i128::from(amount.get()).checked_mul(10_i128.checked_pow(q.scale())?)?;
    let den = m.checked_mul(100)?;
    let mut rest = den.checked_div(
        gcd(num.unsigned_abs(), den.unsigned_abs())
            .try_into()
            .ok()?,
    )?;
    for p in [2, 5] {
        while rest % p == 0 {
            rest /= p;
        }
    }
    if rest != 1 {
        return None;
    }
    let rupees = amount.to_rupees();
    let rate = rupees.checked_div(q)?.normalize();
    (rate.checked_mul(q)? == rupees).then_some(Rate(rate))
}

/// The greatest common divisor of `a` and `b`.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// The line's single godown allocation with `amount`, or `None` when it has several (no page says
/// how an amount made splits across godowns).
fn one_godown(line: &InventoryLine, amount: Paise) -> Option<Vec<GodownAllocation>> {
    match line.godowns.as_slice() {
        [] => Some(Vec::new()),
        [g] => Some(vec![GodownAllocation { amount, ..*g }]),
        [_, _, ..] => None,
    }
}

/// The rate and godown allocation of a line made at `amount`, or why they are not worked out.
fn made_at(
    line: &InventoryLine,
    amount: Paise,
    masters: &Masters,
) -> Result<(Rate, Vec<GodownAllocation>), String> {
    let name = item_name(masters, line.item);
    let rate = exact_rate(amount, line.qty).ok_or_else(|| {
        format!(
            "{name}: {} over {} is not an exact rate; no page says how the rate rounds",
            amount.to_rupees(),
            line.qty.0.normalize()
        )
    })?;
    let godowns = one_godown(line, amount).ok_or_else(|| {
        format!("{name} is made into several godowns; no page says how its amount splits")
    })?;
    Ok((rate, godowns))
}

/// What the lines of a manufacturing journal are, checked for shape.
struct Lines {
    /// Index of the primary item's line.
    primary: usize,
    /// Indexes of the components (Source lines).
    components: Vec<usize>,
    /// Indexes and percentages of the lines made with part of the cost.
    allocated: Vec<(usize, Decimal)>,
}

/// Refuses an item both consumed and made: that is a transfer, not a manufacture.
fn refuse_both_sides(
    v: &Voucher,
    masters: &Masters,
    primary: &[usize],
    components: &[usize],
    allocated: &[(usize, Decimal)],
) -> Result<(), StockError> {
    let side_of = |i: &usize| v.inventory_lines.get(*i).map(|l| l.item);
    let consumed: BTreeSet<StockItemId> = components.iter().filter_map(side_of).collect();
    let both = primary
        .iter()
        .chain(allocated.iter().map(|(i, _)| i))
        .filter_map(side_of)
        .find(|id| consumed.contains(id));
    if let Some(id) = both {
        let name = masters
            .stock_items
            .get(&id)
            .map_or_else(String::new, |i| i.name.clone());
        return Err(invalid(
            "inventory_lines",
            format!(
                "{name} is both consumed and made; an additional cost or a % of Cost Allocation \
                 goes on a journal that makes an item from others"
            ),
        ));
    }
    Ok(())
}

fn lines_of(v: &Voucher, masters: &Masters) -> Result<Result<Lines, String>, StockError> {
    let mut primary = Vec::new();
    let mut components = Vec::new();
    let mut allocated = Vec::new();
    let mut total = Decimal::ZERO;
    for (i, line) in v.inventory_lines.iter().enumerate() {
        let item = masters.stock_items.get(&line.item).ok_or_else(|| {
            invalid(
                "inventory_lines",
                format!("stock item {} does not exist", line.item.0),
            )
        })?;
        match (line.refs.side, line.refs.cost_allocation) {
            (Some(JournalSide::Source) | None, Some(_)) => {
                return Err(invalid(
                    "% of Cost Allocation",
                    format!(
                        "{} is consumed; only an item made takes a % of Cost Allocation",
                        item.name
                    ),
                ));
            }
            (Some(JournalSide::Source) | None, None) => components.push(i),
            (Some(JournalSide::Destination), None) => primary.push(i),
            (Some(JournalSide::Destination), Some(p)) => {
                if p.0 <= Decimal::ZERO || p.0 > Decimal::ONE_HUNDRED {
                    return Err(invalid(
                        "% of Cost Allocation",
                        format!(
                            "the % of Cost Allocation of {} must be above 0 and at most 100, not {}",
                            item.name, p.0
                        ),
                    ));
                }
                total = total.checked_add(p.0).ok_or_else(|| {
                    invalid(
                        "% of Cost Allocation",
                        "the percentages overflow".to_owned(),
                    )
                })?;
                allocated.push((i, p.0));
            }
        }
        if line.unit != item.unit {
            return Ok(Err(format!(
                "{} is in another unit than its own; enter it in its base unit",
                item.name
            )));
        }
    }
    refuse_both_sides(v, masters, &primary, &components, &allocated)?;
    let primary = match primary.as_slice() {
        [p] => *p,
        [] => {
            return Ok(Err(
                "no item made is left without a % of Cost Allocation, so there is no primary item"
                    .to_owned(),
            ));
        }
        [_, _, ..] => {
            return Ok(Err(
                "more than one item made has no % of Cost Allocation; the journal has one primary item"
                    .to_owned(),
            ));
        }
    };
    if components.is_empty() {
        return Ok(Err("the journal consumes nothing".to_owned()));
    }
    if total >= Decimal::ONE_HUNDRED {
        return Ok(Err(format!(
            "the % of Cost Allocation total {total}, leaving nothing for the primary item"
        )));
    }
    Ok(Ok(Lines {
        primary,
        components,
        allocated,
    }))
}

/// Works out a manufacturing journal from its typed quantities and component rates: each
/// component's amount is its quantity times its rate; the Effective Cost is their total; each
/// co-product, by-product or scrap line takes its % of the Effective Cost, and its rate is that
/// amount over its quantity; the primary item takes the rest. `Unsupported` when the journal has
/// not one primary item, consumes nothing, leaves nothing for the primary item, has a line in a
/// unit other than its item's, a line made in several godowns, or an amount or rate that is not
/// exact (module docs).
///
/// # Errors
/// [`StockError::Invalid`] for a % of Cost Allocation on a component or outside 0 to 100, or a
/// line of an item that does not exist.
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the formulas of the release 6.3 page, kept together to be read against it"
)]
pub fn manufacture(v: &Voucher, masters: &Masters) -> Result<Outcome<Manufactured>, StockError> {
    const WHAT: &str = "the manufacturing journal";
    let lines = match lines_of(v, masters)? {
        Ok(lines) => lines,
        Err(reason) => return Ok(unsupported(WHAT, reason)),
    };
    let mut out = v.clone();
    let overflow = || invalid("amount", "the amounts overflow".to_owned());
    let mut cost = Paise::ZERO;
    for &i in &lines.components {
        let Some(line) = out.inventory_lines.get_mut(i) else {
            continue;
        };
        let Some(amount) = line.qty.0.checked_mul(line.rate.0).and_then(exact_paise) else {
            return Ok(unsupported(
                WHAT,
                format!(
                    "{} x {} is not a whole number of paise; no page says how it rounds",
                    line.qty.0, line.rate.0
                ),
            ));
        };
        let mut godowns = Vec::new();
        let mut sum = Paise::ZERO;
        for g in &line.godowns {
            let Some(part) = g.qty.0.checked_mul(line.rate.0).and_then(exact_paise) else {
                return Ok(unsupported(
                    WHAT,
                    format!(
                        "{} x {} in one godown is not a whole number of paise",
                        g.qty.0, line.rate.0
                    ),
                ));
            };
            sum = sum.checked_add(part).map_err(|_| overflow())?;
            godowns.push(GodownAllocation { amount: part, ..*g });
        }
        if !line.godowns.is_empty() && sum != amount {
            return Ok(unsupported(
                WHAT,
                "the godown quantities of a component do not add up to its quantity".to_owned(),
            ));
        }
        line.amount = amount;
        line.godowns = godowns;
        cost = cost.checked_add(amount).map_err(|_| overflow())?;
    }
    let extra = additional_cost(v, masters)?;
    let effective = cost.checked_add(extra).map_err(|_| overflow())?;
    let mut rest = effective;
    for &(i, percent) in &lines.allocated {
        let Some(line) = out.inventory_lines.get_mut(i) else {
            continue;
        };
        let share = effective
            .to_rupees()
            .checked_mul(percent)
            .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED));
        let Some(amount) = share.and_then(exact_paise) else {
            return Ok(unsupported(
                WHAT,
                format!(
                    "{percent}% of {} is not a whole number of paise; no page says how it rounds",
                    effective.to_rupees()
                ),
            ));
        };
        let (rate, godowns) = match made_at(line, amount, masters) {
            Ok(made) => made,
            Err(reason) => return Ok(unsupported(WHAT, reason)),
        };
        line.amount = amount;
        line.rate = rate;
        line.godowns = godowns;
        rest = rest.checked_sub(amount).map_err(|_| overflow())?;
    }
    let Some(line) = out.inventory_lines.get_mut(lines.primary) else {
        return Ok(unsupported(WHAT, "the primary line is missing".to_owned()));
    };
    if rest <= Paise::ZERO {
        return Ok(unsupported(
            WHAT,
            "nothing of the cost is left for the primary item".to_owned(),
        ));
    }
    let (rate, godowns) = match made_at(line, rest, masters) {
        Ok(made) => made,
        Err(reason) => return Ok(unsupported(WHAT, reason)),
    };
    line.amount = rest;
    line.rate = rate;
    line.godowns = godowns;
    Ok(Outcome::Value(Manufactured {
        voucher: out,
        cost_of_components: cost,
        additional_cost: extra,
        effective_cost: effective,
        primary_allocation: rest,
        primary_rate: rate,
    }))
}

/// Refuses a manufacturing journal about to be posted whose amounts do not follow its % of Cost
/// Allocation: each allocated line must hold its % of the components' total and the primary item
/// the rest. Any other voucher passes.
///
/// # Errors
/// [`StockError::Invalid`] naming the line and why.
pub fn check_voucher(v: &Voucher, masters: &Masters) -> Result<(), StockError> {
    const FIELD: &str = "% of Cost Allocation";
    if !is_manufacturing(v) {
        return Ok(());
    }
    let lines = match lines_of(v, masters)? {
        Ok(lines) => lines,
        Err(reason) => return Err(invalid(FIELD, reason)),
    };
    let overflow = || invalid(FIELD, "the amounts overflow".to_owned());
    let mut cost = Paise::ZERO;
    for &i in &lines.components {
        if let Some(line) = v.inventory_lines.get(i) {
            cost = cost.checked_add(line.amount).map_err(|_| overflow())?;
        }
    }
    let cost = cost
        .checked_add(additional_cost(v, masters)?)
        .map_err(|_| overflow())?;
    let mut rest = cost;
    for &(i, percent) in &lines.allocated {
        let Some(line) = v.inventory_lines.get(i) else {
            continue;
        };
        let want = cost
            .to_rupees()
            .checked_mul(percent)
            .and_then(|x| x.checked_div(Decimal::ONE_HUNDRED));
        if want.and_then(exact_paise) != Some(line.amount) {
            let name = masters
                .stock_items
                .get(&line.item)
                .map_or_else(String::new, |i| i.name.clone());
            return Err(invalid(
                FIELD,
                format!(
                    "{name} holds {} but its % of Cost Allocation ({percent}%) of the Effective \
                     Cost {} is {}",
                    line.amount.to_rupees(),
                    cost.to_rupees(),
                    want.map_or_else(
                        || "not a whole number of paise".to_owned(),
                        |w| w.to_string()
                    )
                ),
            ));
        }
        rest = rest.checked_sub(line.amount).map_err(|_| overflow())?;
    }
    if let Some(line) = v.inventory_lines.get(lines.primary)
        && line.amount != rest
    {
        return Err(invalid(
            FIELD,
            format!(
                "the primary item holds {} but the cost left after the % of Cost Allocation is {}",
                line.amount.to_rupees(),
                rest.to_rupees()
            ),
        ));
    }
    Ok(())
}

/// The items whose bills of materials name `item`, by name.
#[must_use]
pub fn boms_naming_item(masters: &Masters, item: StockItemId) -> Vec<String> {
    masters
        .stock_items
        .values()
        .filter(|i| {
            i.boms
                .iter()
                .any(|b| b.lines.iter().any(|l| l.item == item))
        })
        .map(|i| i.name.clone())
        .collect()
}

/// The items whose bills of materials name `godown`, by name.
#[must_use]
pub fn boms_naming_godown(masters: &Masters, godown: GodownId) -> Vec<String> {
    masters
        .stock_items
        .values()
        .filter(|i| {
            i.boms
                .iter()
                .any(|b| b.lines.iter().any(|l| l.godown == godown))
        })
        .map(|i| i.name.clone())
        .collect()
}

/// What a manufacturing journal is made from: the product, its godown and quantity, the BOM
/// fill, the typed rate of each component and any additional costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalInput {
    /// The stock journal voucher type.
    pub type_id: VoucherTypeId,
    /// The voucher date.
    pub date: Date,
    /// The Name of Product (the primary item).
    pub item: StockItemId,
    /// Its godown.
    pub godown: GodownId,
    /// The quantity made, in its base unit.
    pub qty: Qty,
    /// The BOM lines for that quantity ([`fill`]).
    pub fills: Vec<BomFill>,
    /// The rate typed for each component item.
    pub rates: BTreeMap<StockItemId, Rate>,
    /// The additional costs.
    pub additional_costs: Vec<AdditionalCost>,
}

/// The manufacturing journal of `input`, before [`manufacture`] works out its amounts: the primary
/// item on the Destination side, each component on the Source side at its typed rate, and each
/// co-product, by-product and scrap line on the Destination side with its Rate (%) as its % of
/// Cost Allocation. Id 0 and no number. `Unsupported` when a component has no rate.
///
/// # Errors
/// [`StockError::Invalid`] for an item that does not exist.
pub fn journal_from_fill(
    input: JournalInput,
    masters: &Masters,
) -> Result<Outcome<Voucher>, StockError> {
    let line = |item, godown, qty, rate, side, alloc| {
        journal_line(masters, (item, godown, qty, rate), side, alloc)
    };
    let mut lines = vec![line(
        input.item,
        input.godown,
        input.qty,
        Rate(Decimal::ZERO),
        JournalSide::Destination,
        None,
    )?];
    for f in &input.fills {
        match cost_percent(f.kind) {
            None => {
                let Some(rate) = input.rates.get(&f.item) else {
                    return Ok(unsupported(
                        "the manufacturing journal",
                        format!(
                            "no rate is entered for the component {}",
                            item_name(masters, f.item)
                        ),
                    ));
                };
                lines.push(line(
                    f.item,
                    f.godown,
                    f.qty,
                    *rate,
                    JournalSide::Source,
                    None,
                )?);
            }
            Some(p) => lines.push(line(
                f.item,
                f.godown,
                f.qty,
                Rate(Decimal::ZERO),
                JournalSide::Destination,
                Some(p),
            )?),
        }
    }
    Ok(Outcome::Value(journal(
        input.type_id,
        input.date,
        lines,
        input.additional_costs,
    )))
}

/// A manufacturing journal with `inventory_lines`, id 0 and no number.
fn journal(
    type_id: VoucherTypeId,
    date: Date,
    inventory_lines: Vec<InventoryLine>,
    additional_costs: Vec<AdditionalCost>,
) -> Voucher {
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        series: None,
        date,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new(),
        inventory_lines: inventory_lines.into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: additional_costs.into(),
    }
}

/// The name of item `id`, or empty when it does not exist.
fn item_name(masters: &Masters, id: StockItemId) -> String {
    masters
        .stock_items
        .get(&id)
        .map_or_else(String::new, |i| i.name.clone())
}

/// One line of a manufacturing journal: `(item, godown, qty, rate)` on `side`, with no amount yet.
fn journal_line(
    masters: &Masters,
    (item, godown, qty, rate): (StockItemId, GodownId, Qty, Rate),
    side: JournalSide,
    cost_allocation: Option<Rate>,
) -> Result<InventoryLine, StockError> {
    let unit = masters
        .stock_items
        .get(&item)
        .map(|i| i.unit)
        .ok_or_else(|| {
            invalid(
                "inventory_lines",
                format!("stock item {} does not exist", item.0),
            )
        })?;
    Ok(InventoryLine {
        item,
        qty,
        unit,
        rate,
        discount_percent: None,
        amount: Paise::ZERO,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown,
            batch: None,
            qty,
            amount: Paise::ZERO,
        }],
        refs: LineRefs {
            side: Some(side),
            cost_allocation,
            ..LineRefs::default()
        },
    })
}
