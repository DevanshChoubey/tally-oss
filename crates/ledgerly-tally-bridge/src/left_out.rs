//! The vouchers an import leaves out (round s111).
//!
//! One voucher that cannot be taken does not stop a pull: the rest comes in, and the voucher is
//! listed with its type, number, date and the reason, as the import from a file lists its
//! exceptions ([`crate::file_import`]). A voucher that is not there makes every balance and stock
//! it touches differ from the other program's, so the list is a part of the result of its own, not
//! one of the warnings, and the check against the other program's figures shows the differences.
//!
//! Left out: a voucher the reader cannot read, one the mapping refuses, one whose tracking number does
//! not fit the others or whose goods another voucher moves already, and one whose stock the books would
//! refuse to load.
//!
//! Still refused whole, with nothing written:
//! - a master that cannot be taken: every voucher that uses it would be wrong or left out;
//! - a reply that is not the other program's XML, ends early, or holds a voucher outside the dates
//!   asked for: what else is missing from it is not known;
//! - a pull again that would change a voucher of a locked period, or one that a bank date, a
//!   working, an IRN or an e-way bill entered here rests on ([`crate::repull`]).
//!
//! A pull again takes a voucher left out before as soon as it can be read: the books do not hold its
//! GUID, so it is new. A voucher the books hold and the new pull leaves out stays as it is.

use std::collections::BTreeMap;
use std::fmt;

use ledgerly_core::{Date, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{Masters, Voucher};
use ledgerly_store::StoreError;
use ledgerly_store::stock_load::moves_from_vouchers;
use ledgerly_tally_xml::vouchers::{TVoucher, UnreadVoucher};

use crate::mapping::{MapError, check_stock, describe_voucher, voucher_label};
use crate::tracked::brought_back_twice;

/// A voucher of the other program that an import did not take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOutVoucher {
    /// Its voucher type.
    pub voucher_type: String,
    /// Its number, when it has one.
    pub number: Option<String>,
    /// Its date, when that could be read.
    pub date: Option<Date>,
    /// Its identity in the other program.
    pub guid: Option<String>,
    /// Why it was not taken.
    pub reason: String,
    /// `true` when the books hold it from an earlier import: it stays there as it was.
    pub kept: bool,
}

impl LeftOutVoucher {
    /// `v`, which `why` keeps out.
    pub(crate) fn of(v: &TVoucher, why: &MapError) -> Self {
        LeftOutVoucher {
            voucher_type: v.voucher_type.clone(),
            number: v.number.clone(),
            date: Some(v.date),
            guid: v.guid.clone(),
            reason: reason_after(&voucher_label(v), why),
            kept: false,
        }
    }

    /// A mapped voucher that is kept out for `reason`.
    fn mapped(m: &Masters, v: &Voucher, reason: String) -> Self {
        LeftOutVoucher {
            voucher_type: m
                .voucher_types
                .get(&v.type_id)
                .map_or_else(String::new, |t| t.name.clone()),
            number: v.number.as_deref().map(str::to_owned),
            date: Some(v.date),
            guid: v.tally.as_ref().map(|t| t.guid.clone()),
            reason,
            kept: false,
        }
    }

    /// A voucher the reader could not read.
    pub(crate) fn unread(v: &UnreadVoucher) -> Self {
        LeftOutVoucher {
            voucher_type: v.voucher_type.clone(),
            number: v.number.clone(),
            date: v.date,
            guid: v.guid.clone(),
            reason: format!("it cannot be read: {}", v.error),
            kept: false,
        }
    }

    /// The voucher as the user knows it: `Sales voucher 1 dated 2026-05-01`.
    #[must_use]
    pub fn object(&self) -> String {
        let date = self
            .date
            .map_or_else(|| "with no date read".to_owned(), |d| format!("dated {d}"));
        format!(
            "{} voucher {} {date}",
            self.voucher_type,
            self.number.as_deref().unwrap_or("(no number)")
        )
    }
}

impl fmt::Display for LeftOutVoucher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.object(), self.reason)?;
        if self.kept {
            write!(f, ". The one already in these books stays as it was")?;
        }
        Ok(())
    }
}

/// What `why` says, without the voucher's own name at its start.
fn reason_after(label: &str, why: &MapError) -> String {
    let text = if let MapError::Unsupported { what, reason } = why {
        format!("{what}: {reason}")
    } else {
        why.to_string()
    };
    text.strip_prefix(label).map_or_else(
        || text.clone(),
        |rest| rest.trim_start_matches([':', ' ']).to_owned(),
    )
}

/// Takes out of `vouchers` each one whose stock the books would refuse to load, with why. `held`
/// gives the version of a voucher the books hold, which then stands in its place; `may` says
/// whether the import brought the voucher, so that it can be left out.
///
/// # Errors
/// [`MapError`] when what is refused is not a voucher the import brought.
pub(crate) fn take_out_refused(
    masters: &Masters,
    vouchers: &mut SharedMap<VoucherId, Voucher>,
    held: impl Fn(VoucherId) -> Option<Voucher>,
    may: impl Fn(VoucherId) -> bool,
) -> Result<BTreeMap<VoucherId, LeftOutVoucher>, MapError> {
    let mut out = BTreeMap::new();
    if moves_from_vouchers(masters, vouchers).is_ok() {
        return Ok(out);
    }
    // Most refusals are of a voucher by itself, so these are found in one pass.
    let alone: Vec<VoucherId> = vouchers
        .iter()
        .filter(|(id, v)| may(**id) && refused_alone(masters, v))
        .map(|(id, _)| *id)
        .collect();
    let mut alone = alone.into_iter();
    loop {
        let id = match alone.next() {
            Some(id) => id,
            None => match moves_from_vouchers(masters, vouchers) {
                Ok(_) => return Ok(out),
                Err(StoreError::Unsupported { voucher, .. })
                    if may(voucher) && !out.contains_key(&voucher) =>
                {
                    voucher
                }
                Err(_) => return check_stock(masters, vouchers).map(|()| out),
            },
        };
        let Some(v) = vouchers.get(&id).cloned() else {
            continue;
        };
        let why = check_stock(masters, &only(&v))
            .and_then(|()| check_stock(masters, vouchers))
            .err()
            .map_or_else(String::new, |e| {
                reason_after(&describe_voucher(masters, &v), &e)
            });
        out.insert(id, LeftOutVoucher::mapped(masters, &v, why));
        match held(id) {
            Some(before) => {
                vouchers.insert(id, before);
            }
            None => {
                vouchers.remove(&id);
            }
        }
    }
}

fn only(v: &Voucher) -> SharedMap<VoucherId, Voucher> {
    [(v.id, v.clone())].into_iter().collect()
}

fn refused_alone(masters: &Masters, v: &Voucher) -> bool {
    matches!(
        moves_from_vouchers(masters, &only(v)),
        Err(StoreError::Unsupported { .. })
    )
}

/// Takes out of `vouchers` each one whose tracking number does not fit the others, with why: a
/// credit note and a rejection in that bring the same goods back ([`crate::tracked`]; the later one is
/// taken out), and a voucher that would be refused if it were entered here
/// ([`ledgerly_stock::tracking::misfits`]). `held` gives the version of a voucher the books hold.
pub(crate) fn take_out_misfits(
    masters: &Masters,
    vouchers: &mut SharedMap<VoucherId, Voucher>,
    held: impl Fn(VoucherId) -> Option<Voucher>,
) -> BTreeMap<VoucherId, LeftOutVoucher> {
    let mut out = BTreeMap::new();
    let mut take = |vouchers: &mut SharedMap<VoucherId, Voucher>, id, mut why: String| {
        let Some(v) = vouchers.remove(&id) else {
            return;
        };
        if held(id).is_some_and(|before| crate::tracked::moved_unnumbered(masters, &before, &v)) {
            why.push_str(
                ". The one in these books was read without its number, so its goods are counted \
                 twice in the stock here until that is put right",
            );
        }
        out.insert(id, LeftOutVoucher::mapped(masters, &v, why));
    };
    for (id, why) in brought_back_twice(masters, vouchers, |_| true) {
        take(vouchers, id, why);
    }
    for (id, why) in ledgerly_stock::tracking::misfits(masters, vouchers) {
        take(vouchers, id, why.to_string());
    }
    out
}

/// Takes out of `vouchers`, the books as a pull again leaves them, each voucher the pull brought
/// (`may`) that brings back goods another one brings back already, with why. `held` gives the version
/// the books hold, which then stands in its place.
pub(crate) fn take_out_returned_twice(
    masters: &Masters,
    vouchers: &mut SharedMap<VoucherId, Voucher>,
    held: impl Fn(VoucherId) -> Option<Voucher>,
    may: impl Fn(VoucherId) -> bool,
) -> BTreeMap<VoucherId, LeftOutVoucher> {
    let mut out = BTreeMap::new();
    for (id, why) in brought_back_twice(masters, vouchers, may) {
        if let Some(v) = vouchers.remove(&id) {
            out.insert(id, LeftOutVoucher::mapped(masters, &v, why));
        }
        if let Some(before) = held(id) {
            vouchers.insert(id, before);
        }
    }
    out
}
