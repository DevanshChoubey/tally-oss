//! Cost centre classes (round s111): named percentages by which a line is given to cost centres.
//!
//! Sources, read 2026-12-25: <https://help.tallysolutions.com/cost-centre-class/> ("automatically
//! allocate incomes and expenses to Cost Centres based on predefined percentages"; a class has a
//! Class Name, a Cost Category and Cost Centres, and a percentage of allocation for each) and
//! <https://help.tallysolutions.com/docs/te9rel65/Creating_Masters/Accounts_Info/Cost_Centre_Class.htm>
//! (one class can give to centres of several categories in parallel; its examples are 100% to one
//! centre, and 50% and 50% to two).
//!
//! Two rules the pages do not state:
//!
//! - The percentages of each category must come to 100. A voucher whose parts of a category do not
//!   add up to the line is refused (`ledgerly-model`, `validate_voucher`), so a class that came to
//!   anything else could never be used.
//! - No page says how a part that is not a whole number of paise is rounded, or which centre takes
//!   the difference. Such a split is refused, naming the part; it is never rounded.

use std::collections::BTreeMap;

use ledgerly_core::{CostCategoryId, CostCentreId, Decimal, Outcome, Paise};
use ledgerly_model::{CostAllocation, Masters};
use serde::{Deserialize, Serialize};

/// The most places a percentage may have, so that a part of any amount is worked out exactly. Our
/// limit; no page sets one.
const MAX_PLACES: u32 = 4;

/// What a refusal of a class names.
const WHAT: &str = "cost centre class";

/// The part of a line one cost centre takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostClassPart {
    /// The centre.
    pub centre: CostCentreId,
    /// Its name when the class was saved. The id of a deleted centre can go to a new one, so a
    /// centre by another name is not taken for it.
    pub name: String,
    /// Its percentage of the line.
    pub percent: Decimal,
}

/// A cost centre class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostClass {
    /// The class name.
    pub name: String,
    /// The centres and their percentages, in the order given.
    pub parts: Vec<CostClassPart>,
}

/// The category of the centre `part` names, or why there is none.
fn category(masters: &Masters, part: &CostClassPart) -> Result<CostCategoryId, String> {
    masters
        .cost_centres
        .get(&part.centre)
        .filter(|c| c.name == part.name)
        .map(|c| c.category)
        .ok_or_else(|| {
            format!(
                "there is no cost centre {} now; choose the centre again in the class",
                part.name
            )
        })
}

/// Why `class` cannot be used, or `None`: it has no name or no part, a percentage is not above
/// zero or has more than four places, a centre is given twice or is not in the books, or a category does not come to 100.
#[must_use]
pub fn fault(masters: &Masters, class: &CostClass) -> Option<String> {
    if class.name.trim().is_empty() {
        return Some("the class has no name".to_owned());
    }
    if class.parts.is_empty() {
        return Some("the class gives nothing to any cost centre".to_owned());
    }
    let mut totals: BTreeMap<CostCategoryId, Decimal> = BTreeMap::new();
    for (at, part) in class.parts.iter().enumerate() {
        if part.percent <= Decimal::ZERO {
            return Some(format!("the percentage of {} is not above zero", part.name));
        }
        if part.percent.normalize().scale() > MAX_PLACES {
            return Some(format!(
                "the percentage of {} has more than {MAX_PLACES} decimal places",
                part.name
            ));
        }
        if class.parts.iter().take(at).any(|p| p.centre == part.centre) {
            return Some(format!("{} is given twice", part.name));
        }
        let category = match category(masters, part) {
            Ok(category) => category,
            Err(why) => return Some(why),
        };
        let total = totals.entry(category).or_default();
        *total = match total.checked_add(part.percent) {
            Some(sum) => sum,
            None => return Some(format!("the percentage of {} is too large", part.name)),
        };
    }
    let hundred = Decimal::ONE_HUNDRED;
    totals
        .into_iter()
        .find(|(_, total)| *total != hundred)
        .map(|(id, total)| {
            let name = masters.cost_categories.get(&id).map_or("", |c| &c.name);
            format!(
                "the percentages of {name} come to {}, not 100",
                total.normalize()
            )
        })
}

/// The parts of a line of `amount` by `class`; `Unsupported` for a class with a [`fault`] and for
/// a part that is not a whole number of paise.
#[must_use]
pub fn split(masters: &Masters, class: &CostClass, amount: Paise) -> Outcome<Vec<CostAllocation>> {
    if let Some(why) = fault(masters, class) {
        return Outcome::unsupported(format!("{WHAT} {}", class.name), why);
    }
    let whole = Decimal::from(amount.get());
    let mut out = Vec::with_capacity(class.parts.len());
    for part in &class.parts {
        let share = whole
            .checked_mul(part.percent)
            .and_then(|p| p.checked_div(Decimal::ONE_HUNDRED));
        let paise = share
            .filter(|s| s.fract().is_zero())
            .and_then(|s| i64::try_from(s).ok());
        let (Some(paise), Ok(category)) = (paise, category(masters, part)) else {
            return Outcome::unsupported(
                format!("{WHAT} {}", class.name),
                format!(
                    "{}% of {} for {} is not a whole number of paise, and no rule says how to round \
                     it; type the parts of this line",
                    part.percent.normalize(),
                    amount.to_rupees(),
                    part.name
                ),
            );
        };
        out.push(CostAllocation {
            category,
            centre: part.centre,
            amount: Paise::new(paise),
        });
    }
    Outcome::Value(out)
}
