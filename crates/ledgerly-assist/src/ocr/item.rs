//! An item row as read, and the value of one cell.

use ledgerly_core::{Decimal, Paise};

use super::layout::Segment;
use super::values::parse_hsn;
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
    /// Whether the value was given to its label by where it stands, not by standing in one text
    /// with it.
    pub by_place: bool,
}

impl Place {
    pub(super) fn of(segment: &Segment) -> Place {
        Place {
            page: segment.page,
            bbox: segment.bbox,
            confidence: segment.confidence,
            by_place: false,
        }
    }

    /// A value that stands apart from its label.
    pub(super) fn apart(segment: &Segment, label: &Segment) -> Place {
        Place {
            confidence: segment.confidence.min(label.confidence),
            by_place: true,
            ..Place::of(segment)
        }
    }

    /// Sends a value that only its place gives a meaning to the person.
    pub(super) fn settle(&mut self) {
        if self.by_place {
            self.confidence = crate::review::NEEDS_REVIEW_PERMILLE;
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
            by_place: self.by_place || other.by_place,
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
    /// The value under a bare `Amount` in a table that prints tax, until it is shown to be
    /// before tax.
    pub maybe_amount: Option<Cell<Paise>>,
    /// The tax printed in the row, head by head, and its value with tax: only compared.
    pub taxes: Vec<Paise>,
    pub with_tax: Option<Paise>,
    /// Whether quantity, rate and amount were all read and go together.
    pub agrees: bool,
    /// What could not be read, in words for the person.
    pub problems: Vec<String>,
    /// The row's text, for the report of a row that is not read.
    pub text: String,
}

impl ItemRow {
    /// Takes the description, or more words of it that stand apart on the same line: whether
    /// those are one description is not certain, so it waits for the person.
    pub(super) fn describe(&mut self, words: Cell<String>) {
        let bottom = |p: &Place| p.bbox[1].saturating_add(p.bbox[3] / 2);
        match &self.name {
            None => self.name = Some(words),
            // A line of its own under the one before.
            Some(name) if words.place.bbox[1] >= bottom(&name.place) => self.go_on_with(words),
            Some(_) => {
                self.go_on_with(words);
                self.doubt_name();
            }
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

    /// Sends to the person what only a column gives its meaning: the whole row, but for the
    /// quantity, rate, discount and amount when they go together and so bear each other out.
    pub(super) fn settle(&mut self) {
        if !self.agrees {
            self.distrust();
            return;
        }
        self.doubt_name();
        let places = [
            self.hsn.as_mut().map(|c| &mut c.place),
            self.unit.as_mut().map(|c| &mut c.place),
            self.gst_rate.as_mut().map(|c| &mut c.place),
        ];
        for place in places.into_iter().flatten() {
            place.confidence = crate::review::NEEDS_REVIEW_PERMILLE;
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

    /// Takes the value under a bare `Amount` when the row's own figures show that it is before tax:
    /// the tax printed is the rate on it (and not the part of it that a value with tax would hold),
    /// or it and the tax make the value with tax. Else the row says why it is left out.
    pub(super) fn settle_amount(&mut self) {
        let Some(cell) = self.maybe_amount.take() else {
            return;
        };
        let amount = Decimal::from(cell.value.get());
        let tax = self
            .taxes
            .iter()
            .try_fold(0_i64, |sum, t| sum.checked_add(t.get()))
            .filter(|t| *t > 0)
            .map(Decimal::from);
        let near =
            |a: Option<Decimal>, b: Decimal| a.is_some_and(|a| (a - b).abs() <= Decimal::TWO);
        let shown = tax.is_some_and(|tax| {
            let by_rate = self.gst_rate.as_ref().is_some_and(|rate| {
                let whole = amount.checked_mul(rate.value);
                let on_it = whole.and_then(|w| w.checked_div(Decimal::ONE_HUNDRED));
                let in_it = whole.and_then(|w| w.checked_div(Decimal::ONE_HUNDRED + rate.value));
                near(on_it, tax) && !near(in_it, tax)
            });
            let by_total = self
                .with_tax
                .is_some_and(|t| near(amount.checked_add(tax), Decimal::from(t.get())));
            by_rate || by_total
        });
        if shown {
            self.amount = Some(cell);
        } else {
            self.problems.push(
                "the table prints tax, and nothing says whether 'Amount' is before it".to_owned(),
            );
        }
    }

    /// Takes an HSN or SAC printed inside the description (`(HSN/SAC: 997331)`). The description
    /// stays as printed.
    pub(super) fn code_in_name(&mut self) {
        let (None, Some(name)) = (&self.hsn, &self.name) else {
            return;
        };
        let lower = name.value.to_lowercase();
        let after = ["sac", "hsn"].into_iter().find_map(|word| {
            lower
                .rfind(word)
                .and_then(|at| lower.get(at + word.len()..))
        });
        let code: String = after
            .unwrap_or_default()
            .trim_start_matches([' ', ':', '-', '.'])
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if let Ok(value) = parse_hsn(&code) {
            self.hsn = Some(Cell {
                value,
                place: name.place.clone(),
            });
        }
    }

    /// Compares quantity times rate, less the discount, with the amount printed. The product is
    /// never shown or stored: a row that differs by more than a rupee has a misread or misplaced
    /// figure, or a rate that includes tax, so the person looks at all of it.
    pub(super) fn check_product(&mut self, gap_explained: bool) {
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
        self.agrees = agrees;
        if !agrees {
            self.problems.push(
                "the quantity, rate and amount printed do not go together; check the row"
                    .to_owned(),
            );
            // Read by OCR, one of the three is misread and nothing says which.
            // A discount that was not read would explain the gap, so then all three are kept to look at.
            let unread = gap_explained && off.is_none();
            if amount.place.confidence == crate::review::NEEDS_REVIEW_PERMILLE && !unread {
                (self.quantity, self.rate, self.amount) = (None, None, None);
            }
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
