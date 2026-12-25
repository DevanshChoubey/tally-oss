//! The registers: the Sales and the Purchase Register (round s110), and those of the other vouchers
//! with ledger lines (round s111; the product has a page for the credit note, the memorandum and the
//! reversing journal register, <https://help.tallysolutions.com/memorandum-voucher-register/>, read
//! 2026-12-25, "a month-wise view of all recorded memorandum vouchers"): their title, the line under it, the
//! key hints, the lines drawn, and the month Enter opens.
//!
//! Source: <https://help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/>, read
//! 2026-12-21: "The report displays a month-wise view of sales transactions. Drill down from the
//! sales register to view the sales vouchers recorded for that month." The Purchase Register is
//! laid out the same way (ours: no page of its own was read). The figures are the engine's
//! (`ledgerly_reports::registers`); nothing here adds or changes one.

use crate::i18n::Tr;
use ledgerly_api::{ColumnSpec, ReportKind, ReportParams};
use ledgerly_core::{FinancialYear, Period};
use ledgerly_model::BaseVoucherKind;

use super::mock::Mock;
use super::{Notice, ViewCell, ViewReport};

/// Which register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RegisterLook {
    /// The Sales Register.
    Sales,
    /// The Purchase Register.
    Purchase,
    /// The Payment Register.
    Payment,
    /// The Receipt Register.
    Receipt,
    /// The Contra Register.
    Contra,
    /// The Journal Register.
    Journal,
    /// The Credit Note Register.
    CreditNote,
    /// The Debit Note Register.
    DebitNote,
    /// The Memorandum Register.
    Memorandum,
    /// The Reversing Journal Register.
    ReversingJournal,
}

/// The look of the register of `kind`; `None` for a kind without ledger lines, which no screen opens
/// a register of.
pub(super) fn mock_of(kind: BaseVoucherKind) -> Option<Mock> {
    match kind {
        BaseVoucherKind::Sales => Some(Mock::Register(RegisterLook::Sales)),
        BaseVoucherKind::Purchase => Some(Mock::Register(RegisterLook::Purchase)),
        BaseVoucherKind::Contra => Some(Mock::Register(RegisterLook::Contra)),
        BaseVoucherKind::Payment => Some(Mock::Register(RegisterLook::Payment)),
        BaseVoucherKind::Receipt => Some(Mock::Register(RegisterLook::Receipt)),
        BaseVoucherKind::Journal => Some(Mock::Register(RegisterLook::Journal)),
        BaseVoucherKind::CreditNote => Some(Mock::Register(RegisterLook::CreditNote)),
        BaseVoucherKind::DebitNote => Some(Mock::Register(RegisterLook::DebitNote)),
        BaseVoucherKind::Memorandum => Some(Mock::Register(RegisterLook::Memorandum)),
        BaseVoucherKind::ReversingJournal => Some(Mock::Register(RegisterLook::ReversingJournal)),
        BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => None,
    }
}

impl RegisterLook {
    /// The page title, the breadcrumb's last part and the key bar's name.
    pub(super) fn page_title(self) -> &'static str {
        match self {
            RegisterLook::Sales => "Sales register",
            RegisterLook::Purchase => "Purchase register",
            RegisterLook::Payment => "Register of payments",
            RegisterLook::Receipt => "Register of receipts",
            RegisterLook::Contra => "Register of contras",
            RegisterLook::Journal => "Register of journals",
            RegisterLook::CreditNote => "Register of credit notes",
            RegisterLook::DebitNote => "Register of debit notes",
            RegisterLook::Memorandum => "Register of memorandums",
            RegisterLook::ReversingJournal => "Register of reversing journals",
        }
    }

    /// The line under the title: the period and what the amounts are (an invoice's or a note's is
    /// its party's, any other voucher's its total: `ledgerly_reports::registers`).
    pub(super) fn subtitle(self, period: Period) -> String {
        let from = period.from();
        let start = format!(
            "{} {}",
            from.day(),
            crate::ui::format::month_abbrev_in(from.month(), &crate::i18n::current())
        );
        let key = match self {
            RegisterLook::Sales
            | RegisterLook::Purchase
            | RegisterLook::CreditNote
            | RegisterLook::DebitNote => "report.sub.register",
            RegisterLook::Payment
            | RegisterLook::Receipt
            | RegisterLook::Contra
            | RegisterLook::Journal => "s111.register.sub",
            RegisterLook::Memorandum | RegisterLook::ReversingJournal => "s111.register.sub_off",
        };
        crate::i18n::tf(
            key,
            &[
                ("start", &start),
                ("end", &crate::ui::format::date(period.to())),
            ],
        )
    }

    /// The key hints after the report's name, as (key, action).
    pub(super) fn keys() -> Vec<(&'static str, &'static str)> {
        vec![
            ("J / K", "Move"),
            ("Enter", "Open"),
            ("Esc", "Back"),
            ("Ctrl+E", "Export"),
            ("F2", "Period"),
        ]
    }
}

/// The lines drawn for a register: the engine's, with the amount headed as a debit so that it is
/// written without a side word (a voucher's total has none), and the months and the statuses in
/// the language `tr` of the screen. `None` for any other report. Runs on the worker: a register of
/// a year is too long to copy between two frames (round s111).
pub(super) fn lines(kind: &ReportKind, report: &ViewReport, tr: &Tr) -> Option<ViewReport> {
    if !matches!(kind, ReportKind::Register(_)) {
        return None;
    }
    let mut out = report.clone();
    for column in &mut out.columns {
        if column == "Amount" {
            "Amount Dr".clone_into(column);
        }
    }
    let status = report.columns.iter().position(|c| c == "Status");
    for row in &mut out.rows {
        if row.key.is_none()
            && let Some(month) = month_words(&row.label, tr)
        {
            row.label = month;
        }
        if let Some(ViewCell::Text(text)) = status.and_then(|at| row.cells.get_mut(at)) {
            *text = tr.lit(text);
        }
    }
    Some(out)
}

/// `label` ("Apr 2026", as the engine writes a month) in the language of the screen.
fn month_words(label: &str, tr: &Tr) -> Option<String> {
    let (month, year) = label.split_once(' ')?;
    let month = crate::ui::format::month_from_abbrev(month)?;
    let word = crate::ui::format::month_abbrev_in(month, tr);
    Some(format!("{word} {year}"))
}

/// What Enter opens on line `selected` of a register laid out by month: the same register's
/// vouchers of that month alone, as at its end. `None` when `base` is not such a register.
pub(super) fn month_params(
    base: &ReportParams,
    selected: usize,
) -> Option<Result<ReportParams, Notice>> {
    if !matches!(base.kind, ReportKind::Register(_)) || base.columns != ColumnSpec::Monthly {
        return None;
    }
    let months = FinancialYear::containing(base.period.from())
        .map_err(|e| Notice::Error(e.to_string()))
        .and_then(|fy| {
            ledgerly_api::month_periods(base.period, fy).map_err(|e| Notice::Error(e.to_string()))
        });
    Some(months.and_then(|months| {
        let month = months.get(selected).ok_or_else(|| {
            Notice::Error(crate::i18n::lit("This row is not a month of the register."))
        })?;
        Ok(ReportParams {
            period: *month,
            as_of: month.to(),
            columns: ColumnSpec::Single,
            ..base.clone()
        })
    }))
}
