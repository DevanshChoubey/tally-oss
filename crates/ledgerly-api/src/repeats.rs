//! Vouchers an import brings in a second time (round s110).
//!
//! Two answers are needed, one for each kind of voucher:
//!
//! - **One with an identity.** Every voucher this company exports carries an identity of its own
//!   ([`Api::voucher_identities`]), so the file imported again is matched by it, as a voucher from
//!   another program is by its GUID.
//! - **One without.** A sheet row has no identity, and neither has a voucher in a file that leaves
//!   it out. Two equal cash sales on one day are ordinary business, so an equal voucher is never
//!   dropped in silence and never brought in twice in silence: [`Repeats`] finds the ones that were
//!   in the books before the import started, the import leaves them out and names them, and the user
//!   says whether they go in too.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ledgerly_core::{Date, DrCr, LedgerId, Paise, StockItemId, VoucherId, VoucherTypeId};
use ledgerly_model::{Books, Masters, Voucher, VoucherStatus};
use ledgerly_store::Event;

use crate::events::read_all;
use crate::{Api, ApiError};

/// Where an import keeps the number a file gives a voucher that is numbered here.
pub(crate) const SOURCE_NUMBER_KEY: &str = "VOUCHERNUMBER";

/// What makes two vouchers look the same: the type, date and party, what is posted to each ledger
/// and side (`true` for a debit) however it is split into lines, and the stock lines.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Look {
    date: Date,
    type_id: VoucherTypeId,
    party: Option<LedgerId>,
    postings: BTreeMap<(LedgerId, bool), i128>,
    stock: Vec<(StockItemId, String, Paise)>,
}

fn look(v: &Voucher) -> Look {
    let mut postings: BTreeMap<(LedgerId, bool), i128> = BTreeMap::new();
    for l in &v.ledger_lines {
        let at = postings
            .entry((l.ledger, l.amount.side == DrCr::Dr))
            .or_default();
        // An i128 holds the sum of more i64 amounts than a voucher can have lines.
        *at = at.saturating_add(i128::from(l.amount.amount.get()));
    }
    let mut stock: Vec<(StockItemId, String, Paise)> = v
        .inventory_lines
        .iter()
        .map(|l| {
            let mut quantity = l.qty.0.normalize().to_string();
            if let Some(billed) = l.refs.billed {
                quantity = format!("{quantity}, {} billed", billed.0.normalize());
            }
            (l.item, quantity, l.amount)
        })
        .collect();
    stock.sort();
    Look {
        date: v.date,
        type_id: v.type_id,
        party: v.party,
        postings,
        stock,
    }
}

/// One voucher of the books as an import compares with it.
struct Held {
    id: VoucherId,
    numbers: Vec<String>,
    narration: String,
}

/// The vouchers that were in the books when an import started, by what they look like. Each is
/// matched once, so a file with two equal vouchers is a repeat of two in the books, not of one.
pub(crate) struct Repeats(BTreeMap<Look, Vec<Held>>);

impl Repeats {
    /// Matches nothing: the user has said the vouchers are new.
    pub(crate) fn none() -> Self {
        Self(BTreeMap::new())
    }

    /// The vouchers of `books` that `counts` picks. A cancelled one carries no amounts and is
    /// never matched.
    pub(crate) fn of(books: &Books, counts: impl Fn(&Voucher) -> bool) -> Self {
        let mut by_look: BTreeMap<Look, Vec<Held>> = BTreeMap::new();
        for v in books.vouchers.values() {
            if v.status == VoucherStatus::Cancelled || !counts(v) {
                continue;
            }
            let from_file = v.rare.extra.get(SOURCE_NUMBER_KEY).cloned();
            let numbers = v.number.as_deref().map(str::to_owned);
            by_look.entry(look(v)).or_default().push(Held {
                id: v.id,
                numbers: numbers.into_iter().chain(from_file).collect(),
                narration: v.narration.trim().to_owned(),
            });
        }
        Self(by_look)
    }

    /// The voucher `v` looks like a repeat of, taken so that the next equal one matches another.
    /// `number` is the number the file gives `v`: one that differs, or a narration that differs
    /// from the one in the books, makes it another voucher.
    pub(crate) fn take(&mut self, v: &Voucher, number: Option<&str>) -> Option<VoucherId> {
        let held = self.0.get_mut(&look(v))?;
        let number = number.map(str::trim).filter(|n| !n.is_empty());
        let narration = v.narration.trim();
        let at = held.iter().position(|h| {
            let same_number =
                number.is_none_or(|n| h.numbers.is_empty() || h.numbers.iter().any(|x| x == n));
            let same_words =
                narration.is_empty() || h.narration.is_empty() || narration == h.narration;
            same_number && same_words
        })?;
        Some(held.remove(at).id)
    }
}

/// Why a voucher was left out as a repeat of voucher `id`.
pub(crate) fn repeat_reason(books: &Books, id: VoucherId) -> String {
    let like = books
        .vouchers
        .get(&id)
        .map_or_else(|| "a voucher".to_owned(), |v| named(&books.masters, v));
    format!(
        "it looks like a repeat of {like}, which was in the books before this import: the same \
         date, type, party and amounts. It was left out"
    )
}

/// `Sales voucher 12 dated 2026-10-05`.
pub(crate) fn named(masters: &Masters, v: &Voucher) -> String {
    format!(
        "{} voucher {} dated {}",
        masters
            .voucher_types
            .get(&v.type_id)
            .map_or("", |t| t.name.as_str()),
        v.number.as_deref().unwrap_or("(no number)"),
        v.date
    )
}

impl Api {
    /// The identity each voucher entered in this company is exported with: the hash of the audit
    /// record that posted it, then that record's number.
    ///
    /// The hash covers the voucher, the moment it was posted and the whole chain before it, so no
    /// other company's voucher has it, nor one entered in another copy of this company after the
    /// copies parted (the help warns of copies whose vouchers "hold same Voucher ID",
    /// <https://help.tallysolutions.com/import-data-faq/>, read 2026-12-21). It never changes, and
    /// unlike a voucher id it is not given again after the last voucher is deleted.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read.
    pub(crate) fn voucher_identities(&self) -> Result<BTreeMap<VoucherId, String>, ApiError> {
        let records = read_all(self.store())?;
        Ok(records
            .iter()
            .filter_map(|r| {
                if let Event::VoucherPosted(v) = &r.event {
                    Some((v.id, identity(&r.hash, r.seq.0)))
                } else {
                    None
                }
            })
            .collect())
    }
}

/// `hash` cut to a GUID's 32 digits, in its groups, then `seq` in eight.
fn identity(hash: &[u8; 32], seq: u64) -> String {
    let mut out = String::with_capacity(45);
    for (at, byte) in hash.iter().take(16).enumerate() {
        if matches!(at, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        // Writing to a `String` cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    let _ = write!(out, "-{seq:08x}");
    out
}
