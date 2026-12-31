//! An item row as read, the value of one cell, and the reading of a row's cells.

use ledgerly_core::{Decimal, Paise};

use super::columns::{Column, Kind};
use super::layout::Segment;
use super::table::{Placed, Table, row_text};
use super::values::{parse_cell_amount, parse_hsn, parse_percent, parse_price, parse_quantity};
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
    pub apart: bool,
}

impl Place {
    pub(super) fn of(segment: &Segment) -> Place {
        Place {
            page: segment.page,
            bbox: segment.bbox,
            confidence: segment.confidence,
            apart: false,
        }
    }

    /// A value that stands apart from its label.
    pub(super) fn apart(segment: &Segment, label: &Segment) -> Place {
        Place {
            confidence: segment.confidence.min(label.confidence),
            apart: true,
            ..Place::of(segment)
        }
    }

    /// Sends a value that only its place gives a meaning to the person.
    pub(super) fn settle(&mut self) {
        if self.apart {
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
            apart: self.apart || other.apart,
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
    /// The discounts of the row's cells, until [`ItemRow::settle_discounts`] makes them one.
    pub discounts: Vec<Cell<DraftDiscount>>,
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
    /// How many cells of the row stand under a discount and are not a dash.
    pub discount_cells: usize,
    /// A rate printed with no decimal point, which may have been lost: kept only where the
    /// quantity and it make the amount.
    pub unpointed_rate: Option<String>,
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
        let pending = self.discounts.iter_mut().map(|c| &mut c.place);
        for place in places.into_iter().flatten().chain(pending) {
            place.confidence = low;
        }
    }

    /// Takes the row's discount from the discount cells. A draft holds one: of several columns it is
    /// the only one that is not nothing, or the per cent that an amount beside it restates.
    pub(super) fn settle_discounts(&mut self, columns: usize) {
        let mut found = std::mem::take(&mut self.discounts);
        if columns <= 1 {
            self.discount = found.pop();
            return;
        }
        // A discount cell not read is already said, and may be the discount that counts.
        if found.len() < self.discount_cells {
            return;
        }
        let nothing = |d: &Cell<DraftDiscount>| match d.value {
            DraftDiscount::Percent(p) => p.0.is_zero(),
            DraftDiscount::Amount(a) => a == Paise::ZERO,
        };
        let given: Vec<&Cell<DraftDiscount>> = found.iter().filter(|d| !nothing(d)).collect();
        self.discount = match given.as_slice() {
            [] => found.first().cloned(),
            [only] => Some((*only).clone()),
            [a, b] if self.restates(a.value, b.value) => Some((*a).clone()),
            [a, b] if self.restates(b.value, a.value) => Some((*b).clone()),
            _ => {
                self.problems.push(
                    "the row prints more than one discount and a draft holds one; none is taken"
                        .to_owned(),
                );
                None
            }
        };
    }

    /// Whether `amount` is the per cent `percent` of quantity times rate, to a rupee.
    fn restates(&self, percent: DraftDiscount, amount: DraftDiscount) -> bool {
        let (DraftDiscount::Percent(p), DraftDiscount::Amount(a)) = (percent, amount) else {
            return false;
        };
        self.gross()
            .and_then(|g| g.checked_mul(p.0))
            .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
            .and_then(|v| v.checked_sub(Decimal::from(a.get())))
            .is_some_and(|gap| gap.abs() <= Decimal::ONE_HUNDRED)
    }

    /// Quantity times rate, in paise.
    fn gross(&self) -> Option<Decimal> {
        let (quantity, rate) = (self.quantity.as_ref()?, self.rate.as_ref()?);
        quantity
            .value
            .checked_mul(rate.value)
            .and_then(|v| v.checked_mul(Decimal::ONE_HUNDRED))
    }

    /// Quantity times rate less the discount read, in paise.
    fn net_of_discount(&self) -> Option<Decimal> {
        let gross = self.gross()?;
        match self.discount.as_ref().map(|d| d.value) {
            None => Some(gross),
            Some(DraftDiscount::Percent(p)) => Decimal::ONE_HUNDRED
                .checked_sub(p.0)
                .and_then(|left| gross.checked_mul(left))
                .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED)),
            Some(DraftDiscount::Amount(a)) => gross.checked_sub(Decimal::from(a.get())),
        }
    }

    /// Whether quantity, rate and discount make this value, and the row's GST on it is too large
    /// for a value that holds the tax to pass for it.
    fn made_without_tax(&self, amount: Decimal) -> bool {
        let Some(rate) = self.gst_rate.as_ref().map(|r| r.value) else {
            return false;
        };
        let apart = rate.is_zero()
            || amount
                .checked_mul(rate)
                .and_then(|v| v.checked_div(Decimal::ONE_HUNDRED))
                .is_some_and(|tax| tax > Decimal::TWO * Decimal::ONE_HUNDRED);
        apart
            && self
                .net_of_discount()
                .and_then(|v| v.checked_sub(amount))
                .is_some_and(|gap| gap.abs() <= Decimal::ONE_HUNDRED)
    }

    /// Takes a value that may hold the tax (a bare `Amount` in a table that prints tax, a
    /// `Net Amount` beside a GST rate) when the row's own figures show that it is before tax:
    /// the tax printed is the rate on it (and not the part of it that a value with tax would hold),
    /// or it and the tax make the value with tax, or, where `by_product`, the quantity, rate and
    /// discount make it. Else the row says why it is left out.
    pub(super) fn settle_amount(&mut self, by_product: bool) {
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
        if shown || (by_product && self.made_without_tax(amount)) {
            self.amount = Some(cell);
        } else {
            let reason = if by_product {
                "the row's value may include tax: its quantity and rate do not show that it is \
                 before tax"
            } else {
                "the table prints tax, and nothing says whether 'Amount' is before it"
            };
            self.problems.push(reason.to_owned());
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

    /// Leaves out a rate printed with no point that the row's other figures do not bear out:
    /// `7039` may be 70.39.
    pub(super) fn settle_unpointed_rate(&mut self) {
        let Some(text) = self.unpointed_rate.take() else {
            return;
        };
        if !self.agrees {
            self.rate = None;
            self.problems.push(format!(
                "the rate '{text}' may have lost its decimal point, and quantity times rate does \
                 not show that it is right"
            ));
        }
    }

    /// Compares quantity times rate, less the discount, with the amount printed. The product is
    /// never shown or stored: a row that differs by more than a rupee has a misread or misplaced
    /// figure, or a rate that includes tax, so the person looks at all of it.
    pub(super) fn check_product(&mut self, gap_explained: bool) {
        let (Some(_), Some(_), Some(amount)) = (&self.quantity, &self.rate, &self.amount) else {
            return;
        };
        let printed = Decimal::from(amount.value.get());
        let off = self.discount.as_ref().map(|d| d.value);
        let agrees = self
            .net_of_discount()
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

/// An HSN or SAC in a cell of its own, which may be printed in groups (`3304 99 30`,
/// `3306.10.20`): a heading of four digits, then pairs. With points all three groups are needed,
/// so that no figure in rupees and paise passes for a code.
pub(super) fn parse_grouped_hsn(cell: &str) -> Result<String, String> {
    let whole = parse_hsn(cell);
    let spaced: Vec<&str> = cell.split_whitespace().collect();
    let pointed: Vec<&str> = cell.trim().split('.').collect();
    let sized = |groups: &[&str], least: usize| {
        (least..=3).contains(&groups.len())
            && groups.iter().enumerate().all(|(n, g)| {
                g.len() == if n == 0 { 4 } else { 2 } && g.chars().all(|c| c.is_ascii_digit())
            })
    };
    if whole.is_err() && sized(&spaced, 2) {
        return Ok(spaced.concat());
    }
    if whole.is_err() && sized(&pointed, 3) {
        return Ok(pointed.concat());
    }
    whole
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

impl Table<'_> {
    /// Whether a figure of the row stands under no one column. Words under no heading are said.
    fn astray(&self, cells: &[(usize, Placed)], item: &mut ItemRow) -> bool {
        let digit = |c: &Placed| c.segment.text.chars().any(|x| x.is_ascii_digit());
        let mut seen: Vec<usize> = Vec::new();
        let mut astray = false;
        for (_, cell) in cells {
            match cell.column {
                Some(i) if !seen.contains(&i) => seen.push(i),
                // Words of one description that stand apart are still its words.
                Some(i) if self.kind(Some(i)) == Some(Kind::Description) => {}
                // A unit printed under its quantity.
                Some(i) if self.kind(Some(i)) == Some(Kind::Quantity) && !digit(cell) => {}
                // Words under no heading put no figure in doubt.
                None if !digit(cell) => item.problems.push(format!(
                    "'{}' stands under no heading",
                    cell.segment.text.trim()
                )),
                _ => astray = true,
            }
        }
        astray
    }

    /// What the row as a whole cannot say.
    fn note_row(&self, cells: &[(usize, Placed)], item: &mut ItemRow, astray: bool) {
        let halved = cells.iter().any(|(_, c)| {
            self.kind(c.column) == Some(Kind::HeadRate)
                && c.segment.text.chars().any(|x| x.is_ascii_digit())
        });
        if halved && !self.has(Kind::GstRate) {
            item.problems.push(
                "the row prints its GST rate only as CGST and SGST halves, which are not added, \
                 so no rate is given"
                    .to_owned(),
            );
        }
        if astray {
            item.problems
                .push("a figure does not stand under one heading".to_owned());
            item.distrust();
        }
        if item.name.is_none() {
            item.problems.push("no description".to_owned());
        }
        let counts = |c: &&Column| c.kind == Kind::Unknown && c.unit.is_some();
        if !self.has(Kind::Quantity) && self.columns.iter().filter(counts).count() > 1 {
            item.problems.push(
                "two columns hold a quantity, and the bill does not say which the rate is for"
                    .to_owned(),
            );
        }
        if self.priced_with_tax() {
            item.problems.push(
                "the price and the amount include tax, so neither is the taxable value".to_owned(),
            );
        }
    }

    /// The column the rate is read from: the only one headed as a price, or of several the only
    /// one that says it is before tax.
    fn price_column(&self) -> Option<usize> {
        let columns = || self.columns.iter().enumerate();
        let priced = || columns().filter(|(_, c)| c.kind == Kind::Price);
        let rivals = columns().filter(|(_, c)| c.other_rate).count();
        let mut chosen: Vec<usize> = priced().map(|(i, _)| i).collect();
        if chosen.len() + rivals > 1 {
            chosen = priced()
                .filter(|(_, c)| c.before_tax)
                .map(|(i, _)| i)
                .collect();
        }
        match chosen.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    fn count(&self, f: impl Fn(Kind) -> bool) -> usize {
        self.columns.iter().filter(|c| f(c.kind)).count()
    }

    /// Leaves out the quantity, and the rate with it, where the table does not give one quantity.
    fn one_quantity(&self, item: &mut ItemRow) {
        let in_units = self
            .columns
            .iter()
            .any(|c| c.kind == Kind::Quantity && c.unit.is_some());
        let split = self.has(Kind::Part) || (self.has(Kind::PackSize) && in_units);
        let reason = if split {
            (item.rate, item.quantity, item.unit) = (None, None, None);
            "the quantity is split over cases, dozens or pieces, so neither it nor the rate is \
             taken"
        } else if self.count(|k| k == Kind::Quantity) > 1 {
            (item.quantity, item.unit) = (None, None);
            "two columns are headed as a quantity, so neither is taken"
        } else {
            return;
        };
        item.problems.push(reason.to_owned());
    }

    /// The cells of a row, with the groups of an HSN that came back apart put together.
    fn whole_codes(&self, cells: &[(usize, Placed)]) -> Vec<(usize, Placed)> {
        let mut out: Vec<(usize, Placed)> = Vec::new();
        for (i, cell) in cells {
            let code = self.kind(cell.column) == Some(Kind::Hsn);
            let group = |s: &str| s.chars().all(|c| c.is_ascii_digit() || c == ' ');
            let before = out.iter_mut().find(|(_, b)| {
                let level = (b.segment.y - cell.segment.y).abs() * 2 < b.segment.height;
                code && b.column == cell.column
                    && level
                    && group(&b.segment.text)
                    && group(&cell.segment.text)
            });
            if let Some((_, before)) = before {
                let mut pieces = before.segment.pieces.clone();
                pieces.extend(cell.segment.pieces.iter().cloned());
                before.segment = before.segment.part(&pieces);
            } else {
                let placed = Placed {
                    column: cell.column,
                    segment: cell.segment.clone(),
                    differs: cell.differs.clone(),
                };
                out.push((*i, placed));
            }
        }
        out
    }

    pub(super) fn item(&self, cells: &[(usize, Placed)]) -> ItemRow {
        let cells = &self.whole_codes(cells);
        let mut item = ItemRow {
            text: row_text(cells),
            ..ItemRow::default()
        };
        let digit = |c: &Placed| c.segment.text.chars().any(|x| x.is_ascii_digit());
        let astray = self.astray(cells, &mut item);
        let left = cells.iter().map(|(_, c)| c.segment.x0).min();
        let price = self.price_column();
        if price.is_none() && self.count(|k| k == Kind::Price) > 1 {
            item.problems.push(
                "two columns are headed as a rate, and neither alone says it is before tax"
                    .to_owned(),
            );
        }
        for (_, cell) in cells {
            let Some(column) = cell.column.and_then(|i| self.columns.get(i)) else {
                continue;
            };
            let twice = cells
                .iter()
                .filter(|(_, c)| {
                    c.column == cell.column && (column.kind != Kind::Quantity || digit(c))
                })
                .count()
                > 1;
            // When a figure stands under no one column, only what stands right under its own
            // heading is read, and the person looks at the row.
            let sure = column.heads(&cell.segment) && !twice;
            if astray && !sure && column.kind != Kind::Description {
                continue;
            }
            // A row number whose heading was not read stands left of the description.
            let number = cell.segment.text.trim().chars().all(|c| c.is_ascii_digit());
            if left == Some(cell.segment.x0) && twice && number && column.kind == Kind::Description
            {
                continue;
            }
            if column.kind == Kind::Price && cell.column != price {
                continue;
            }
            if let Some(other) = &cell.differs {
                item.problems.push(format!(
                    "'{}' and '{other}' were both read in one place; neither is taken",
                    cell.segment.text.trim()
                ));
                continue;
            }
            self.take(&mut item, column, &cell.segment);
            if let (Kind::Quantity, Some(unit), None) = (column.kind, &column.unit, &item.unit) {
                item.unit = Some(Cell {
                    value: unit.clone(),
                    place: Place::of(&cell.segment),
                });
            }
        }
        self.note_row(cells, &mut item, astray);
        self.one_quantity(&mut item);
        item.settle_discounts(self.count(is_discount));
        let by_product = self.may_hold_tax();
        item.settle_amount(by_product);
        item.code_in_name();
        // A discount not read, or a figure under a heading not known, may be why they differ.
        let explained = self.has(Kind::Discount)
            || self.has(Kind::DiscountPercent)
            || self.has(Kind::DiscountAmount)
            || cells
                .iter()
                .any(|(_, c)| digit(c) && self.kind(c.column) == Some(Kind::Unknown));
        item.check_product(explained);
        item.settle_unpointed_rate();
        item.settle();
        item
    }

    fn take(&self, item: &mut ItemRow, column: &Column, seg: &Segment) {
        let kind = column.kind;
        let place = Place::of(seg);
        let text = seg.text.trim();
        // A dash is how a bill prints an empty cell.
        if matches!(text, "-" | "--" | "\u{2013}" | "\u{2014}") && kind != Kind::Description {
            return;
        }
        match kind {
            Kind::Description => item.describe(Cell {
                value: text.to_owned(),
                place,
            }),
            Kind::Hsn => item.hsn = keep(parse_grouped_hsn(text), &place, &mut item.problems),
            Kind::Quantity if !text.chars().any(|c| c.is_ascii_digit()) => {
                take_bare_unit(item, text, place);
            }
            Kind::Quantity => {
                if let Some(read) = keep(parse_quantity(text), &place, &mut item.problems) {
                    let (number, unit) = read.value;
                    item.quantity = Some(Cell {
                        value: number,
                        place: place.clone(),
                    });
                    if let Some(unit) = unit {
                        item.unit = Some(Cell { value: unit, place });
                    }
                }
            }
            Kind::Unit => {
                let word = text.trim_end_matches('.');
                if word.chars().any(|c| c.is_ascii_digit()) {
                    item.problems.push(format!("'{text}' is not a unit"));
                } else {
                    item.unit = Some(Cell {
                        value: word.to_owned(),
                        place,
                    });
                }
            }
            Kind::Price => take_rate(item, seg, text, &place),
            Kind::DiscountPercent | Kind::DiscountAmount | Kind::Discount => {
                take_discount(item, kind, text, &place);
            }
            Kind::GstRate => take_gst(item, column.bare_tax, text, &place),
            Kind::Free => note_free(item, text),
            Kind::PricePer => {
                if !self.has(Kind::Price) {
                    item.problems.push(format!(
                        "the rate '{text}' is for a dozen or a case, and is not made a rate \
                         of one"
                    ));
                }
            }
            Kind::Amount | Kind::LineTotal if self.is_value(kind) && self.may_hold_tax() => {
                item.maybe_amount = keep(parse_cell_amount(text), &place, &mut item.problems);
            }
            Kind::Taxable | Kind::Amount | Kind::LineTotal if self.is_value(kind) => {
                item.amount = keep(parse_cell_amount(text), &place, &mut item.problems);
            }
            Kind::Amount if self.prints_tax() && !self.has(Kind::Taxable) => {
                item.maybe_amount = keep(parse_cell_amount(text), &place, &mut item.problems);
            }
            Kind::HeadTax(_) | Kind::StateTax => {
                item.taxes.extend(parse_cell_amount(text).ok());
            }
            Kind::LineTotal => item.with_tax = parse_cell_amount(text).ok(),
            Kind::Taxable
            | Kind::Amount
            | Kind::Serial
            | Kind::WithTax
            | Kind::HeadRate
            | Kind::TotalTax
            | Kind::Part
            | Kind::PackSize
            | Kind::Unknown => {}
        }
    }
}

/// The rate. One read from a picture with three figures or more and no point may have lost it.
fn take_rate(item: &mut ItemRow, seg: &Segment, text: &str, place: &Place) {
    let figures = text.chars().filter(char::is_ascii_digit).count();
    let picture = seg.confidence == crate::review::NEEDS_REVIEW_PERMILLE;
    if picture && figures >= 3 && !text.contains('.') {
        item.unpointed_rate = Some(text.to_owned());
    }
    item.rate = keep(parse_price(text), place, &mut item.problems);
}

/// A quantity's cell with no digit: its unit, printed apart from the number. Marks alone are no
/// unit but something not read.
fn take_bare_unit(item: &mut ItemRow, text: &str, place: Place) {
    if text.chars().any(char::is_alphanumeric) {
        item.unit = Some(Cell {
            value: text.trim_end_matches('.').to_owned(),
            place,
        });
    } else {
        item.problems.push(format!("'{text}' is not a quantity"));
    }
}

/// One discount cell. A draft holds one discount, chosen when the row is read.
fn take_discount(item: &mut ItemRow, kind: Kind, text: &str, place: &Place) {
    item.discount_cells += 1;
    let read = if kind == Kind::DiscountPercent {
        parse_percent(text, true).map(percent_off)
    } else if kind == Kind::DiscountAmount {
        parse_cell_amount(text).map(DraftDiscount::Amount)
    } else {
        bare_discount(text)
    };
    let read = keep(read, place, &mut item.problems);
    item.discounts.extend(read);
}

/// The whole GST rate. Under a bare `GST` a figure with no sign may be the tax in rupees.
fn take_gst(item: &mut ItemRow, bare: bool, text: &str, place: &Place) {
    let read = match parse_percent(text, !bare) {
        Err(_) if bare => match parse_percent(text, true) {
            Ok(rate) if rate.is_zero() => Ok(rate),
            Ok(_) | Err(_) => Err(format!("'{text}' under GST may be a rate or an amount")),
        },
        read => read,
    };
    item.gst_rate = keep(read, place, &mut item.problems);
}

fn note_free(item: &mut ItemRow, text: &str) {
    if !parse_quantity(text).is_ok_and(|(n, _)| n.is_zero()) {
        item.problems.push(format!(
            "'{text}' free is printed; the free quantity is not added"
        ));
    }
}

fn is_discount(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Discount | Kind::DiscountPercent | Kind::DiscountAmount
    )
}

/// A discount under a heading that says neither per cent nor amount: a cell with a per cent sign,
/// or nothing, which is nothing either way.
fn bare_discount(text: &str) -> Result<DraftDiscount, String> {
    if parse_cell_amount(text) == Ok(Paise::ZERO) {
        return Ok(DraftDiscount::Amount(Paise::ZERO));
    }
    parse_percent(text, false)
        .map(percent_off)
        .map_err(|_| format!("the discount '{text}' may be a percentage or an amount"))
}
