//! Voucher post, alter, cancel and delete. **Card E3** implements this module.
//!
//! Frozen interface (plan card E3):
//!
//! ```text
//! pub fn post_voucher(v: Voucher, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError>;
//! pub fn alter_voucher(v: Voucher, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError>;
//! pub fn cancel_voucher(id: VoucherId, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError>;
//! pub fn delete_voucher(id: VoucherId, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError>;
//! ```
//!
//! # The period lock
//!
//! [`Books`] carries no lock date (see the E5 note in [`crate::locks`]), and the frozen signatures
//! above take nothing else, so the four frozen functions cannot know whether the books are locked
//! and **check no lock** (they behave as `lock = None`). Every caller that holds a lock date must
//! use the `_with_lock` variants, which take the lock as an argument and apply invariant 8 (spec
//! section 5) with [`check_unlocked`]. An interface request asks for the lock to travel in
//! [`Books`] so the frozen functions can enforce it themselves.
//!
//! # What each command checks
//!
//! - **post**: the id is new; the date is unlocked; model validation (invariants 1, 2 and 6, see
//!   `ledgerly_model::validate`); the voucher type is active; bill references against the bills
//!   already in the books (invariant 2, via [`validate_bill_refs`]); the number (automatic types
//!   get one allocated by [`crate::numbering::next_number`], manual types must bring one, both must be unique within
//!   their type, series and numbering period, and within the registration for a document numbered
//!   for each registration (round s110); GST sales invoices obey CGST Rules 2017, rule 46(b)).
//! - **alter**: the voucher exists, is not cancelled and keeps its type; both the stored date and
//!   the new date are unlocked; the same validation as post; a number or series change is refused
//!   for sales-side and `prevent_renumbering` types, allowed for others only if still unique; a
//!   new date with the same number must keep the number unique in its new numbering period
//!   (invariant 7); other vouchers that settle a bill this one opens must stay valid.
//! - **cancel**: the voucher exists, is not already cancelled and its date is unlocked. The number
//!   and series stay; lines and GST are dropped (see [`cancelled_form`]). A bill that other
//!   vouchers settle blocks the cancel.
//! - **insert** (round s102): the new voucher stands before a stored one and has its type, series
//!   and date. Under Renumber Vouchers it takes that voucher's number and the later ones move up
//!   by one, in one list of events; under Retain Original Voucher No. it takes the next free
//!   number. Nothing is changed when a voucher that must move is locked, held by the caller's
//!   `hold` or numbered in a way the type does not write: the refusal names it.
//! - **delete**: the voucher exists and its date is unlocked. Sales-side types (`Sales`, and
//!   `CreditNote`/`DebitNote` of a GST company) and any type with `prevent_renumbering` are never
//!   deleted: [`EngineError::SalesSeriesNoDelete`], cancel instead (invariant 7). A bill that
//!   other vouchers settle blocks the delete. Under Renumber Vouchers the later vouchers close the
//!   gap (round s37); [`delete_voucher_held`] refuses, naming the voucher, when one of them is
//!   locked or held by the caller's `hold` (round s104), and [`delete_voucher_keeping_numbers`]
//!   leaves every other number as it is.
//!
//! The 16-character GST number check applies to `Sales` only; credit and debit notes of a GST
//! company are sales-side for renumbering and delete, but are deliberately exempt from the check.
//! Posting a voucher whose status is already `Cancelled` is refused: use `cancel`.
//!
//! Not checked here, because other cards own them: GST tax recomputation (invariant 9), negative
//! stock and godown quantity sums, bank-reconciled instruments.

use std::collections::BTreeSet;

use ledgerly_core::{Date, FinancialYear, LedgerId, Month, Outcome, VoucherId};
use ledgerly_model::shared_rows::Rows;
use ledgerly_model::validate::validate_voucher;
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, Books, NumberingMethod, Renumbering, RestartPeriod, Voucher,
    VoucherStatus, VoucherType, registration_for,
};
use ledgerly_store::Event;

use crate::EngineError;
use crate::bills::validate_bill_refs;
use crate::locks::check_unlocked;
use crate::numbering::{NumberIndex, next_number_with, sequence_of};

/// Maximum length of a GST invoice serial number (CGST Rules 2017, rule 46(b)).
const GST_NUMBER_MAX: usize = 16;

type BillKey = (LedgerId, String);

fn invalid(field: &str, reason: impl Into<String>) -> EngineError {
    EngineError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

fn not_found(id: VoucherId) -> EngineError {
    EngineError::NotFound {
        what: format!("voucher {}", id.0),
    }
}

fn type_of<'a>(books: &'a Books, v: &Voucher) -> Result<&'a VoucherType, EngineError> {
    books
        .masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| EngineError::NotFound {
            what: format!("voucher type {}", v.type_id.0),
        })
}

/// Whether the base kind is a sales-side document whose number never changes and which is never
/// deleted. Credit and debit notes count only for a GST company, where they are GST documents.
fn is_sales_side(base: BaseVoucherKind, gst: bool) -> bool {
    match base {
        BaseVoucherKind::Sales => true,
        BaseVoucherKind::CreditNote | BaseVoucherKind::DebitNote => gst,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => false,
    }
}

fn never_renumbered(vt: &VoucherType, books: &Books) -> bool {
    vt.numbering.prevent_renumbering || is_sales_side(vt.base, books.company.features.gst)
}

/// Whether two dates are in the same numbering period of `restart`.
fn same_period(
    restart: RestartPeriod,
    a: Date,
    b: Date,
    books: &Books,
) -> Result<bool, EngineError> {
    match restart {
        RestartPeriod::Never => Ok(true),
        RestartPeriod::Monthly => Ok(a.year() == b.year() && a.month() == b.month()),
        RestartPeriod::Yearly => {
            let fy_start = books.company.fy_start;
            if fy_start.month() != Month::April || fy_start.day() != 1 {
                return Err(invalid(
                    "numbering",
                    "yearly restart is only supported for financial years starting on 1 April",
                ));
            }
            let fa = FinancialYear::containing(a)
                .map_err(|_| invalid("date", "date is outside the supported calendar range"))?;
            let fb = FinancialYear::containing(b)
                .map_err(|_| invalid("date", "date is outside the supported calendar range"))?;
            Ok(fa == fb)
        }
    }
}

/// The lock check for every date a command touches.
fn check_dates(dates: &[Date], lock: Option<Date>) -> Result<(), EngineError> {
    for date in dates {
        check_unlocked(*date, lock)?;
    }
    Ok(())
}

/// The series must be one the type configures (or none when it configures none).
fn check_series(vt: &VoucherType, series: Option<&str>) -> Result<(), EngineError> {
    match series {
        Some(s) if !vt.numbering.series.iter().any(|c| c == s) => Err(EngineError::NotFound {
            what: format!("series '{s}' of voucher type '{}'", vt.name),
        }),
        None if !vt.numbering.series.is_empty() => Err(invalid(
            "series",
            format!("'{}' has several series; choose one", vt.name),
        )),
        Some(_) | None => Ok(()),
    }
}

/// CGST Rules 2017, rule 46(b): at most 16 characters of letters, digits, hyphen and slash.
///
/// This must match the private `check_gst_number` in `numbering.rs` (card E4); it is copied because
/// that one is private (interface request: make it `pub(crate)`). Only `Sales` invoices are
/// checked: credit and debit notes are numbered by their own series and are exempt here by choice.
fn check_gst_number(number: &str) -> Result<(), EngineError> {
    if !number
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/')
    {
        return Err(invalid(
            "number",
            format!(
                "'{number}' has characters a GST invoice number cannot contain; \
                 use only letters, digits, hyphen and slash (CGST Rules, rule 46(b))"
            ),
        ));
    }
    if number.chars().count() > GST_NUMBER_MAX {
        return Err(EngineError::NumberTooLong {
            number: number.to_owned(),
            max: GST_NUMBER_MAX,
        });
    }
    Ok(())
}

/// Refuses a number already used by another voucher of the same type, series and period (and
/// registration, for a document numbered for each).
fn check_unique(
    v: &Voucher,
    number: &str,
    vt: &VoucherType,
    books: &Books,
    numbers: Option<&NumberIndex>,
) -> Result<(), EngineError> {
    let check = |other: &Voucher| -> Result<(), EngineError> {
        if other.id == v.id
            || other.type_id != v.type_id
            || other.rare.series != v.rare.series
            || other.number.as_deref() != Some(number)
        {
            return Ok(());
        }
        // Two registrations of the company may each use a number (round s110); a voucher that
        // records none may belong to either, so its number is taken in both.
        if let (Some(a), Some(b)) = (sequence_of(other, vt), sequence_of(v, vt))
            && a != b
        {
            return Ok(());
        }
        if same_period(vt.numbering.restart, other.date, v.date, books)? {
            return Err(EngineError::Duplicate {
                what: format!("voucher number '{number}' of '{}'", vt.name),
            });
        }
        Ok(())
    };
    match numbers {
        // Every voucher holding `number` in the type and series is among the holders; each is
        // checked against the books as the scan below would.
        Some(index) => {
            for id in index.holders(v.type_id, v.rare.series.as_deref(), number) {
                if let Some(other) = books.vouchers.get(&id) {
                    check(other)?;
                }
            }
        }
        None => {
            for other in books.vouchers.values() {
                check(other)?;
            }
        }
    }
    Ok(())
}

/// Checks a number that is already on the voucher; `allocated` when `next_number` just gave it.
fn check_given_number(
    v: &Voucher,
    vt: &VoucherType,
    books: &Books,
    allocated: bool,
    numbers: Option<&NumberIndex>,
) -> Result<(), EngineError> {
    let Some(number) = v.number.as_deref() else {
        return Ok(());
    };
    match vt.numbering.method {
        NumberingMethod::Automatic
        | NumberingMethod::AutomaticManualOverride
        | NumberingMethod::MultiUserAuto
        | NumberingMethod::Manual => {}
        NumberingMethod::None => {
            return Err(invalid(
                "number",
                format!(
                    "'{}' does not use voucher numbers; remove the number",
                    vt.name
                ),
            ));
        }
    }
    if number.is_empty() {
        return Err(invalid(
            "number",
            "the number is empty; type one or leave it out",
        ));
    }
    check_series(vt, v.rare.series.as_deref())?;
    if books.company.features.gst && vt.base == BaseVoucherKind::Sales {
        check_gst_number(number)?;
    }
    if allocated {
        // `next_number` gave one more than the highest counter of this type, series and period,
        // so no voucher there holds it; a second pass over the books would find nothing.
        return Ok(());
    }
    check_unique(v, number, vt, books, numbers)
}

/// Whether the number on `v`, a voucher not posted yet, can be used: the checks [`post_voucher`]
/// makes of a number it is given (a free number of the type, series and period, and the characters
/// and length rule 46(b) allows a GST sales invoice). A voucher with no number passes.
///
/// # Errors
/// The [`EngineError`] posting it would give.
pub fn check_new_number(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    check_given_number(v, type_of(books, v)?, books, false, None)
}

/// Gives a new voucher its number: allocated for automatic types, required for manual ones.
fn assign_number(
    mut v: Voucher,
    vt: &VoucherType,
    books: &Books,
    numbers: Option<&NumberIndex>,
) -> Result<Voucher, EngineError> {
    let allocated = match (vt.numbering.method, v.number.is_some()) {
        (
            NumberingMethod::Automatic
            | NumberingMethod::AutomaticManualOverride
            | NumberingMethod::MultiUserAuto,
            false,
        ) => {
            v.number = Some(
                next_number_with(
                    vt,
                    v.rare.series.as_deref(),
                    v.rare.gst_registration.as_ref(),
                    v.date,
                    books,
                    numbers,
                )?
                .into(),
            );
            true
        }
        (NumberingMethod::Manual, false) => {
            return Err(invalid(
                "number",
                format!("'{}' uses manual numbering; type the number in", vt.name),
            ));
        }
        (NumberingMethod::None, false)
        | (
            NumberingMethod::Automatic
            | NumberingMethod::AutomaticManualOverride
            | NumberingMethod::MultiUserAuto
            | NumberingMethod::Manual
            | NumberingMethod::None,
            true,
        ) => false,
    };
    check_given_number(&v, vt, books, allocated, numbers)?;
    Ok(v)
}

/// Names the New Ref allocations that were left without a name after the voucher's own number, or
/// after its type and number when the party already has a bill of that number.
///
/// The product shows the voucher's number as the name of a new reference ("In Name , the sales
/// voucher number appears. You can change this to any value",
/// <https://help.tallysolutions.com/article/Tally.ERP9/sales/sales-of-goods-services-tally.htm>, read
/// 2026-12-21), and a caller that builds the lines before the number exists (the invoice screen)
/// leaves the name empty. Each voucher type counts its own numbers, so a debit note 1 and a sale 1
/// on one customer would both be bill "1", which is one bill, not two. The page does not say what
/// happens then; the second is named "Debit Note 1", our own choice, which names the paper it is.
/// The same goes for every type that opens a bill, and for a number used again in a new year. A
/// name the caller typed is kept.
///
/// # Errors
/// [`EngineError::Invalid`] on field `bill name` when a New Ref has no name and the voucher has no
/// number to give it.
fn name_default_bills(
    mut v: Voucher,
    vt: &VoucherType,
    books: &Books,
) -> Result<Voucher, EngineError> {
    let (id, number) = (v.id, v.number.clone());
    for line in &mut v.ledger_lines {
        let ledger = line.ledger;
        for bill in &mut line.bills {
            if bill.kind == BillRefKind::New && bill.name.trim().is_empty() {
                let number = number.as_deref().ok_or_else(|| {
                    invalid(
                        "bill name",
                        "a new bill reference has no name and this voucher has no number to name it by; type a name",
                    )
                })?;
                bill.name = free_bill_name(books, ledger, id, &vt.name, number);
            }
        }
    }
    Ok(v)
}

/// A GSTIN recorded on a voucher must be one of the company's (round s110). A voucher of a
/// company with several GSTINs that records none is accepted here, as an import brings it: the
/// returns name it and refuse, and the entry screens and the command line ask for it.
fn check_registration_held(v: &Voucher, books: &Books) -> Result<(), EngineError> {
    if v.rare.gst_registration.is_none() {
        return Ok(());
    }
    registration_for(&books.company, v)
        .map(|_| ())
        .map_err(|e| invalid("GSTIN", e.to_string()))
}

/// The registration of an altered voucher: it may be recorded where none was, it is never lost,
/// and it does not change on a document whose number never changes, because the number is of that
/// registration's sequence.
fn check_registration_change(
    before: &Voucher,
    v: &Voucher,
    vt: &VoucherType,
    books: &Books,
    numbers: Option<&NumberIndex>,
) -> Result<(), EngineError> {
    check_registration_held(v, books)?;
    match (&before.rare.gst_registration, &v.rare.gst_registration) {
        (None, _) => Ok(()),
        (Some(held), None) => Err(invalid(
            "GSTIN",
            format!("this voucher records GSTIN {held}; an alteration cannot leave it out"),
        )),
        (Some(a), Some(b)) if a == b => Ok(()),
        (Some(held), Some(_)) if never_renumbered(vt, books) => Err(invalid(
            "GSTIN",
            format!(
                "'{}' vouchers keep their number, and this one is numbered for GSTIN {held}; \
                 cancel it and post a new one",
                vt.name
            ),
        )),
        (Some(_), Some(_)) => match v.number.as_deref() {
            Some(number) => check_unique(v, number, vt, books, numbers),
            None => Ok(()),
        },
    }
}

/// `number`, or `kind` and `number` ("Debit Note 1"), or that with a count behind it ("Debit Note 1
/// (2)"): the first that names no bill `ledger` has from its opening balance or from a voucher
/// other than `id`. An advance's name counts as taken too: a new bill of the same name would settle
/// against it without anyone saying so.
fn free_bill_name(
    books: &Books,
    ledger: LedgerId,
    id: VoucherId,
    kind: &str,
    number: &str,
) -> String {
    let mut taken: BTreeSet<&str> = books
        .masters
        .opening_bills
        .get(&ledger)
        .map_or_default(|o| o.bills.iter().map(|b| b.name.as_str()).collect());
    for v in books.vouchers.values() {
        if v.id == id || v.status == VoucherStatus::Cancelled {
            continue;
        }
        for line in v.ledger_lines.iter().filter(|l| l.ledger == ledger) {
            taken.extend(line.bills.iter().filter_map(|b| match b.kind {
                BillRefKind::New | BillRefKind::Advance => Some(b.name.as_str()),
                BillRefKind::Against | BillRefKind::OnAccount => None,
            }));
        }
    }
    if !taken.contains(number) {
        return number.to_owned();
    }
    let named = format!("{kind} {number}");
    if !taken.contains(named.as_str()) {
        return named;
    }
    let mut count = 2_u64;
    loop {
        let next = format!("{named} ({count})");
        if !taken.contains(next.as_str()) {
            return next;
        }
        count = count.saturating_add(1);
    }
}

/// The (ledger, bill name) pairs a voucher opens.
fn opened_bills(v: &Voucher) -> BTreeSet<BillKey> {
    let mut keys = BTreeSet::new();
    for line in &v.ledger_lines {
        for a in &line.bills {
            match a.kind {
                BillRefKind::New | BillRefKind::Advance => {
                    keys.insert((line.ledger, a.name.clone()));
                }
                BillRefKind::Against | BillRefKind::OnAccount => {}
            }
        }
    }
    keys
}

/// Whether `v` settles (`Against`) any of the bills in `keys`.
fn settles_any(v: &Voucher, keys: &BTreeSet<BillKey>) -> bool {
    v.ledger_lines.iter().any(|line| {
        line.bills.iter().any(|a| {
            let against = match a.kind {
                BillRefKind::Against => true,
                BillRefKind::New | BillRefKind::Advance | BillRefKind::OnAccount => false,
            };
            against && keys.contains(&(line.ledger, a.name.clone()))
        })
    })
}

/// The live vouchers, other than `changed`, that settle a bill `changed` or `after` opens.
fn dependents_of<'a>(
    books: &'a Books,
    changed: &Voucher,
    after: Option<&Voucher>,
) -> Vec<&'a Voucher> {
    let mut keys = opened_bills(changed);
    if let Some(a) = after {
        keys.extend(opened_bills(a));
    }
    if keys.is_empty() {
        return Vec::new();
    }
    books
        .vouchers
        .values()
        .filter(|w| w.id != changed.id && w.status != VoucherStatus::Cancelled)
        .filter(|w| settles_any(w, &keys))
        .collect()
}

/// A copy of `books` for bill checks only: `changed` is replaced by `after` (or removed when
/// `None`) and the vouchers in `omit` are removed. Postings and stock moves are not needed by
/// bill validation and are left empty.
fn hypothetical(
    books: &Books,
    changed: VoucherId,
    after: Option<&Voucher>,
    omit: &[VoucherId],
) -> Books {
    let mut vouchers = books.vouchers.clone();
    match after {
        Some(a) => {
            vouchers.insert(a.id, a.clone());
        }
        None => {
            vouchers.remove(&changed);
        }
    }
    for id in omit {
        vouchers.remove(id);
    }
    Books {
        company: books.company.clone(),
        masters: books.masters.clone(),
        vouchers,
        postings: Rows::new(),
        stock_moves: Rows::new(),
    }
}

/// Bill checks for an altered voucher `after` that replaces `before`.
///
/// [`validate_bill_refs`] leaves the checked voucher out of its projection, so a voucher that
/// opens a bill other vouchers settle cannot be checked against books that hold those vouchers
/// (their settlements would point at a bill the projection no longer has). Such a voucher is
/// checked against the books without its dependents; the dependents are then checked, in
/// [`recheck_settlements`], against the books with the alteration applied.
fn validate_altered_bills(
    books: &Books,
    before: &Voucher,
    after: &Voucher,
) -> Result<(), EngineError> {
    let dependents = dependents_of(books, before, Some(after));
    if dependents.is_empty() {
        return validate_bill_refs(after, books);
    }
    let ids: Vec<VoucherId> = dependents.iter().map(|w| w.id).collect();
    let without = hypothetical(books, after.id, None, &ids);
    validate_bill_refs(after, &without)
}

/// After `changed` is replaced by `after` (or removed, when `None`), every other voucher that
/// settles a bill `changed` opened must still be valid. Without this, altering, cancelling or
/// deleting an invoice would leave receipts pointing at a bill that is gone or too small.
fn recheck_settlements(
    books: &Books,
    changed: &Voucher,
    after: Option<&Voucher>,
) -> Result<(), EngineError> {
    let dependents = dependents_of(books, changed, after);
    if dependents.is_empty() {
        return Ok(());
    }
    let after_books = hypothetical(books, changed.id, after, &[]);
    for w in dependents {
        validate_bill_refs(w, &after_books).map_err(|e| {
            invalid(
                &format!("voucher {}", w.id.0),
                format!(
                    "this change would break voucher {} that settles the same bill ({e}); \
                     alter or cancel that voucher first",
                    w.id.0
                ),
            )
        })?;
    }
    Ok(())
}

/// The state of a cancelled voucher: number, series, date, party and narration stay; lines and
/// GST, and any amounts in a foreign currency, are removed (spec section 5: cancelled, number
/// kept, no amounts).
///
/// The store applies a `VoucherCancelled { before }` event by replacing the stored voucher with
/// this value.
pub fn cancelled_form(before: &Voucher) -> Voucher {
    let mut after = before.clone();
    after.status = VoucherStatus::Cancelled;
    after.ledger_lines = Vec::new().into();
    after.inventory_lines = Vec::new().into();
    after.gst = None;
    after.rare.forex = Vec::new().into();
    after
}

/// Posts a new voucher, with no period lock check. See the module note; prefer
/// [`post_voucher_with_lock`] whenever a lock date is known.
///
/// # Errors
/// As [`post_voucher_with_lock`], except [`EngineError::PeriodLocked`] is never returned.
pub fn post_voucher(v: Voucher, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    post_voucher_with_lock(v, books, None)
}

/// Posts a new voucher (spec section 5, invariants 1, 2, 6, 7 and 8). Returns one
/// [`Event::VoucherPosted`] carrying the voucher with its allocated number.
///
/// # Errors
/// - [`EngineError::PeriodLocked`] when the date is on or before `lock`.
/// - [`EngineError::Duplicate`] when the id or the number is already used.
/// - [`EngineError::Voucher`] for a model invariant (unbalanced, unknown ledger, ...).
/// - [`EngineError::Invalid`] for a voucher already marked cancelled, an inactive type, or a
///   missing, unexpected or malformed number.
/// - [`EngineError::NumberTooLong`] for a GST sales invoice number over 16 characters.
/// - Any error of bill reference validation ([`validate_bill_refs`]) or number allocation.
pub fn post_voucher_with_lock(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    post_voucher_with(v, books, lock, None)
}

/// [`post_voucher_with_lock`], with the numbers in use read from `numbers`, which must be built
/// from and kept current with `books` ([`NumberIndex`]). The outcome is the same.
///
/// # Errors
/// As [`post_voucher_with_lock`].
pub fn post_voucher_indexed(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
    numbers: &NumberIndex,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    post_voucher_with(v, books, lock, Some(numbers))
}

fn post_voucher_with(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    if books.vouchers.contains_key(&v.id) {
        return Err(EngineError::Duplicate {
            what: format!("voucher {}", v.id.0),
        });
    }
    check_dates(&[v.date], lock)?;
    match v.status {
        VoucherStatus::Cancelled => {
            return Err(invalid(
                "status",
                "a voucher is cancelled with cancel, not posted as cancelled",
            ));
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    validate_voucher(&v, &books.masters, &books.company)?;
    if let Outcome::Unsupported(u) = crate::forex_vouchers::check_voucher_forex(&v, books)? {
        return Ok(Outcome::Unsupported(u));
    }
    check_registration_held(&v, books)?;
    let vt = type_of(books, &v)?;
    if !vt.active {
        return Err(invalid(
            "voucher type",
            format!(
                "'{}' is not active; activate it or choose another type",
                vt.name
            ),
        ));
    }
    let v = name_default_bills(assign_number(v, vt, books, numbers)?, vt, books)?;
    validate_bill_refs(&v, books)?;
    Ok(Outcome::Value(vec![Event::VoucherPosted(v)]))
}

/// Alters a stored voucher, with no period lock check. See the module note; prefer
/// [`alter_voucher_with_lock`] whenever a lock date is known.
///
/// # Errors
/// As [`alter_voucher_with_lock`], except [`EngineError::PeriodLocked`] is never returned.
pub fn alter_voucher(v: Voucher, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    alter_voucher_with_lock(v, books, None)
}

/// A number or series change on an altered voucher.
fn check_renumbering(
    before: &Voucher,
    v: &Voucher,
    vt: &VoucherType,
    books: &Books,
    numbers: Option<&NumberIndex>,
) -> Result<(), EngineError> {
    if before.number == v.number && before.rare.series == v.rare.series {
        // Same number, but a new date can move the voucher into a numbering period (Monthly or
        // Yearly restart) that already uses it (spec section 5, invariant 7). A redate is allowed
        // for every type, sales-side included, when the number is still unique there.
        if before.date != v.date
            && let Some(number) = v.number.as_deref()
        {
            return check_unique(v, number, vt, books, numbers);
        }
        return Ok(());
    }
    if never_renumbered(vt, books) {
        return Err(invalid(
            "number",
            format!(
                "'{}' vouchers keep their number and series; cancel this voucher and post a new one",
                vt.name
            ),
        ));
    }
    if before.number.is_some() && v.number.is_none() {
        return Err(invalid(
            "number",
            "a numbered voucher cannot lose its number",
        ));
    }
    check_given_number(v, vt, books, false, numbers)
}

/// The status rules of an alteration: a cancelled voucher stays as it is, and cancelling goes
/// through [`cancel_voucher`].
fn check_alter_status(before: VoucherStatus, after: VoucherStatus) -> Result<(), EngineError> {
    match before {
        VoucherStatus::Cancelled => {
            return Err(invalid(
                "status",
                "a cancelled voucher cannot be altered; post a new voucher instead",
            ));
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    match after {
        VoucherStatus::Cancelled => Err(invalid(
            "status",
            "use cancel to cancel a voucher; an alteration keeps it live",
        )),
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => Ok(()),
    }
}

/// Alters a stored voucher (matched by `v.id`). Returns one [`Event::VoucherAltered`] holding the
/// stored voucher as `before` and `v` as `after`, or no events when nothing changed.
///
/// # Errors
/// - [`EngineError::NotFound`] when no voucher has this id.
/// - [`EngineError::PeriodLocked`] when the stored date or the new date is on or before `lock`.
/// - [`EngineError::Invalid`] when the voucher is cancelled, changes type, is being cancelled
///   through an alteration, or renumbers when it may not.
/// - The model, number and bill errors listed for [`post_voucher_with_lock`].
pub fn alter_voucher_with_lock(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    alter_voucher_with(v, books, lock, None)
}

/// [`alter_voucher_with_lock`], with the numbers in use read from `numbers`, which must be built
/// from and kept current with `books` ([`NumberIndex`]). The outcome is the same.
///
/// # Errors
/// As [`alter_voucher_with_lock`].
pub fn alter_voucher_indexed(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
    numbers: &NumberIndex,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    alter_voucher_with(v, books, lock, Some(numbers))
}

fn alter_voucher_with(
    v: Voucher,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let before = books.vouchers.get(&v.id).ok_or_else(|| not_found(v.id))?;
    check_dates(&[before.date, v.date], lock)?;
    check_alter_status(before.status, v.status)?;
    if before.type_id != v.type_id {
        return Err(invalid(
            "voucher type",
            "the type of a posted voucher cannot change; cancel it and post a new one",
        ));
    }
    validate_voucher(&v, &books.masters, &books.company)?;
    if let Outcome::Unsupported(u) = crate::forex_vouchers::check_voucher_forex(&v, books)? {
        return Ok(Outcome::Unsupported(u));
    }
    let vt = type_of(books, &v)?;
    check_registration_change(before, &v, vt, books, numbers)?;
    check_renumbering(before, &v, vt, books, numbers)?;
    // A bill added in the alteration (a cash sale made a credit sale) may come without a name.
    let v = name_default_bills(v, vt, books)?;
    validate_altered_bills(books, before, &v)?;
    recheck_settlements(books, before, Some(&v))?;
    if *before == v {
        return Ok(Outcome::Value(Vec::new()));
    }
    Ok(Outcome::Value(vec![Event::VoucherAltered {
        before: before.clone(),
        after: v,
    }]))
}

/// Cancels a voucher, with no period lock check. See the module note; prefer
/// [`cancel_voucher_with_lock`] whenever a lock date is known.
///
/// # Errors
/// As [`cancel_voucher_with_lock`], except [`EngineError::PeriodLocked`] is never returned.
pub fn cancel_voucher(id: VoucherId, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    cancel_voucher_with_lock(id, books, None)
}

/// Cancels a voucher: it keeps its number and loses its amounts (see [`cancelled_form`]).
/// Returns one [`Event::VoucherCancelled`] holding the stored voucher.
///
/// # Errors
/// - [`EngineError::NotFound`] when no voucher has this id.
/// - [`EngineError::PeriodLocked`] when its date is on or before `lock`.
/// - [`EngineError::Invalid`] when it is already cancelled, or when another voucher settles a bill
///   it opens.
/// - [`EngineError::Voucher`] when the cancelled form fails model validation.
pub fn cancel_voucher_with_lock(
    id: VoucherId,
    books: &Books,
    lock: Option<Date>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let before = books.vouchers.get(&id).ok_or_else(|| not_found(id))?;
    check_dates(&[before.date], lock)?;
    match before.status {
        VoucherStatus::Cancelled => {
            return Err(invalid("status", "the voucher is already cancelled"));
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    let after = cancelled_form(before);
    validate_voucher(&after, &books.masters, &books.company)?;
    recheck_settlements(books, before, Some(&after))?;
    Ok(Outcome::Value(vec![Event::VoucherCancelled {
        before: before.clone(),
    }]))
}

/// Deletes a voucher, with no period lock check. See the module note; prefer
/// [`delete_voucher_with_lock`] whenever a lock date is known.
///
/// # Errors
/// As [`delete_voucher_with_lock`], except [`EngineError::PeriodLocked`] is never returned.
pub fn delete_voucher(id: VoucherId, books: &Books) -> Result<Outcome<Vec<Event>>, EngineError> {
    delete_voucher_with_lock(id, books, None)
}

/// Deletes a voucher (spec section 5, invariants 7 and 8). Returns one [`Event::VoucherDeleted`]
/// holding the stored voucher.
///
/// # Errors
/// - [`EngineError::NotFound`] when no voucher has this id.
/// - [`EngineError::PeriodLocked`] when its date is on or before `lock`.
/// - [`EngineError::SalesSeriesNoDelete`] for sales-side vouchers and types that never renumber;
///   cancel them instead. A cancelled one is still not deletable: its number stays used.
/// - [`EngineError::Invalid`] when another voucher settles a bill it opens.
pub fn delete_voucher_with_lock(
    id: VoucherId,
    books: &Books,
    lock: Option<Date>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    delete_voucher_with(id, books, lock, &OnDelete::Close(&|_| None))
}

/// Deletes a voucher as [`delete_voucher_with_lock`] does, and also refuses (the voucher named)
/// when a voucher that would change number is held: `hold` answers why something outside the
/// books holds its number (an e-invoice record, a filed return, another voucher that names it),
/// or `None`. Nothing is changed when it refuses. Round s104: a deletion planned by the facade
/// asks the same questions an insertion does. Saved events are not planned again, so an old
/// deletion still replays as it was written.
///
/// # Errors
/// As [`delete_voucher_with_lock`].
pub fn delete_voucher_held(
    id: VoucherId,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    delete_voucher_with(id, books, lock, &OnDelete::Close(hold))
}

/// Deletes a voucher and leaves every other number as it is, as a type set to Retain Original
/// Voucher No. does (the deleted number stays unused). One [`Event::VoucherDeleted`]; the same
/// checks as [`delete_voucher_with_lock`] except the ones about vouchers that would change number.
///
/// # Errors
/// As [`delete_voucher_with_lock`].
pub fn delete_voucher_keeping_numbers(
    id: VoucherId,
    books: &Books,
    lock: Option<Date>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    delete_voucher_with(id, books, lock, &OnDelete::Keep)
}

/// What a deletion does about the numbers after the deleted voucher.
enum OnDelete<'a> {
    /// Close the gap when the type renumbers; `hold` says what holds a voucher's number.
    Close(&'a dyn Fn(&Voucher) -> Option<String>),
    /// Leave every other number as it is.
    Keep,
}

fn delete_voucher_with(
    id: VoucherId,
    books: &Books,
    lock: Option<Date>,
    on_delete: &OnDelete<'_>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    let before = books.vouchers.get(&id).ok_or_else(|| not_found(id))?;
    check_dates(&[before.date], lock)?;
    let vt = type_of(books, before)?;
    if never_renumbered(vt, books) {
        return Err(EngineError::SalesSeriesNoDelete);
    }
    recheck_settlements(books, before, None)?;
    let mut events = vec![Event::VoucherDeleted {
        before: before.clone(),
    }];
    let OnDelete::Close(hold) = on_delete else {
        return Ok(Outcome::Value(events));
    };
    // Renumber Vouchers closes the gap (round s37, [`crate::numbering::renumbered_on_delete`]);
    // a voucher it would renumber is held to the lock as an alteration is.
    match crate::numbering::renumbered_on_delete(before, vt, books)? {
        Ok(moved) => {
            for (was, now) in moved {
                if let Some(reason) = deletion_stopper(&was, lock, *hold) {
                    return Ok(Outcome::unsupported("deleting this voucher", reason));
                }
                events.push(Event::VoucherAltered {
                    before: was,
                    after: now,
                });
            }
        }
        Err(reason) => return Ok(Outcome::unsupported("deleting this voucher", reason)),
    }
    Ok(Outcome::Value(events))
}

/// What stops voucher `was` from being renumbered by a deletion, if anything: the period lock,
/// or something outside the books that holds its number.
fn deletion_stopper(
    was: &Voucher,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
) -> Option<String> {
    if check_dates(&[was.date], lock).is_err() {
        return Some(format!(
            "its type renumbers on deletion and voucher {} is in the locked period; unlock it \
             or set the type to Retain Original Voucher No.",
            was.number.as_deref().unwrap_or_default()
        ));
    }
    hold(was).map(|why| {
        format!(
            "its type renumbers on deletion and voucher {} {why}; delete it and keep the later \
             numbers as they are, or cancel it instead",
            named(was)
        )
    })
}

/// The voucher's number as a user reads it, for a refusal that names it.
fn named(v: &Voucher) -> String {
    v.number
        .as_deref()
        .map_or_else(|| format!("(id {})", v.id.0), |n| format!("'{n}'"))
}

/// What stops voucher `was` from being renumbered by an insertion, if anything: the period lock,
/// or something outside the books that holds its number (`hold`).
fn insertion_stopper(
    was: &Voucher,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
) -> Option<String> {
    if check_dates(&[was.date], lock).is_err() {
        return Some(format!(
            "its type renumbers on insertion and voucher {} is in the locked period; unlock it \
             or set the type to Retain Original Voucher No.",
            named(was)
        ));
    }
    hold(was).map(|why| {
        format!(
            "its type renumbers on insertion and voucher {} {why}; set the type to Retain \
             Original Voucher No. or add the voucher after the last one",
            named(was)
        )
    })
}

/// Inserts a new voucher `v` before the stored voucher `before` (round s102): the new voucher
/// takes the number `before` has and the later ones of the same type, series and numbering period
/// move up by one, when the type renumbers (`numbering::plan_insertion`); under Retain
/// Original Voucher No. it takes the next free number and no other number changes. One call, one
/// list of events: the moved vouchers' alterations, highest number first, then the posting.
///
/// `hold` is asked about each voucher that would move, lowest number first, and answers why
/// something outside the books holds its number (an e-invoice record, a filed return), or `None`.
/// The first voucher that stops the insertion is named in the refusal and nothing is changed.
///
/// A type that numbers by hand takes the insertion as an ordinary posting of the number `v`
/// brings.
///
/// # Errors
/// - [`EngineError::NotFound`] when `before` is not stored.
/// - [`EngineError::Invalid`] when `v` is not of the type, series and date of `before`, or brings
///   a number for an automatic type.
/// - The errors of [`post_voucher_with_lock`].
///
/// `Unsupported` (the voucher named) when a voucher that must move cannot: it is in the locked
/// period, `hold` stops it, its number is not written as the type writes it, or its type keeps
/// its numbers.
pub fn insert_voucher_with_lock(
    v: Voucher,
    before: VoucherId,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    insert_voucher_with(v, before, books, lock, hold, None)
}

/// [`insert_voucher_with_lock`], with the numbers in use read from `numbers`, which must be built
/// from and kept current with `books` ([`NumberIndex`]). The outcome is the same.
///
/// # Errors
/// As [`insert_voucher_with_lock`].
pub fn insert_voucher_indexed(
    v: Voucher,
    before: VoucherId,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
    numbers: &NumberIndex,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    insert_voucher_with(v, before, books, lock, hold, Some(numbers))
}

fn insert_voucher_with(
    v: Voucher,
    before: VoucherId,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    const WHAT: &str = "inserting a voucher";
    let at = books
        .vouchers
        .get(&before)
        .ok_or_else(|| not_found(before))?;
    if v.type_id != at.type_id || v.rare.series != at.rare.series || v.date > at.date {
        return Err(invalid(
            "voucher",
            "an inserted voucher has the type and series of the voucher it goes before and is \
             not dated after it",
        ));
    }
    check_dates(&[v.date], lock)?;
    let vt = type_of(books, &v)?;
    if sequence_of(&v, vt) != sequence_of(at, vt) {
        return Err(invalid(
            "GSTIN",
            "an inserted voucher is of the same GSTIN of the company as the voucher it goes before",
        ));
    }
    match vt.numbering.method {
        NumberingMethod::Automatic
        | NumberingMethod::AutomaticManualOverride
        | NumberingMethod::MultiUserAuto => {}
        NumberingMethod::Manual | NumberingMethod::None => {
            return post_voucher_with(v, books, lock, numbers);
        }
    }
    if v.number.is_some() {
        return Err(invalid(
            "number",
            "an inserted voucher takes the number the insertion gives it; leave the number out",
        ));
    }
    let renumbers =
        vt.renumber == Renumbering::Renumber && vt.numbering.method == NumberingMethod::Automatic;
    if renumbers && never_renumbered(vt, books) {
        return Ok(Outcome::unsupported(
            WHAT,
            format!(
                "'{}' vouchers keep their number, and voucher {} would have to move; set the \
                 type to Retain Original Voucher No. or add the voucher after the last one",
                vt.name,
                named(at)
            ),
        ));
    }
    let plan = match insertion_plan(&v, at, vt, books, lock, hold, numbers)? {
        Ok(plan) => plan,
        Err(reason) => return Ok(Outcome::unsupported(WHAT, reason)),
    };
    post_inserted(v, plan, books, lock, numbers)
}

/// The numbers an insertion of `v` before `at` gives, or why it cannot be done: a voucher that
/// would move is held, in the locked period, not written as the type writes it, or (when `v` is
/// dated before `at`) a voucher dated on or before `v` is numbered after it.
fn insertion_plan(
    v: &Voucher,
    at: &Voucher,
    vt: &VoucherType,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
    numbers: Option<&NumberIndex>,
) -> Result<Result<crate::numbering::InsertPlan, String>, EngineError> {
    if v.date < at.date {
        if !same_period(vt.numbering.restart, v.date, at.date, books)? {
            return Err(invalid(
                "date",
                "the new voucher and the voucher it goes before are in different numbering periods",
            ));
        }
        if let Some(other) = crate::numbering::numbered_out_of_order(at, v.date, vt, books)? {
            return Ok(Err(format!(
                "its type renumbers and voucher {} is dated on or before it but numbered after \
                 where it goes, so the numbers are not in date order; set the type to Retain \
                 Original Voucher No.",
                named(other)
            )));
        }
    }
    let plan = match crate::numbering::plan_insertion(at, vt, books, numbers)? {
        Ok(plan) => plan,
        Err(reason) => return Ok(Err(reason)),
    };
    for (was, _) in plan.moved.iter().rev() {
        if let Some(reason) = insertion_stopper(was, lock, hold) {
            return Ok(Err(reason));
        }
    }
    Ok(Ok(plan))
}

/// A refusal's reason up to its first semicolon: what stops the numbers moving, without the advice
/// that follows it (which is about inserting, not adding).
fn first_clause(reason: &str) -> String {
    reason
        .split_once("; ")
        .map_or(reason, |(first, _)| first)
        .to_owned()
}

/// Where a voucher added on its date goes (round s103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// It takes the next free number and no other number changes: its type keeps its numbers or
    /// numbers by hand, or no voucher of its sequence is dated after it.
    Next,
    /// It goes before this voucher: it takes the number the voucher has and the later ones move up.
    Before(VoucherId),
    /// It would go before a voucher, but a number that must move cannot; the reason names the
    /// voucher. The user may save it under the next free number.
    Held(String),
}

/// Where a new voucher `v` goes when it is added on its date (round s103), the numbers in use read
/// from `numbers`, which must be built from and kept current with `books` ([`NumberIndex`]).
///
/// The Day Book page: "Add" puts the voucher "to the last position of that voucher type for the
/// selected date and all the remaining vouchers of that particular type are renumbered"
/// (<https://help.tallysolutions.com/day-book-tally/>, read 2026-12-20). So under Renumber
/// Vouchers, with automatic numbering, the voucher takes the number after the last voucher of its
/// type, series and numbering period dated on or before its date, and the later ones move up
/// ([`Placement::Before`]). Under Retain, for a type whose numbers never move (sales side) and
/// when nothing is dated after it, it takes the next free number ([`Placement::Next`]): adding
/// is never refused because numbers cannot move. When they cannot, the placement is
/// [`Placement::Held`] and says why.
///
/// # Errors
/// [`EngineError`] when the type is missing or the numbering period cannot be worked out.
pub fn add_placement_indexed(
    v: &Voucher,
    books: &Books,
    lock: Option<Date>,
    hold: &dyn Fn(&Voucher) -> Option<String>,
    numbers: &NumberIndex,
) -> Result<Placement, EngineError> {
    let vt = type_of(books, v)?;
    let renumbers =
        vt.renumber == Renumbering::Renumber && vt.numbering.method == NumberingMethod::Automatic;
    if !renumbers || never_renumbered(vt, books) || v.number.is_some() {
        return Ok(Placement::Next);
    }
    let Some(later) = crate::numbering::first_after(v, vt, books)? else {
        return Ok(Placement::Next);
    };
    let at = books.vouchers.get(&later).ok_or_else(|| not_found(later))?;
    Ok(
        match insertion_plan(v, at, vt, books, lock, hold, Some(numbers))? {
            Ok(_) => Placement::Before(later),
            Err(reason) => Placement::Held(first_clause(&reason)),
        },
    )
}

/// Posts the inserted voucher `v` under the number `plan` gives it, checked against the books as
/// they will be once the moved vouchers have their new numbers; the moved vouchers' alterations
/// come first.
fn post_inserted(
    v: Voucher,
    plan: crate::numbering::InsertPlan,
    books: &Books,
    lock: Option<Date>,
    numbers: Option<&NumberIndex>,
) -> Result<Outcome<Vec<Event>>, EngineError> {
    const WHAT: &str = "inserting a voucher";
    let crate::numbering::InsertPlan { number, moved } = plan;
    let mut new = v;
    new.number = Some(number.into());
    let mut moved_books = books.clone();
    for (_, after) in &moved {
        moved_books.vouchers.insert(after.id, after.clone());
    }
    let (target, index) = if moved.is_empty() {
        (books, numbers)
    } else {
        (&moved_books, None)
    };
    let posted = match post_voucher_with(new, target, lock, index) {
        Ok(outcome) => outcome,
        Err(EngineError::Duplicate { what }) => {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("the new voucher repeats {what}; give its bills names of your own"),
            ));
        }
        Err(other) => return Err(other),
    };
    match posted {
        Outcome::Value(posting) => {
            let mut events: Vec<Event> = moved
                .into_iter()
                .map(|(was, now)| Event::VoucherAltered {
                    before: was,
                    after: now,
                })
                .collect();
            events.extend(posting);
            Ok(Outcome::Value(events))
        }
        Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
    }
}

/// The running figures of a voucher being entered (UX review F-23): the debit and credit totals
/// of the lines entered so far and how far apart they are. A screen shows these as they are and
/// adds nothing itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftTotals {
    /// Total of the debit lines.
    pub debit: ledgerly_core::Paise,
    /// Total of the credit lines.
    pub credit: ledgerly_core::Paise,
    /// The amount the sides are apart and the side that has more; `None` when they are equal.
    pub difference: Option<ledgerly_core::SignedAmount>,
}

/// The totals of `lines` (the lines of a draft voucher, complete or not), from the same sums
/// model validation checks for balance (spec section 5, invariant 1).
///
/// # Errors
/// [`EngineError::Voucher`] when a total overflows; never a wrapped figure.
pub fn draft_totals(lines: &[ledgerly_model::LedgerLine]) -> Result<DraftTotals, EngineError> {
    let totals = ledgerly_model::validate::LineTotals::of(lines)?;
    Ok(DraftTotals {
        debit: totals.debit,
        credit: totals.credit,
        difference: totals.difference()?,
    })
}
