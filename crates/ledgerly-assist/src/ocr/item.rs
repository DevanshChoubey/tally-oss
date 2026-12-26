//! An item row as read, and the value of one cell.

use ledgerly_core::{Decimal, Paise};

use super::layout::Segment;
use crate::proposal::DraftDiscount;

/// A value read from a cell, with the box it stood in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cell<T> {
    pub value: T,
    pub place: Place,
}

/// Where a value stood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Place {
    pub page: u32,
    pub bbox: [u32; 4],
    pub confidence: u16,
}

impl Place {
    pub(super) fn of(segment: &Segment) -> Place {
        Place {
            page: segment.page,
            bbox: segment.bbox,
            confidence: segment.confidence,
        }
    }

    /// The box around both.
    fn with(&self, other: &Place) -> Place {
        let [ax, ay, aw, ah] = self.bbox;
        let [bx, by, bw, bh] = other.bbox;
        let (x, y) = (ax.min(bx), ay.min(by));
        let right = ax.saturating_add(aw).max(bx.saturating_add(bw));
        let bottom = ay.saturating_add(ah).max(by.saturating_add(bh));
        Place {
            page: self.page,
            bbox: [x, y, right.saturating_sub(x), bottom.saturating_sub(y)],
            confidence: self.confidence.min(other.confidence),
        }
    }
}

/// One item row as read. A cell that is blank on the bill is `None` with no problem.
#[derive(Debug, Default)]
pub(super) struct ItemRow {
    pub name: Option<Cell<String>>,
    pub hsn: Option<Cell<String>>,
    pub quantity: Option<Cell<Decimal>>,
    pub unit: Option<Cell<String>>,
    pub rate: Option<Cell<Decimal>>,
    pub discount: Option<Cell<DraftDiscount>>,
    pub gst_rate: Option<Cell<Decimal>>,
    pub amount: Option<Cell<Paise>>,
    /// What could not be read, in words for the person.
    pub problems: Vec<String>,
    /// The row's text, for the report of a row that is not read.
    pub text: String,
}

impl ItemRow {
    /// Takes the description, or more words of it that stand apart on the same line: whether
    /// those are one description is not certain, so it waits for the person.
    pub(super) fn describe(&mut self, words: Cell<String>) {
        if self.name.is_none() {
            self.name = Some(words);
        } else {
            self.go_on_with(words);
            self.doubt_name();
        }
    }

    /// Adds a wrapped line of the description.
    pub(super) fn go_on_with(&mut self, words: Cell<String>) {
        self.text.push(' ');
        self.text.push_str(&words.value);
        match &mut self.name {
            Some(name) => {
                name.value.push(' ');
                name.value.push_str(&words.value);
                name.place = name.place.with(&words.place);
            }
            None => self.name = Some(words),
        }
    }

    /// Puts words that stood above the row's figures before its description, and asks for a look.
    pub(super) fn lead_with(&mut self, words: Cell<String>) {
        let rest = self.name.take();
        self.name = Some(words);
        if let Some(rest) = rest {
            self.go_on_with(rest);
        } else {
            self.problems.retain(|p| p != "no description");
        }
        self.doubt_name();
    }

    /// Sends the description to the person.
    pub(super) fn doubt_name(&mut self) {
        if let Some(name) = &mut self.name {
            name.place.confidence = crate::review::NEEDS_REVIEW_PERMILLE;
        }
    }

    /// Sends every value of the row to the person.
    pub(super) fn distrust(&mut self) {
        let low = crate::review::NEEDS_REVIEW_PERMILLE;
        let places = [
            self.name.as_mut().map(|c| &mut c.place),
            self.hsn.as_mut().map(|c| &mut c.place),
            self.quantity.as_mut().map(|c| &mut c.place),
            self.unit.as_mut().map(|c| &mut c.place),
            self.rate.as_mut().map(|c| &mut c.place),
            self.discount.as_mut().map(|c| &mut c.place),
            self.gst_rate.as_mut().map(|c| &mut c.place),
            self.amount.as_mut().map(|c| &mut c.place),
        ];
        for place in places.into_iter().flatten() {
            place.confidence = low;
        }
    }

    /// Compares quantity times rate, less the discount, with the amount printed. The product is
    /// never shown or stored: a row that differs by more than a rupee has a misread or misplaced
    /// figure, or a rate that includes tax, so the person looks at all of it.
    pub(super) fn check_product(&mut self) {
        let (Some(quantity), Some(rate), Some(amount)) = (&self.quantity, &self.rate, &self.amount)
        else {
            return;
        };
        let printed = Decimal::from(amount.value.get());
        let off = self.discount.as_ref().map(|d| d.value);
        let agrees = quantity
            .value
            .checked_mul(rate.value)
            .and_then(|v| v.checked_mul(Decimal::ONE_HUNDRED))
            .and_then(|gross| match off {
                None => Some(gross),
                Some(DraftDiscount::Percent(p)) => Decimal::ONE_HUNDRED
                    .checked_sub(p.0)
                    .and_then(|left| gross.checked_mul(left))
                    .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED)),
                Some(DraftDiscount::Amount(a)) => gross.checked_sub(Decimal::from(a.get())),
            })
            .and_then(|value| value.checked_sub(printed))
            .is_some_and(|gap| gap.abs() <= Decimal::ONE_HUNDRED);
        if !agrees {
            self.problems.push(
                "the quantity, rate and amount printed do not go together; check the row"
                    .to_owned(),
            );
            self.distrust();
        }
    }
}

pub(super) fn percent_off(value: Decimal) -> DraftDiscount {
    DraftDiscount::Percent(ledgerly_core::Rate(value))
}

pub(super) fn keep<T>(
    read: Result<T, String>,
    place: &Place,
    problems: &mut Vec<String>,
) -> Option<Cell<T>> {
    match read {
        Ok(value) => Some(Cell {
            value,
            place: place.clone(),
        }),
        Err(reason) => {
            problems.push(reason);
            None
        }
    }
}
