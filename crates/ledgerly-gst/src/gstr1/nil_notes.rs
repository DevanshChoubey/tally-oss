//! Credit notes with an exempt, nil-rated or non-GST line (round s111): Table 8 net of them.
//!
//! # Where such a line goes
//!
//! No one page says it in a sentence, so the reading and its sources are given here (all read
//! 2026-12-25):
//!
//! * Table 9, which takes notes, is by its heading for "taxable outward supply details furnished in
//!   returns for earlier tax periods in Table 4, 5 and 6 [including debit notes, credit notes ...]"
//!   (FORM GSTR-1, CGST Rules Part B, <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>).
//!   Exempt supplies are in Table 8, not in those.
//! * GSTR-3B 3.1(c) and 3.1(e) are filled from Table 8 alone, and the GSTN advisory on it says for
//!   these rows too "Net positive values shall be reported in respective tables. Net negative
//!   values, if any, shall not be considered"
//!   (<https://tutorial.gst.gov.in/downloads/news/auto_population_of_details_in_gstr3b_5122020.pdf>):
//!   Table 8 is a net figure. In Table 9B at 0% the note would come off 3.1(a) instead, whose
//!   heading leaves exempt supplies out.
//! * The accounting product's page shows "the net values of nil rated, exempt, and non-GST outward
//!   supplies" in this table
//!   (<https://help.tallysolutions.com/tally/india-gst-data-capturing-in-gstr-1-e-return-tally/>).
//!
//! Against it stands the instruction of FORM GSTR-9 row 5H, which gives Table 9B for the credit
//! notes on rows 5A to 5F, 5D to 5F (exempt, nil rated, non-GST) among them. The annual return
//! wants those notes in a row of their own, so it is refused for a year that has one
//! ([`exempt_note`]).
//!
//! The note's own recipient and place of supply choose the row (8A to 8D). A cell the notes take
//! below zero is not written: no page read shows one entered in Table 8, so the notes in it are
//! `NeedsCorrection`.

use std::collections::BTreeMap;

use ledgerly_core::{Gstin, Outcome, Paise, Period, VoucherId};
use ledgerly_model::Books;

use super::{Bucket, Eval, NilClass, NilKey, evaluate_period};
use crate::GstError;
use crate::pack::RulePack;

fn class_words(class: NilClass) -> &'static str {
    match class {
        NilClass::NilRated => "nil-rated",
        NilClass::Exempt => "exempt",
        NilClass::NonGst => "non-GST",
    }
}

fn row_words(key: NilKey) -> &'static str {
    match key {
        NilKey::InterB2b => "8A, inter-State to registered persons",
        NilKey::IntraB2b => "8B, intra-State to registered persons",
        NilKey::InterB2c => "8C, inter-State to unregistered persons",
        NilKey::IntraB2c => "8D, intra-State to unregistered persons",
    }
}

/// Lists every credit note in a cell of Table 8 whose net is below zero, and leaves it out.
pub(super) fn flag_table_8_below_zero(evals: &mut [Eval]) -> Result<(), GstError> {
    let mut cells: BTreeMap<(NilKey, NilClass), Paise> = BTreeMap::new();
    for (key, class, value) in evals
        .iter()
        .filter_map(|e| e.part.as_ref())
        .flat_map(|p| &p.nil)
    {
        let cell = cells.entry((*key, *class)).or_insert(Paise::ZERO);
        *cell = cell.checked_add(*value)?;
    }
    for e in &mut *evals {
        let below = e.part.as_ref().and_then(|p| {
            p.nil.iter().find(|(key, class, value)| {
                value.is_negative()
                    && cells
                        .get(&(*key, *class))
                        .is_some_and(|net| net.is_negative())
            })
        });
        let Some((key, class, _)) = below else {
            continue;
        };
        e.reason = Some(format!(
            "unsupported: the credit notes of this period are more than its {} supplies in Table 8 ({}), so the figure would be below zero, and no page read shows one in this table; enter Table 8 in the portal by hand",
            class_words(*class),
            row_words(*key)
        ));
        e.bucket = Bucket::NeedsCorrection;
        e.in_tables = false;
        e.part = None;
    }
    Ok(())
}

/// The first credit note of `period` that takes something off Table 8, for the annual return.
///
/// # Errors
/// As [`super::build_gstr1`].
pub(crate) fn exempt_note(
    books: &Books,
    gstin: &Gstin,
    period: Period,
    pack: &RulePack,
) -> Result<Option<VoucherId>, GstError> {
    let Outcome::Value(evals) = evaluate_period(books, gstin, period, pack)? else {
        return Ok(None);
    };
    Ok(evals
        .iter()
        .find(|e| {
            e.part
                .as_ref()
                .is_some_and(|p| p.nil.iter().any(|(_, _, value)| value.is_negative()))
        })
        .map(|e| e.id))
}
