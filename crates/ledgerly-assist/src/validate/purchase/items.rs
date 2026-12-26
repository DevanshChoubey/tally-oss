//! The item rows of a bill as the stock lines of an item invoice (round s112).
//!
//! A row becomes the line the purchase form makes of the same item, quantity, rate and discount.
//! Every row has to become one: a row that matched no item, prints another unit than the item's, or
//! was seen but not read blocks the bill, and is never left out.

use ledgerly_core::format::format_inr;
use ledgerly_core::{Decimal, LedgerId, MoneyError, Paise, Qty, Rate, RoundingRule};
use ledgerly_core::{StockItemId, round_rupees_to_paise};
use ledgerly_model::{Books, GodownAllocation, InventoryLine, Masters, StockItem, Unit};

use super::PurchaseChoices;
use crate::proposal::{DraftDiscount, DraftItem, VoucherDraft};
use crate::validate::{Halt, Step, read};

/// The value of a line, quantity by rate less discount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineAmount {
    /// A whole number of paise.
    Exact(Paise),
    /// The exact rupees, with a fraction of a paisa: the bill, or the person, says how it was
    /// rounded.
    Fraction(Decimal),
}

/// Quantity by rate less a percentage. The purchase form and a bill's item rows both take their
/// line values from here.
///
/// # Errors
/// [`MoneyError::Overflow`] when the value does not fit.
pub fn line_amount(
    qty: Decimal,
    rate: Decimal,
    discount_percent: Decimal,
) -> Result<LineAmount, MoneyError> {
    let exact = Decimal::ONE_HUNDRED
        .checked_sub(discount_percent)
        .and_then(|factor| qty.checked_mul(rate)?.checked_mul(factor))
        .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
        .ok_or(MoneyError::Overflow)?;
    if exact.normalize().scale() > 2 {
        return Ok(LineAmount::Fraction(exact));
    }
    round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise).map(LineAmount::Exact)
}

/// The stock item of a row: the person's choice, else the one the reader matched.
fn item_of(index: usize, row: &DraftItem, choices: &PurchaseChoices) -> Option<StockItemId> {
    choices
        .items
        .iter()
        .rev()
        .find(|(n, _)| *n == index)
        .map(|(_, item)| *item)
        .or(row.stock_item)
}

pub(super) fn stock_lines(
    d: &VoucherDraft,
    books: &Books,
    threshold: u16,
    choices: &PurchaseChoices,
) -> Step<Vec<InventoryLine>> {
    let seen = d
        .item_rows_seen
        .map_or(d.items.len(), |n| usize::try_from(n).unwrap_or(usize::MAX));
    if seen > d.items.len() {
        return Err(Halt::blocked(
            "items",
            format!(
                "the bill has {seen} item rows and {} were read; open the draft in the purchase form to add the rest, or enter the bill's value on ledgers",
                d.items.len()
            ),
        ));
    }
    if let Some((index, _)) = choices.items.iter().find(|(n, _)| *n >= d.items.len()) {
        return Err(Halt::blocked(
            "items",
            format!("the draft has no item row {}", index.saturating_add(1)),
        ));
    }
    let mut lines = Vec::with_capacity(d.items.len());
    for (index, row) in d.items.iter().enumerate() {
        let item = item_of(index, row, choices)
            .and_then(|id| books.masters.stock_items.get(&id))
            .ok_or_else(|| {
                Halt::blocked(
                    format!("items[{index}].item"),
                    format!(
                        "no stock item matches '{}'; choose one or create it",
                        row.name.value
                    ),
                )
            })?;
        lines.push((index, row, item));
    }
    let Some(account) = choices
        .account
        .filter(|id| books.masters.ledgers.contains_key(id))
    else {
        return Err(Halt::blocked(
            "account",
            "choose the purchase ledger the items post to",
        ));
    };
    lines
        .into_iter()
        .map(|(index, row, item)| {
            let checked = choices.units_checked.contains(&index);
            stock_line(
                index,
                row,
                item,
                account,
                &books.masters,
                (threshold, checked),
            )
        })
        .collect()
}

fn stock_line(
    index: usize,
    row: &DraftItem,
    item: &StockItem,
    account: LedgerId,
    masters: &Masters,
    (threshold, unit_checked): (u16, bool),
) -> Step<InventoryLine> {
    let field = |name: &str| format!("items[{index}].{name}");
    let unit = masters
        .units
        .get(&item.unit)
        .ok_or_else(|| Halt::blocked(field("unit"), "the item's unit is not in the masters"))?;
    check_unit(row, item, unit, &field("unit"), (threshold, unit_checked))?;
    let missing = |name: &str, what: &str| {
        Halt::blocked(
            field(name),
            format!(
                "the {what} of '{}' was not read; open the draft in the purchase form and type it",
                row.name.value
            ),
        )
    };
    let qty = read(row.qty.as_ref(), &field("qty"), threshold)?
        .ok_or_else(|| missing("qty", "quantity"))?
        .0;
    if qty <= Decimal::ZERO {
        return Err(Halt::blocked(
            field("qty"),
            "the quantity must be more than zero",
        ));
    }
    if qty.normalize().scale() > u32::from(unit.decimals) {
        return Err(Halt::blocked(
            field("qty"),
            format!(
                "the bill's quantity is {qty}, and unit '{}' allows {} decimal places",
                unit.symbol, unit.decimals
            ),
        ));
    }
    let rate = read(row.rate.as_ref(), &field("rate"), threshold)?
        .ok_or_else(|| missing("rate", "rate"))?
        .0;
    if rate < Decimal::ZERO {
        return Err(Halt::blocked(
            field("rate"),
            "the rate cannot be less than zero",
        ));
    }
    let discount = read(row.discount.as_ref(), &field("discount"), threshold)?.copied();
    let printed = read(row.amount.as_ref(), &field("amount"), threshold)?.copied();
    let amount = row_amount((qty, rate), discount, printed, &field("amount"))?;
    if item.batches_enabled || masters.godowns.len() > 1 {
        return Err(Halt::blocked(
            field("godown"),
            format!(
                "the bill does not say which godown or batch '{}' goes to; open the draft in the purchase form and choose it",
                item.name
            ),
        ));
    }
    Ok(InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: item.id,
        qty: Qty(qty),
        unit: item.unit,
        rate: Rate(rate),
        discount_percent: match discount {
            Some(DraftDiscount::Percent(percent)) => Some(percent),
            // The form has no discount in rupees: the line's amount already has it taken off.
            Some(DraftDiscount::Amount(_)) | None => None,
        },
        amount,
        ledger: Some(account),
        godowns: masters
            .godowns
            .keys()
            .next()
            .map(|godown| GodownAllocation {
                godown: *godown,
                batch: None,
                qty: Qty(qty),
                amount,
            })
            .into_iter()
            .collect(),
    })
}

/// Whether a unit printed on a bill is `unit`: its symbol, its formal name or its GST code, in any
/// case and with or without a full stop.
#[must_use]
pub fn same_unit(printed: &str, unit: &Unit) -> bool {
    let key = |s: &str| s.trim().trim_end_matches('.').to_lowercase();
    [
        Some(&unit.symbol),
        Some(&unit.formal_name),
        unit.uqc.as_ref(),
    ]
    .into_iter()
    .flatten()
    .any(|name| key(name) == key(printed))
}

/// The unit printed has to be the item's, by its symbol, its formal name or its GST code. A
/// quantity in another unit is never converted.
fn check_unit(
    row: &DraftItem,
    item: &StockItem,
    unit: &Unit,
    field: &str,
    (threshold, checked): (u16, bool),
) -> Step<()> {
    let Some(printed) = read(row.unit.as_ref(), field, threshold)? else {
        if checked {
            return Ok(());
        }
        return Err(Halt::blocked(
            field,
            format!(
                "the bill's unit for '{}' was not read; confirm that the quantity is in {}",
                item.name, unit.symbol
            ),
        ));
    };
    if same_unit(printed, unit) {
        return Ok(());
    }
    Err(Halt::blocked(
        field,
        format!(
            "the bill counts '{}' in {printed} and the item is kept in {}; a quantity is not converted, so enter it in the purchase form in {}",
            item.name, unit.symbol, unit.symbol
        ),
    ))
}

/// The value of a row: quantity by rate less its discount, which the printed amount has to be. A
/// value with a fraction of a paisa takes the printed amount when it is one of the two paise next
/// to it.
fn row_amount(
    (qty, rate): (Decimal, Decimal),
    discount: Option<DraftDiscount>,
    printed: Option<Paise>,
    field: &str,
) -> Step<Paise> {
    let (percent, less) = match discount {
        Some(DraftDiscount::Percent(p)) => (p.0, Decimal::ZERO),
        Some(DraftDiscount::Amount(a)) => (Decimal::ZERO, a.to_rupees()),
        None => (Decimal::ZERO, Decimal::ZERO),
    };
    if percent < Decimal::ZERO || percent > Decimal::ONE_HUNDRED || less < Decimal::ZERO {
        return Err(Halt::blocked(
            field.replace("amount", "discount"),
            "the discount cannot be less than nothing or more than the whole",
        ));
    }
    let exact = match line_amount(qty, rate, percent)? {
        LineAmount::Exact(paise) => paise.to_rupees(),
        LineAmount::Fraction(rupees) => rupees,
    }
    .checked_sub(less)
    .ok_or(MoneyError::Overflow)?;
    let Some(printed) = printed else {
        if exact.normalize().scale() > 2 {
            return Err(Halt::blocked(
                field,
                format!(
                    "quantity by rate is {exact}, a fraction of a paisa, and the bill's amount was not read; open the draft in the purchase form and type it"
                ),
            ));
        }
        return Ok(round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise)?);
    };
    let gap = printed
        .to_rupees()
        .checked_sub(exact)
        .ok_or(MoneyError::Overflow)?
        .abs();
    let agrees = if exact.normalize().scale() > 2 {
        gap < Decimal::new(1, 2)
    } else {
        gap.is_zero()
    };
    if agrees && !printed.is_negative() {
        return Ok(printed);
    }
    Err(Halt::blocked(
        field,
        format!(
            "the bill prints {} for this row, but its quantity by rate less discount is {}",
            format_inr(printed),
            round_rupees_to_paise(exact, RoundingRule::HalfUpToPaise)
                .ok()
                .filter(|paise| paise.to_rupees() == exact)
                .map_or_else(|| exact.normalize().to_string(), format_inr)
        ),
    ))
}

/// The first row whose printed GST rate is not the one the engine used, with both.
/// `line_rates` are the engine's, a row each.
#[must_use]
pub fn rate_difference(
    d: &VoucherDraft,
    threshold_permille: u16,
    line_rates: &[Decimal],
) -> Option<(String, String)> {
    d.items
        .iter()
        .zip(line_rates)
        .enumerate()
        .find_map(|(index, (row, engine))| {
            let printed = row
                .gst_rate
                .as_ref()
                .filter(|r| r.is_confident(threshold_permille))?;
            (printed.value.0 != *engine).then(|| {
                (
                    format!("items[{index}].gst_rate"),
                    format!(
                        "the bill charges {}% on '{}' and the item's rate is {}%; correct whichever is wrong",
                        printed.value.0.normalize(),
                        row.name.value,
                        engine.normalize()
                    ),
                )
            })
        })
}

/// What the person should know of the rows though it stops nothing: a printed HSN or SAC that is
/// not the item's. The voucher and the returns take the item's.
#[must_use]
pub fn item_notes(
    d: &VoucherDraft,
    masters: &Masters,
    threshold_permille: u16,
    choices: &PurchaseChoices,
) -> Vec<String> {
    if !super::by_items(d, choices) {
        return Vec::new();
    }
    d.items
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            let printed = row
                .hsn
                .as_ref()
                .filter(|h| h.is_confident(threshold_permille))?;
            let item = masters.stock_items.get(&item_of(index, row, choices)?)?;
            let held = item.hsn.as_ref().map(|h| h.as_str().to_owned());
            let printed = printed.value.trim();
            // A bill may print the first four or six digits of the code.
            let agrees = held
                .as_deref()
                .is_some_and(|h| h.starts_with(printed) || printed.starts_with(h));
            (!agrees).then(|| {
                format!(
                    "The bill prints HSN/SAC {printed} for '{}'. The voucher takes the item's: {}.",
                    item.name,
                    held.as_deref().unwrap_or("none")
                )
            })
        })
        .collect()
}
