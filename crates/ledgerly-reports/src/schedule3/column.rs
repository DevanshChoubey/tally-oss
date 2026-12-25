//! One column of a Schedule III statement: the amounts of the books, the line each goes to or why
//! it has none, and the figure of a line.

use ledgerly_core::{Paise, SignedAmount};

use super::heads::Head;
use crate::{Cell, DrillKey, ReportError};

/// Why an amount has no line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Why {
    Unmapped,
    NoClass,
    ClassDisagrees,
    NoHead,
}

impl Why {
    pub(super) const ALL: [Why; 4] = [
        Why::Unmapped,
        Why::NoClass,
        Why::ClassDisagrees,
        Why::NoHead,
    ];

    /// The heading its amounts are listed under.
    pub(super) fn heading(self) -> &'static str {
        match self {
            Why::Unmapped => "Unmapped: no Schedule III head chosen",
            Why::NoClass => "Suppliers without an MSME entry on the date",
            Why::ClassDisagrees => "Suppliers whose MSME entry does not agree with the head chosen",
            Why::NoHead => "Differences in the books that no head takes",
        }
    }

    /// What the user does about them.
    pub(super) fn remedy(self) -> &'static str {
        match self {
            Why::Unmapped => {
                "Choose a head for each unmapped group, ledger or stock group under Schedule III heads. The statement is shown when every amount has one."
            }
            Why::NoClass => {
                "Trade payables are divided by each supplier's MSME entry. Add the missing entries under MSME suppliers, or choose one of the two lines for the supplier under Schedule III heads."
            }
            Why::ClassDisagrees => {
                "A supplier recorded as micro or small is among the others, or the other way round. Correct its MSME entry or its head."
            }
            Why::NoHead => {
                "Correct the opening balances until they agree, and record the forex adjustment, before the statement is prepared."
            }
        }
    }
}

/// An amount of the books and the line it goes to, debit positive.
#[derive(Debug, Clone)]
pub(super) struct Item {
    pub(super) name: String,
    pub(super) key: Option<DrillKey>,
    pub(super) amount: Paise,
    pub(super) to: Result<Head, Why>,
    pub(super) provisional: bool,
}

/// One column of a statement.
#[derive(Debug, Default)]
pub(super) struct Column {
    pub(super) items: Vec<Item>,
    /// Why stock, and what rests on it, is provisional.
    pub(super) provisional: Option<String>,
}

/// A figure, debit positive, and whether it rests on a provisional stock value.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Figure {
    pub(super) amount: Paise,
    pub(super) provisional: bool,
}

impl Figure {
    pub(super) fn plus(self, other: Figure) -> Result<Figure, ReportError> {
        Ok(Figure {
            amount: self.amount.checked_add(other.amount)?,
            provisional: self.provisional || other.provisional,
        })
    }
}

impl Column {
    /// The figure of the line `head`.
    pub(super) fn of(&self, head: Head) -> Result<Figure, ReportError> {
        self.sum(|h| h == head)
    }

    /// The figure of every line `wanted` takes.
    pub(super) fn sum(&self, wanted: impl Fn(Head) -> bool) -> Result<Figure, ReportError> {
        let mut total = Figure::default();
        for item in self.items.iter().filter(|i| i.to.is_ok_and(&wanted)) {
            total = total.plus(Figure {
                amount: item.amount,
                provisional: item.provisional,
            })?;
        }
        Ok(total)
    }

    /// The cell of `figure`, stated as a debit or as a credit.
    pub(super) fn cell(&self, figure: Figure, debit: bool) -> Result<Cell, ReportError> {
        Ok(match (&self.provisional, figure.provisional) {
            (Some(reason), true) => Cell::Provisional {
                amount: SignedAmount::from_signed(figure.amount)?,
                reason: reason.clone(),
            },
            (Some(_) | None, _) => Cell::Signed(if debit {
                figure.amount
            } else {
                figure.amount.checked_neg()?
            }),
        })
    }
}

/// The names and drills of the items `wanted` takes in any column, each once, in the order they
/// come.
pub(super) fn named(
    columns: &[Column],
    wanted: impl Fn(&Item) -> bool,
) -> Vec<(String, Option<DrillKey>)> {
    let mut out: Vec<(String, Option<DrillKey>)> = Vec::new();
    for item in columns.iter().flat_map(|c| &c.items).filter(|i| wanted(i)) {
        if !out.iter().any(|(n, k)| *n == item.name && *k == item.key) {
            out.push((item.name.clone(), item.key.clone()));
        }
    }
    out
}
