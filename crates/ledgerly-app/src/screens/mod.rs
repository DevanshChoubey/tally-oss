//! Screens, one module per card.

pub mod ai_gate;
pub mod ai_settings;
pub mod ask;
mod ask_ai;
pub mod assist;
pub mod audit;
pub mod backup;
pub mod bank;
pub mod batch_expiry;
pub mod batch_line;
pub mod bills_pending;
pub mod bom;
pub mod budgets;
pub mod ca;
pub mod cheques;
pub mod cmp08;
pub mod cost_classes;
pub(crate) mod create_on_top;
pub mod credit_limits;
pub mod currencies;
pub mod einvoice;
pub mod einvoice_export;
pub mod entry_print;
pub(crate) mod entry_status;
pub mod gate;
pub mod godown_spread;
pub mod group_company;
pub mod gst;
pub mod gstin_choice;
pub mod home;
pub mod import;
pub mod in_currency;
pub mod interest;
pub mod item_invoice;
pub mod kept_import;
pub mod keymap_map;
pub mod lan;
pub mod masters;
pub mod msme_bank_rates;
pub mod msme_suppliers;
pub(crate) mod number_box;
pub mod order_outstanding;
pub(crate) mod paid_from;
pub mod party_docs;
pub mod payroll;
pub mod physical_stock;
pub mod price_levels;
pub mod price_list;
pub mod print_job;
pub mod print_preview;
pub mod purchase_bill;
mod purchase_bill_ai;
mod purchase_bill_answers;
mod purchase_bill_cloud;
mod purchase_bill_photo;
pub mod quick_entry;
mod quick_entry_ai;
pub mod report_view;
pub mod review;
pub mod rule42;
pub(crate) mod save_gate;
pub mod scenarios;
pub mod schedule3_heads;
pub mod security;
pub mod setup;
pub(crate) mod source_tags;
pub mod start;
pub(crate) mod stock_alter;
pub mod stock_journal;
pub mod stock_note;
pub mod tds;
pub mod unpaid_bills;
pub mod voucher_entry;
pub mod voucher_sheet;
pub mod voucher_type_pick;
pub mod wire;

/// Why the signed-in user may not write a GST working to a file, if so: the text is made on the
/// screen from the figures shown, so the screen asks what the engine's own exports ask.
fn export_refusal(api: &ledgerly_api::Api) -> Option<String> {
    api.allow_report(
        ledgerly_api::security::ReportFacility::GstReports,
        ledgerly_api::security::Action::Print,
    )
    .err()
    .map(|e| e.to_string())
}
