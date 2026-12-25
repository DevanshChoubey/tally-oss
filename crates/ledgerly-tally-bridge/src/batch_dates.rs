//! The manufacturing and expiry dates of a batch in an export (round s111).
//!
//! `MFDON` and `EXPIRYPERIOD` are fields of a batch allocation, on a stock item's opening and on a
//! voucher line alike: the import sheet's "Item Allocations - Mfg. Date" has the alias "Mfd on" and
//! "Item Allocations - Expiry Date" the alias "Expiry Period"
//! (<https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//! 2026-12-25), and the TDL appendix has `ExpiryPeriod` in a stock item's Batch Allocations
//! (<https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>, read
//! 2026-12-25). An export writes the expiry as `<EXPIRYPERIOD JD="46152"
//! P="31-Mar-27">31-Mar-27</EXPIRYPERIOD>` and an unset date as an empty element (TallyPrime 7.2,
//! 2026-10-28, the capture `stock_movement_stock_journal_inventory_shape_lab_live` of
//! github.com/ComplyEaze/bridge at `3b34a8dd`, read 2026-12-25). A set `MFDON` was not seen; it is read as
//! any date of an export (`YYYYMMDD`) or in the form above.
//!
//! An expiry typed as a period ("three months from the date of manufacture",
//! [`ledgerly_model::shelf_life`]) is worked out from the manufacturing date the same batch has;
//! with none, or where the period has no such day, the expiry is left out and said. A two-digit
//! year is of this century.
//!
//! The dates belong to the batch, so they are taken when the batch is first met; a later line that
//! gives others is said and changes nothing.

use ledgerly_core::Date;
use ledgerly_model::Batch;
use ledgerly_model::shelf_life::ShelfLife;
use ledgerly_tally_xml::vouchers::parse_tally_date;

use crate::alt_unit::says_nothing;
use crate::stock::clean;

/// The manufacturing date tag of a batch allocation.
pub(crate) const MFG_TAG: &str = "MFDON";
/// The expiry tag of a batch allocation.
pub(crate) const EXPIRY_TAG: &str = "EXPIRYPERIOD";

/// The dates of one batch allocation, and what of them was not taken.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BatchDates {
    pub(crate) mfg: Option<Date>,
    pub(crate) expiry: Option<Date>,
    pub(crate) notes: Vec<String>,
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// `20270331`, `31-Mar-27` or `31-Mar-2027`.
fn date_of(text: &str) -> Option<Date> {
    if let Ok(date) = parse_tally_date(text) {
        return Some(date);
    }
    let parts: Vec<&str> = text.split('-').map(str::trim).collect();
    let [day, month, year] = parts.as_slice() else {
        return None;
    };
    let month = month.to_lowercase();
    let at = MONTHS.iter().position(|m| *m == month)?;
    let month = time::Month::try_from(u8::try_from(at).ok()?.checked_add(1)?).ok()?;
    let year: i32 = match year.len() {
        2 => year.parse::<i32>().ok()?.checked_add(2000)?,
        4 => year.parse().ok()?,
        _ => return None,
    };
    Date::from_calendar_date(year, month, day.parse().ok()?).ok()
}

/// Reads the two texts of a batch called `batch`.
pub(crate) fn read(batch: &str, mfg: Option<&str>, expiry: Option<&str>) -> BatchDates {
    let mut out = BatchDates::default();
    let said = |text: Option<&str>| text.map(clean).filter(|t| !says_nothing(t));
    if let Some(text) = said(mfg) {
        out.mfg = date_of(&text);
        if out.mfg.is_none() {
            out.notes.push(format!(
                "the manufacturing date '{text}' of batch '{batch}' is not a date and is not \
                 imported"
            ));
        }
    }
    let Some(text) = said(expiry) else {
        return out;
    };
    let read = match (date_of(&text), ShelfLife::parse(&text), out.mfg) {
        (Some(date), _, _) => Ok(date),
        (None, Some(period), Some(mfg)) => period.expiry(mfg),
        (None, Some(_), None) => {
            Err("the batch has no manufacturing date to count from".to_owned())
        }
        (None, None, _) => Err("it is not a date or a period".to_owned()),
    };
    match read {
        Ok(date) if out.mfg.is_some_and(|m| date < m) => out.notes.push(format!(
            "the expiry '{text}' of batch '{batch}' is before its manufacturing date and is not \
             imported"
        )),
        Ok(date) => out.expiry = Some(date),
        Err(why) => out.notes.push(format!(
            "the expiry '{text}' of batch '{batch}' is not imported: {why}"
        )),
    }
    out
}

/// What to say when a line gives `found` for a batch that has other dates here.
pub(crate) fn differs(held: &Batch, found: &BatchDates) -> Option<String> {
    let other = |given: Option<Date>, kept: Option<Date>| given.is_some() && given != kept;
    let show = |date: Option<Date>| date.map_or_else(|| "none".to_owned(), |d| d.to_string());
    let mut said = Vec::new();
    if other(found.mfg, held.mfg) {
        said.push(format!(
            "manufacturing date {} (kept: {})",
            show(found.mfg),
            show(held.mfg)
        ));
    }
    if other(found.expiry, held.expiry) {
        said.push(format!(
            "expiry date {} (kept: {})",
            show(found.expiry),
            show(held.expiry)
        ));
    }
    (!said.is_empty()).then(|| {
        format!(
            "batch '{}' is given with {}; a batch has one set of dates here, so the ones it has are \
             kept. Alter the batch if they are wrong",
            held.name,
            said.join(" and ")
        )
    })
}
