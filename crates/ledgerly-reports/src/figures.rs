//! Figures read back out of a computed Balance Sheet or Profit & Loss A/c (round s26), so the
//! analysis reports use exactly the numbers those statements show and refuse exactly when they
//! refuse.
//!
//! Every figure is debit-positive. A group's figure is its row (keyed [`DrillKey::Group`]); a group
//! the statement leaves out has no balance, so it reads as zero. A figure that comes from a
//! provisional cell keeps the reason.

use ledgerly_core::{DrCr, GroupId, Outcome, Paise, SignedAmount, Unsupported};
use ledgerly_model::{Books, ReservedGroup};

use crate::{Cell, DrillKey, Report, ReportError};

/// A debit-positive amount, with the reason when it is provisional.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fig {
    /// Debit-positive value.
    pub(crate) value: Paise,
    /// Why the value is provisional, if it is.
    pub(crate) provisional: Option<String>,
}

impl Fig {
    /// A final figure.
    pub(crate) fn of(value: Paise) -> Fig {
        Fig {
            value,
            provisional: None,
        }
    }

    /// `self + other`, provisional when either is.
    pub(crate) fn plus(&self, other: &Fig) -> Result<Fig, ReportError> {
        Ok(Fig {
            value: self.value.checked_add(other.value)?,
            provisional: joined(self.provisional.as_deref(), other.provisional.as_deref()),
        })
    }

    /// `self - other`, provisional when either is.
    pub(crate) fn minus(&self, other: &Fig) -> Result<Fig, ReportError> {
        Ok(Fig {
            value: self.value.checked_sub(other.value)?,
            provisional: joined(self.provisional.as_deref(), other.provisional.as_deref()),
        })
    }

    /// `-self`.
    pub(crate) fn negated(&self) -> Result<Fig, ReportError> {
        Ok(Fig {
            value: self.value.checked_neg()?,
            provisional: self.provisional.clone(),
        })
    }
}

/// Joins two provisional reasons.
pub(crate) fn joined(a: Option<&str>, b: Option<&str>) -> Option<String> {
    match (a, b) {
        (None, None) => None,
        (Some(x), None) | (None, Some(x)) => Some(x.to_owned()),
        (Some(x), Some(y)) if x == y => Some(x.to_owned()),
        (Some(x), Some(y)) => Some(format!("{x}; {y}")),
    }
}

/// A figure, or why it cannot be had.
pub(crate) type Got = Result<Fig, Unsupported>;

/// The debit and the credit total of a Debit and Credit pair of columns. A balance that cannot be
/// had makes both unknown: its side is not known either.
#[derive(Debug, Clone)]
pub(crate) struct Sides {
    dr: Got,
    cr: Got,
}

/// `a + b`, or the first refusal.
fn plus(a: &Got, b: &Got) -> Result<Got, ReportError> {
    Ok(match (a, b) {
        (Ok(x), Ok(y)) => Ok(x.plus(y)?),
        (Err(u), _) | (_, Err(u)) => Err(u.clone()),
    })
}

/// The cell of a figure standing on `side`, `amount` not negative.
fn on_side(got: &Got, side: DrCr) -> Cell {
    match got {
        Err(u) => Cell::Unsupported(u.clone()),
        Ok(fig) => {
            let amount = SignedAmount {
                amount: fig.value,
                side,
            };
            match &fig.provisional {
                None => Cell::Amount(amount),
                Some(reason) => Cell::Provisional {
                    amount,
                    reason: reason.clone(),
                },
            }
        }
    }
}

/// Whether there is nothing to show: a known, final zero.
pub(crate) fn is_nil(got: &Got) -> bool {
    matches!(got, Ok(fig) if fig.value.is_zero() && fig.provisional.is_none())
}

impl Sides {
    /// Nil on both sides.
    pub(crate) fn nil() -> Sides {
        Sides {
            dr: Ok(Fig::of(Paise::ZERO)),
            cr: Ok(Fig::of(Paise::ZERO)),
        }
    }

    /// Adds a debit-positive balance to the side it stands on.
    pub(crate) fn add(&mut self, balance: &Got) -> Result<(), ReportError> {
        match balance {
            Ok(fig) if fig.value.is_negative() => {
                self.cr = plus(&self.cr, &Ok(fig.negated()?))?;
            }
            Ok(_) => self.dr = plus(&self.dr, balance)?,
            Err(_) => {
                self.dr = plus(&self.dr, balance)?;
                self.cr = plus(&self.cr, balance)?;
            }
        }
        Ok(())
    }

    /// Adds each side of `other` to its own.
    pub(crate) fn merge(&mut self, other: &Sides) -> Result<(), ReportError> {
        self.dr = plus(&self.dr, &other.dr)?;
        self.cr = plus(&self.cr, &other.cr)?;
        Ok(())
    }

    /// The `[Debit, Credit]` cells of a row: a nil side is blank.
    pub(crate) fn cells(&self) -> Vec<Cell> {
        [(&self.dr, DrCr::Dr), (&self.cr, DrCr::Cr)]
            .into_iter()
            .map(|(got, side)| {
                if is_nil(got) {
                    Cell::Empty
                } else {
                    on_side(got, side)
                }
            })
            .collect()
    }

    /// The `[Debit, Credit]` cells of a total: a nil side is a zero.
    pub(crate) fn totals(&self) -> Vec<Cell> {
        vec![on_side(&self.dr, DrCr::Dr), on_side(&self.cr, DrCr::Cr)]
    }

    /// Whether the two sides are both known and differ.
    pub(crate) fn differ(&self) -> bool {
        matches!((&self.dr, &self.cr), (Ok(dr), Ok(cr)) if dr.value != cr.value)
    }
}

/// The `[Debit, Credit]` cells of one debit-positive balance.
pub(crate) fn balance_cells(balance: &Got) -> Result<Vec<Cell>, ReportError> {
    let mut sides = Sides::nil();
    sides.add(balance)?;
    Ok(sides.cells())
}

/// The figure a cell holds; `None` for an empty or text cell.
fn cell_fig(cell: &Cell) -> Result<Option<Fig>, ReportError> {
    Ok(match cell {
        Cell::Amount(a) => Some(Fig::of(a.to_signed()?)),
        // A signed profit: positive is a profit, which stands on the credit side.
        Cell::Signed(p) => Some(Fig::of(p.checked_neg()?)),
        Cell::Provisional { amount, reason } => Some(Fig {
            value: amount.to_signed()?,
            provisional: Some(reason.clone()),
        }),
        Cell::Qty(_) | Cell::Text(_) | Cell::Date(_) | Cell::Empty | Cell::Unsupported(_) => None,
    })
}

/// The first figure among a row's cells, or the row's unsupported cell.
pub(crate) fn row_fig(cells: &[Cell]) -> Result<Got, ReportError> {
    for cell in cells {
        if let Cell::Unsupported(u) = cell {
            return Ok(Err(u.clone()));
        }
        if let Some(fig) = cell_fig(cell)? {
            return Ok(Ok(fig));
        }
    }
    Ok(Ok(Fig::of(Paise::ZERO)))
}

/// A computed statement, or why it is not there.
pub(crate) struct Statement<'a> {
    report: Result<&'a Report, Unsupported>,
}

impl<'a> Statement<'a> {
    /// Wraps an engine outcome.
    pub(crate) fn new(outcome: &'a Outcome<Report>) -> Self {
        Statement {
            report: match outcome {
                Outcome::Value(r) => Ok(r),
                Outcome::Unsupported(u) => Err(u.clone()),
            },
        }
    }

    /// The figure of group `id`, zero when the statement does not list it.
    pub(crate) fn group(&self, id: Option<GroupId>) -> Result<Got, ReportError> {
        let report = match &self.report {
            Ok(r) => r,
            Err(u) => return Ok(Err(u.clone())),
        };
        let Some(id) = id else {
            return Ok(Ok(Fig::of(Paise::ZERO)));
        };
        match report
            .rows
            .iter()
            .find(|r| r.key == Some(DrillKey::Group(id)))
        {
            Some(row) => row_fig(&row.cells),
            None => Ok(Ok(Fig::of(Paise::ZERO))),
        }
    }

    /// The figure of the first row labelled `label`, zero when there is none.
    pub(crate) fn labelled(&self, label: &str) -> Result<Got, ReportError> {
        let report = match &self.report {
            Ok(r) => r,
            Err(u) => return Ok(Err(u.clone())),
        };
        match report.rows.iter().find(|r| r.label == label) {
            Some(row) => row_fig(&row.cells),
            None => Ok(Ok(Fig::of(Paise::ZERO))),
        }
    }
}

/// The id of the reserved group `which`, if the chart has it.
pub(crate) fn reserved(books: &Books, which: ReservedGroup) -> Option<GroupId> {
    books
        .masters
        .groups
        .values()
        .find(|g| g.reserved == Some(which))
        .map(|g| g.id)
}
