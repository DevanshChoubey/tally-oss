//! Reports (spec 6.2): pure functions `(&Books, &ReportParams) -> Result<Outcome<Report>, ReportError>`.
//! The shared report model (params, rows, cells, errors) is re-exported at the crate root.

pub mod analysis;
pub mod audit;
pub mod balance_sheet;
pub mod budget_columns;
pub mod budgets;
pub mod cash_bank_book;
pub mod cash_flow;
pub mod cash_flow_projection;
pub mod cheque_register;
pub mod columns;
pub mod cost_centres;
pub mod credit_limits;
pub mod drill;
pub mod export;
mod figures;
pub mod forex;
pub mod funds_flow;
mod hand_stock;
pub mod in_currency;
pub mod interest;
pub mod layouts;
pub mod ledger;
pub mod members;
mod model;
pub mod msme;
mod opening_stock;
pub mod outstanding;
pub mod params;
pub mod print_text;
pub mod profit_loss;
pub mod ratios;
pub mod register_layouts;
pub mod registers;
pub mod row_filter;
pub mod scenario;
pub mod schedule3;
mod stock_reason;
pub mod stock_summary;
pub mod trial_balance;
pub mod valuation_columns;
pub mod year_start;

pub use model::{
    AuditReportKind, Cell, ColumnHeader, ColumnSpec, Detail, DrillKey, ForexReport, Report,
    ReportError, ReportFilter, ReportKind, ReportParams, ReportRow, RowKind,
};

/// "group 7" for a ledger's group, "Primary" for a ledger with none (the root of the group tree).
pub(crate) fn group_text(group: Option<ledgerly_core::GroupId>) -> String {
    match group {
        Some(id) => format!("group {}", id.0),
        None => "Primary".to_owned(),
    }
}
