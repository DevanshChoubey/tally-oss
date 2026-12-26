//! The order of vouchers inside one date (round s103).
//!
//! The Day Book page: an inserted voucher goes "in the exact chronological order of the voucher
//! type" and an added one "gets added to the last position of that voucher type for the selected
//! date" (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-20). A list that sorted
//! by date and then by id showed an inserted voucher last on its date, though it holds a lower
//! number than its neighbours.
//!
//! The rule, one for every list that shows vouchers of a date:
//!
//! 1. Vouchers are listed by date.
//! 2. On one date, the vouchers are first put in the order they were saved (their ids). Each of
//!    them stands in a place of that order.
//! 3. The vouchers of one type and series whose number is written as the type writes it (prefix,
//!    counter, suffix) are then put in counter order, and they take back, in that order, the
//!    places the same vouchers held in rule 2. A voucher whose number has no counter (typed by
//!    hand, a type that numbers by hand or not at all) keeps its place.
//!
//! So vouchers of different types keep the order they were saved in relative to each other as far
//! as the places allow: a voucher only ever takes a place another voucher of its own type and
//! series held. The rule is total (every voucher has one place) and the same on every list,
//! because every list asks [`DayOrder::key`]. It changes no stored data, no number and no figure:
//! only the order rows are shown in, and so the running balance of a ledger, which follows the
//! rows. Stock valuation, bill settlement and the other workings read the vouchers in their own
//! order and are not changed by it.

use std::collections::BTreeMap;

use ledgerly_core::{Date, VoucherId, VoucherTypeId};
use ledgerly_model::{Books, NumberingMethod, Voucher};

use crate::numbering::counter_of;

/// The vouchers of the books that stand in another place than the order they were saved in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DayOrder {
    /// Each voucher that moved, and the id of the voucher whose place it takes.
    place: BTreeMap<VoucherId, VoucherId>,
}

/// The vouchers that are counted together on one date: the date, the type and the series.
type Sequence<'a> = (Date, VoucherTypeId, Option<&'a str>);

/// Whether numbers of this method are counters in a sequence.
const fn sequenced(method: NumberingMethod) -> bool {
    match method {
        NumberingMethod::Automatic
        | NumberingMethod::AutomaticManualOverride
        | NumberingMethod::MultiUserAuto => true,
        NumberingMethod::Manual | NumberingMethod::None => false,
    }
}

/// The sequence `v` is counted in and its counter, when its number has one.
fn counted<'a>(books: &'a Books, v: &'a Voucher) -> Option<(Sequence<'a>, u64)> {
    let cfg = &books.masters.voucher_types.get(&v.type_id)?.numbering;
    if !sequenced(cfg.method) {
        return None;
    }
    let counter = counter_of(v.number.as_deref()?, &cfg.prefix, &cfg.suffix)
        .ok()
        .flatten()?;
    Some(((v.date, v.type_id, v.rare.series.as_deref()), counter))
}

impl DayOrder {
    /// Reads the order of the books' vouchers inside each date.
    #[must_use]
    pub fn of(books: &Books) -> Self {
        Self::on(books, |_| true)
    }

    /// The order of the vouchers of the dates `wanted` takes: all a list of those dates needs,
    /// since a voucher only takes a place on its own date (round s111).
    #[must_use]
    pub fn on(books: &Books, wanted: impl Fn(Date) -> bool) -> Self {
        // The vouchers are read in the order they were saved, so a sequence whose counters never
        // fall is in its place already: only the others are ranked.
        let mut last: BTreeMap<Sequence<'_>, (u64, bool)> = BTreeMap::new();
        let mut any = false;
        for v in books.vouchers.values().filter(|v| wanted(v.date)) {
            let Some((sequence, counter)) = counted(books, v) else {
                continue;
            };
            let held = last.entry(sequence).or_insert((counter, false));
            let falls = counter < held.0;
            any |= falls;
            *held = (counter, held.1 || falls);
        }
        let mut place = BTreeMap::new();
        if !any {
            return DayOrder { place };
        }
        last.retain(|_, (_, falls)| *falls);
        let mut groups: BTreeMap<Sequence<'_>, Vec<(u64, VoucherId)>> = BTreeMap::new();
        for v in books.vouchers.values().filter(|v| wanted(v.date)) {
            if let Some((sequence, counter)) = counted(books, v)
                && last.contains_key(&sequence)
            {
                groups.entry(sequence).or_default().push((counter, v.id));
            }
        }
        for members in groups.values() {
            let mut ranked = members.clone();
            ranked.sort_unstable();
            for (held, (_, id)) in members.iter().zip(&ranked) {
                if held.1 != *id {
                    place.insert(*id, held.1);
                }
            }
        }
        DayOrder { place }
    }

    /// The key a list sorts a voucher of `id`, dated `date`, by.
    #[must_use]
    pub fn key(&self, date: Date, id: VoucherId) -> (Date, VoucherId) {
        (date, self.place.get(&id).copied().unwrap_or(id))
    }

    /// How many vouchers stand in another place than the order they were saved in.
    #[must_use]
    pub fn moved(&self) -> usize {
        self.place.len()
    }
}
