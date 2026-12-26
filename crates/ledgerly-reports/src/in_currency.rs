//! A financial statement shown in a foreign currency (round s111).
//!
//! "If you need to share financial statements with the parent company, you can present them in the
//! currency they use": the user selects the currency, "if the exchange rate isn't specified, you
//! can enter it here", and "you can also observe the exchange rate in the report"
//! (<https://help.tallysolutions.com/view-reports-with-foreign-currency/>, read 2026-12-25). So the
//! one rate is the user's, asked for each time and printed under the report. No rate is taken from
//! the currency's own list: the page does not say which of its rates is shown first.
//!
//! The statement is worked out in the company's currency and each figure is then divided by the
//! rate, to the nearest unit the currency has, a half away from zero, as the currency FAQ's figures
//! are rounded ([`ledgerly_model::base_value`]). A total is converted by itself, not added up from
//! converted figures, so it can differ from them in the last place; the report says so.

use ledgerly_core::{CurrencyId, Decimal, DrCr, Outcome, Paise, Rate, SignedAmount};
use ledgerly_model::{Books, Currency};
use rust_decimal::RoundingStrategy;
use serde::{Deserialize, Serialize};

use crate::analysis::AnalysisKind;
use crate::{Cell, Report, ReportError, ReportKind, ReportParams};

/// The note that a drill leaves the currency.
pub const NOTE_DRILL: &str = "Reports opened from a row, and amounts named in these notes, are in \
     the company's currency.";

/// A statement that can be shown in a foreign currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CurrencyStatement {
    /// The Trial Balance.
    TrialBalance,
    /// The Balance Sheet.
    BalanceSheet,
    /// The Profit & Loss A/c.
    ProfitAndLoss,
}

impl CurrencyStatement {
    /// Every statement, in menu order.
    pub const ALL: [CurrencyStatement; 3] = [
        CurrencyStatement::TrialBalance,
        CurrencyStatement::BalanceSheet,
        CurrencyStatement::ProfitAndLoss,
    ];

    /// The report's title in a foreign currency.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            CurrencyStatement::TrialBalance => "Trial Balance in a Foreign Currency",
            CurrencyStatement::BalanceSheet => "Balance Sheet in a Foreign Currency",
            CurrencyStatement::ProfitAndLoss => "Profit & Loss A/c in a Foreign Currency",
        }
    }

    /// The statement in the company's currency.
    #[must_use]
    pub fn kind(self) -> ReportKind {
        match self {
            CurrencyStatement::TrialBalance => ReportKind::TrialBalance,
            CurrencyStatement::BalanceSheet => ReportKind::BalanceSheet,
            CurrencyStatement::ProfitAndLoss => ReportKind::ProfitAndLoss,
        }
    }
}

/// The statement of `params` in the company's currency, or `None` when `params` is another report.
#[must_use]
pub fn base_params(params: &ReportParams) -> Option<ReportParams> {
    let ReportKind::Analysis(AnalysisKind::InCurrency(statement, ..)) = &params.kind else {
        return None;
    };
    Some(ReportParams {
        kind: statement.kind(),
        ..params.clone()
    })
}

/// How figures are converted.
#[derive(Clone, Copy)]
struct Conversion {
    rate: Decimal,
    places: u32,
}

impl Conversion {
    /// `amount` in the currency, without a sign, and whether it is a nil there: a nil has neither
    /// a minus sign nor a side, however small the amount it was converted from.
    fn figure(self, amount: Paise) -> Result<(String, bool), ReportError> {
        let mut value = amount
            .to_rupees()
            .abs()
            .checked_div(self.rate)
            .ok_or_else(|| ReportError::Invalid {
                field: "rate of exchange".to_owned(),
                reason: "a figure is too large to convert at this rate".to_owned(),
            })?
            .round_dp_with_strategy(self.places, RoundingStrategy::MidpointAwayFromZero);
        value.rescale(self.places);
        Ok((value.to_string(), value.is_zero()))
    }

    fn sided(self, amount: SignedAmount) -> Result<String, ReportError> {
        let (figure, nil) = self.figure(amount.amount)?;
        Ok(match amount.side {
            DrCr::Dr | DrCr::Cr if nil => figure,
            DrCr::Dr => format!("{figure} Dr"),
            DrCr::Cr => format!("{figure} Cr"),
        })
    }

    fn plain(self, amount: Paise) -> Result<String, ReportError> {
        let (figure, nil) = self.figure(amount)?;
        Ok(if amount.is_negative() && !nil {
            format!("-{figure}")
        } else {
            figure
        })
    }

    /// `cell` with its amount converted; a provisional amount's reason goes to `notes`.
    fn cell(self, cell: &Cell, notes: &mut Vec<String>) -> Result<Cell, ReportError> {
        Ok(match cell {
            Cell::Amount(amount) => Cell::Text(self.sided(*amount)?),
            Cell::Signed(amount) => Cell::Text(self.plain(*amount)?),
            Cell::Provisional { amount, reason } => {
                if !notes.contains(reason) {
                    notes.push(reason.clone());
                }
                Cell::Text(self.sided(*amount)?)
            }
            Cell::Qty(_) | Cell::Text(_) | Cell::Date(_) | Cell::Empty | Cell::Unsupported(_) => {
                cell.clone()
            }
        })
    }
}

/// The note that names the currency and the rate.
fn rate_note(currency: &Currency, rate: Rate, places: u32) -> String {
    let unit = Decimal::new(1, places);
    format!(
        "Amounts are in {}, converted at {} for one. Each amount is converted by itself to the \
         nearest {unit}, so a total can differ from the sum of its rows.",
        currency.formal_name,
        rate.0.normalize()
    )
}

/// `base`, the statement `params` names worked out in the company's currency, in the currency and
/// at the rate `params` gives.
///
/// # Errors
/// [`ReportError::Invalid`] when `params` is another report or a figure is too large;
/// [`ReportError::NotFound`] for an unknown currency.
pub fn in_currency(
    books: &Books,
    params: &ReportParams,
    base: &Report,
) -> Result<Outcome<Report>, ReportError> {
    let ReportKind::Analysis(AnalysisKind::InCurrency(statement, id, rate)) = params.kind else {
        return Err(ReportError::Invalid {
            field: "kind".to_owned(),
            reason: "the report is not a statement in a foreign currency".to_owned(),
        });
    };
    let currency = currency_of(books, id)?;
    if rate.0 <= Decimal::ZERO {
        return Ok(Outcome::unsupported(
            "statement in a foreign currency",
            "the rate of exchange must be above zero",
        ));
    }
    let places = u32::from(currency.decimal_places);
    let conversion = Conversion {
        rate: rate.0,
        places,
    };
    let mut notes = vec![rate_note(currency, rate, places)];
    notes.extend(base.notes.iter().cloned());
    let mut convert = |cells: &[Cell]| -> Result<Vec<Cell>, ReportError> {
        cells
            .iter()
            .map(|cell| conversion.cell(cell, &mut notes))
            .collect()
    };
    let mut report = base.clone();
    for row in &mut report.rows {
        row.cells = convert(&row.cells)?;
    }
    report.totals = convert(&report.totals)?;
    notes.push(NOTE_DRILL.to_owned());
    Ok(Outcome::Value(Report {
        title: statement.title().to_owned(),
        params: params.clone(),
        notes,
        ..report
    }))
}

fn currency_of(books: &Books, id: CurrencyId) -> Result<&Currency, ReportError> {
    books
        .masters
        .currencies
        .get(&id)
        .ok_or_else(|| ReportError::NotFound {
            what: format!("currency {}", id.0),
        })
}
