//! A ledger line's bank details and its invoice-level input-credit choice, held together behind
//! one pointer, and no pointer while both are empty (round s65, memory at 1,000,000 vouchers).
//! Most lines have neither: held in line, the bank pointer and the one-byte choice took sixteen
//! bytes of every line (the choice padded the line from 48 bytes to 56), held here eight. A bank
//! line holds its details inside the same block it held them in before, so it takes no more room.
//!
//! The fields keep their own names and places in the stored form (the line writes and reads them
//! one by one, see `voucher.rs`), so nothing stored changes. Two sets are equal when their fields
//! are, so all-empty is one value however it was made.

use std::fmt;
use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};

use crate::voucher::BankAllocation;

/// Why a purchase line is marked "ineligible for input credit" on the invoice (round s91). It
/// decides the GSTR-3B row: blocked credit is reported in table 4(A) and reversed in 4(B)(1);
/// credit lost to the time limit or the place of supply is reported in 4(D)(2) only. A mark
/// without a reason reads as `Blocked`, as every mark did before the reason existed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItcMarkReason {
    /// Credit blocked by CGST Act s.17(5).
    Blocked,
    /// Credit not available because the s.16(4) time limit has passed.
    TimeLimit,
    /// Credit not available because the recipient of an intra-State supply is in another State.
    PlaceOfSupply,
}

/// The rarely used fields of a ledger line. Read them through [`LineRare`], which every line
/// holds as `rare`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LineRareFields {
    /// Bank instrument details on bank lines.
    pub bank: Option<BankAllocation>,
    /// Invoice-level "ineligible for input credit" for this line, as the user set it on the
    /// invoice. `None` means the master value applies. Only purchase lines use it.
    pub ineligible_itc: Option<bool>,
    /// Why the line is marked ineligible, when the user said (round s91). Read only while
    /// `ineligible_itc` is `Some(true)`; `None` means s.17(5), as before.
    pub ineligible_reason: Option<ItcMarkReason>,
}

impl LineRareFields {
    /// All fields empty.
    pub const EMPTY: LineRareFields = LineRareFields {
        bank: None,
        ineligible_itc: None,
        ineligible_reason: None,
    };

    /// Whether all fields are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bank.is_none() && self.ineligible_itc.is_none() && self.ineligible_reason.is_none()
    }
}

/// What every line without rare fields reads as.
static EMPTY: LineRareFields = LineRareFields::EMPTY;

/// A ledger line's rarely used fields behind one pointer, null while both are empty. Read a field
/// as `line.rare.bank`; setting one (`line.rare.bank = ...`) makes the pointer when there is none.
/// [`LineRare::bank_mut`] changes bank details already there without making one.
#[derive(Clone, Default)]
pub struct LineRare(Option<Box<LineRareFields>>);

impl LineRare {
    /// No rare fields, which holds no memory.
    #[must_use]
    pub const fn new() -> Self {
        LineRare(None)
    }

    /// The fields, empty ones included.
    #[must_use]
    pub fn fields(&self) -> &LineRareFields {
        self.0.as_deref().unwrap_or(&EMPTY)
    }

    /// The bank details, to change, when the line has them; makes no pointer when it has none.
    pub fn bank_mut(&mut self) -> Option<&mut BankAllocation> {
        self.0.as_deref_mut().and_then(|f| f.bank.as_mut())
    }

    /// Gives the memory back when both fields have been emptied.
    pub fn shrink(&mut self) {
        if self.0.as_deref().is_some_and(LineRareFields::is_empty) {
            self.0 = None;
        }
    }
}

impl From<LineRareFields> for LineRare {
    fn from(fields: LineRareFields) -> Self {
        if fields.is_empty() {
            LineRare(None)
        } else {
            LineRare(Some(Box::new(fields)))
        }
    }
}

impl Deref for LineRare {
    type Target = LineRareFields;
    fn deref(&self) -> &LineRareFields {
        self.fields()
    }
}

impl DerefMut for LineRare {
    fn deref_mut(&mut self) -> &mut LineRareFields {
        self.0.get_or_insert_with(Box::default)
    }
}

impl fmt::Debug for LineRare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fields().fmt(f)
    }
}

impl PartialEq for LineRare {
    fn eq(&self, other: &Self) -> bool {
        self.fields() == other.fields()
    }
}

impl Eq for LineRare {}
