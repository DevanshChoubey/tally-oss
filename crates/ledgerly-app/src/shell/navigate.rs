//! Opening screens from the report menu and from command palette picks (card C5).
//!
//! The palette hands the host an opaque [`PaletteTarget`]; this module turns it into a screen:
//!
//! | Target | Opens |
//! |---|---|
//! | `Report("trial-balance")` and the other menu keys | a worker-mode [`ReportViewScreen`] |
//! | `Master("ledger:N")` | the ledger's vouchers report (`ReportKind::LedgerVouchers`) |
//! | `Voucher("voucher:N")` | the read-only [`VoucherViewScreen`] |
//! | `Report("home")` | the home screen of the open company ([`super::gateway::GatewayScreen`]) |
//! | `Report("gst-returns")` | the GST screen for the company's one GST registration |
//! | `Report("import-tally")` | the import screen (its palette row reads "Import from another app") |
//! | `Report("import-file")` | the import screen scrolled to the import from an XML file (Alt+O; its palette row reads "Import masters or vouchers from a file") |
//! | `Report("bank-reconciliation")` | the bank reconciliation of the company's one bank ledger (a stated reason when there are none or several) |
//! | `Report("bank:N")` | the bank reconciliation of bank ledger N |
//! | `Report("masters")` | the masters screen, showing ledgers |
//! | `Report("review")`, `"keys"`, `"ai-settings"`, `"setup"` | the Review queue, Keyboard map, AI and privacy and Company setup screens |
//! | `Report("ask")`, `"quick-entry"`, `"purchase-bill"` | Ask your books, Plain-words entry and the bill photo: each says, for the company's AI tier, why it cannot run in this build and offers the reports or voucher forms instead ([`crate::screens::ai_gate`]) |
//! | `Setting(name)` | nothing: there is no settings screen yet, so it says so |
//! | `Command`, `AiIntent` | nothing: the host handles them ([`NavError::NotNavigation`]) |
//!
//! A report screen made here runs its report on the API worker (`ReportSource::worker`); the UI
//! thread never waits for it. This module computes no figure.
//!
//! # The period a report opens with
//!
//! The company's financial year, from its start to the date of the last voucher in it (or the
//! whole year when it has no voucher). The Trial Balance page of Tally says the report "will be
//! generated as on the date of the last voucher entry"
//! (<https://help.tallysolutions.com/tally-prime/accounting-financial-reports/trial-balance-tally/>,
//! read 2026-11-21). The same page is the source for the detail level: "By default, a group-wise
//! view of the Trial Balance appears", so the reports open condensed (a group or ledger drill
//! opens detailed, as `ledgerly-reports` drills do). That page covers the Trial Balance only; the
//! same default is applied to every report here and is `pending` for the others. The user changes
//! the period with F2 and the detail with Alt+F1.
//!
//! The day book opens on one day: the date of the last voucher in the year (or the year's last
//! day when it has none). The Tally help page "Viewing Day Book" (read 2026-11-23,
//! <https://help.tallysolutions.com/article/Tally.ERP9/Reports/Display_Registers_Ledgers/Display_Day_Book.htm>):
//! the Day Book is displayed for the current date, "as on the last date of voucher entry".
//!
//! The bank reconciliation opens on the financial-year period above. The GST screen does not: it
//! opens on one calendar month, which is the return period (decision 7 of the UI parity report,
//! monthly). The rule is [`gst_return_period`]:
//!
//! * when today (the India date from [`today`]) is in the company's financial year, the calendar
//!   month of today;
//! * otherwise the calendar month of the last voucher dated in the year;
//! * when the year has no voucher, the first calendar month of the year.
//!
//! The GST portal's returns page (<https://www.gst.gov.in/help/returns>, read 2026-11-22) names
//! the normal return as "Monthly/Quarterly Return by Normal Taxpayer under QRMP Scheme": monthly
//! is the default and quarterly is the QRMP option. The GST screen opens the month; once the worker
//! reads the company's filing frequency (`Api::gst_filing`), a quarterly filer's return is the
//! quarter the month falls in ([`gst_quarter`], round s39).
//! `ledgerly-gst` accepts one calendar month or one calendar quarter (`check_period`), so a monthly
//! period is a valid input to the engine.

use ledgerly_api::{AnalysisKind, CurrencyStatement};
use ledgerly_api::{AuditReportKind, ForexReport, ReportKind, ReportParams};
use ledgerly_core::{
    CurrencyId, Date, FinancialYear, GroupId, LedgerId, Outcome, Period, PeriodError, Rate,
    VoucherId,
};
use ledgerly_model::{BaseVoucherKind, Books};
use thiserror::Error;

use crate::keymap::{Action, Keymap};
use crate::palette::{PaletteEntry, PaletteTarget, RunCommand, command_entries};
use crate::screens::ai_settings::AiSettingsScreen;
use crate::screens::ask::AskScreen;
use crate::screens::backup::BackupScreen;
use crate::screens::bank::details::missing_words;
use crate::screens::bank::{BankChoice, BankChooserScreen, BankScreen};
use crate::screens::gst::{GstScreen, GstTab};
use crate::screens::import::ImportScreen;
use crate::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use crate::screens::keymap_map::KeymapScreen;
use crate::screens::masters::MastersScreen;
use crate::screens::physical_stock::PhysicalStockScreen;
use crate::screens::purchase_bill::PurchaseBillScreen;
use crate::screens::quick_entry::QuickEntryScreen;
use crate::screens::report_view::{ReportSource, ReportViewScreen, VoucherViewScreen};
use crate::screens::review::ReviewScreen;
use crate::screens::setup::SetupScreen;
use crate::screens::stock_journal::StockJournalScreen;
use crate::screens::stock_note::{NoteKind, StockNoteScreen};
use crate::screens::voucher_entry::VoucherEntryScreen;
use crate::screens::voucher_type_pick::{PickFor, VoucherTypePickScreen};
use crate::ui::icon::Icon;
use crate::{AppCtx, Screen};
use ledgerly_api::AiFeature;

/// Why a pick or a menu entry did not open a screen.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NavError {
    /// No company's books are loaded, so a report period cannot be chosen.
    #[error("no company is open, or its books are not loaded yet, so the report cannot open")]
    NoCompany,
    /// The screen shows the open company's data and no company is open. Opening it would leave a
    /// page that waits for books that never come.
    #[error("{0} needs a company. Create or open one first.")]
    NoCompanyOpen(&'static str),
    /// The palette key is not one this module wrote.
    #[error("\"{0}\" is not something the palette can open")]
    BadKey(String),
    /// What was asked for has no screen yet.
    #[error("not supported yet: {what} ({reason})")]
    Unsupported {
        /// What is not supported.
        what: String,
        /// Why.
        reason: String,
    },
    /// The voucher is not in the loaded books.
    #[error("voucher {0} is not in the books")]
    VoucherNotFound(u64),
    /// The company's financial year does not make a valid period.
    #[error("the company's financial year is not a valid period: {0}")]
    Period(#[from] PeriodError),
    /// A command, an assistant request or a fill of the query box: the host or the palette
    /// handles it, it is not a screen.
    #[error("this choice is a command, an assistant request or a fill, not a screen")]
    NotNavigation,
    /// The report screen could not be set up.
    #[error("the report screen could not be set up")]
    Setup,
}

// ---- keys ------------------------------------------------------------------------------------

/// The palette key of a ledger.
#[must_use]
pub fn ledger_key(id: LedgerId) -> String {
    format!("ledger:{}", id.0)
}

/// The palette key of a voucher.
#[must_use]
pub fn voucher_key(id: VoucherId) -> String {
    format!("voucher:{}", id.0)
}

/// The palette key of a group summary.
#[must_use]
pub fn group_key(id: GroupId) -> String {
    format!("group:{}", id.0)
}

/// The palette key of an analysis report.
fn analysis_key(kind: &AnalysisKind) -> String {
    let plain = match kind {
        AnalysisKind::RatioAnalysis => "ratio-analysis",
        AnalysisKind::CashFlow => "cash-flow",
        AnalysisKind::CashFlowSummary => "cash-flow-summary",
        AnalysisKind::CashFlowProjection { cash, overdue } => match (cash, overdue) {
            (false, false) => CASH_PROJECTION_KEY,
            (true, false) => "cash-flow-projection-cash",
            (false, true) => "cash-flow-projection-overdue",
            (true, true) => CASH_PROJECTION_ALL_KEY,
        },
        AnalysisKind::FundsFlow => "funds-flow",
        AnalysisKind::FundsFlowSummary => "funds-flow-summary",
        AnalysisKind::MsmeDues => "msme-dues",
        AnalysisKind::MsmeYearEnd => "msme-year-end",
        AnalysisKind::MsmeInterest => "msme-interest",
        AnalysisKind::MsmePaidLater => "msme-paid-later",
        AnalysisKind::CreditLimits => "parties-over-limit",
        AnalysisKind::Interest => INTEREST_REPORT_KEY,
        AnalysisKind::LedgerInterest(id) => return format!("interest-of:{}", id.0),
        AnalysisKind::InCurrency(statement, currency, rate) => {
            let name = match statement {
                CurrencyStatement::TrialBalance => "trial-balance",
                CurrencyStatement::BalanceSheet => "balance-sheet",
                CurrencyStatement::ProfitAndLoss => "profit-and-loss",
            };
            return format!("in-currency:{name}:{}:{}", currency.0, rate.0);
        }
        AnalysisKind::Schedule3BalanceSheet => SCHEDULE3_SHEET_KEY,
        AnalysisKind::Schedule3ProfitAndLoss => SCHEDULE3_PROFIT_KEY,
        AnalysisKind::CashBankBook => "cash-bank-book",
        AnalysisKind::BudgetVariance(name) => return format!("budget:{name}"),
        AnalysisKind::TrialBalanceBudget(name) => return format!("budget-tb:{name}"),
        AnalysisKind::GroupSummaryBudget(group, name) => {
            return format!("budget-group:{}:{name}", group.0);
        }
    };
    plain.to_owned()
}

/// The palette key of a report, or `None` for a report this module does not open by key yet.
#[must_use]
pub fn report_key(kind: &ReportKind) -> Option<String> {
    let plain = |name: &str| Some(name.to_owned());
    match kind {
        ReportKind::TrialBalance => plain("trial-balance"),
        ReportKind::BalanceSheet => plain("balance-sheet"),
        ReportKind::ProfitAndLoss => plain("profit-and-loss"),
        ReportKind::GroupSummary(group) | ReportKind::GroupLedgers(group) => {
            Some(group_key(*group))
        }
        ReportKind::LedgerVouchers(ledger) => Some(ledger_key(*ledger)),
        ReportKind::DayBook => plain("day-book"),
        ReportKind::Forex(ForexReport::Unadjusted) => plain("forex-gain-loss"),
        ReportKind::Forex(ForexReport::Outstanding { receivable }) => {
            if *receivable {
                plain("forex-receivables")
            } else {
                plain("forex-payables")
            }
        }
        ReportKind::Forex(ForexReport::Ledger(ledger)) => {
            Some(format!("forex-ledger:{}", ledger.0))
        }
        ReportKind::Forex(ForexReport::LedgerVouchers(ledger)) => {
            Some(format!("forex-vouchers:{}", ledger.0))
        }
        // The registers with a screen (rounds s110, s111); no screen opens another kind's.
        ReportKind::Register(BaseVoucherKind::Sales) => plain("sales-register"),
        ReportKind::Register(BaseVoucherKind::Purchase) => plain("purchase-register"),
        ReportKind::Register(BaseVoucherKind::Contra) => plain("contra-register"),
        ReportKind::Register(BaseVoucherKind::Payment) => plain("payment-register"),
        ReportKind::Register(BaseVoucherKind::Receipt) => plain("receipt-register"),
        ReportKind::Register(BaseVoucherKind::Journal) => plain("journal-register"),
        ReportKind::Register(BaseVoucherKind::CreditNote) => plain("credit-note-register"),
        ReportKind::Register(BaseVoucherKind::DebitNote) => plain("debit-note-register"),
        ReportKind::Register(BaseVoucherKind::Memorandum) => plain("memorandum-register"),
        ReportKind::Register(BaseVoucherKind::ReversingJournal) => {
            plain("reversing-journal-register")
        }
        ReportKind::Register(
            BaseVoucherKind::ReceiptNote
            | BaseVoucherKind::DeliveryNote
            | BaseVoucherKind::RejectionIn
            | BaseVoucherKind::RejectionOut
            | BaseVoucherKind::StockJournal
            | BaseVoucherKind::PhysicalStock
            | BaseVoucherKind::SalesOrder
            | BaseVoucherKind::PurchaseOrder,
        ) => None,
        ReportKind::Outstanding { receivable } => {
            if *receivable {
                plain("receivables")
            } else {
                plain("payables")
            }
        }
        ReportKind::StockSummary => plain("stock-summary"),
        ReportKind::GodownSummary => plain("godown-summary"),
        ReportKind::BatchSummary => plain("batch-summary"),
        ReportKind::CostCategorySummary => plain("cost-category-summary"),
        ReportKind::CostCentreBreakup(centre) => Some(format!("cost-centre:{}", centre.0)),
        ReportKind::CostLedgerBreakup(ledger) => Some(format!("cost-ledger:{}", ledger.0)),
        ReportKind::ChequeRegister => plain("cheque-register"),
        ReportKind::Analysis(analysis) => Some(analysis_key(analysis)),
        ReportKind::Audit(audit) => match audit {
            AuditReportKind::IntegrityCertificate => plain("integrity-certificate"),
            AuditReportKind::ObjectHistory
            | AuditReportKind::EditLog
            | AuditReportKind::DeletedAltered
            | AuditReportKind::BackDated
            | AuditReportKind::EditsAfterLock => None,
        },
    }
}

/// The report of round s111 a key names.
fn s111_report(key: &str) -> Option<ReportKind> {
    match key {
        "contra-register" => Some(ReportKind::Register(BaseVoucherKind::Contra)),
        "payment-register" => Some(ReportKind::Register(BaseVoucherKind::Payment)),
        "receipt-register" => Some(ReportKind::Register(BaseVoucherKind::Receipt)),
        "journal-register" => Some(ReportKind::Register(BaseVoucherKind::Journal)),
        "credit-note-register" => Some(ReportKind::Register(BaseVoucherKind::CreditNote)),
        "debit-note-register" => Some(ReportKind::Register(BaseVoucherKind::DebitNote)),
        "memorandum-register" => Some(ReportKind::Register(BaseVoucherKind::Memorandum)),
        "reversing-journal-register" => {
            Some(ReportKind::Register(BaseVoucherKind::ReversingJournal))
        }
        "cash-bank-book" => Some(ReportKind::Analysis(AnalysisKind::CashBankBook)),
        INTEREST_REPORT_KEY => Some(ReportKind::Analysis(AnalysisKind::Interest)),
        CASH_PROJECTION_KEY => Some(projection(false, false)),
        "cash-flow-projection-cash" => Some(projection(true, false)),
        "cash-flow-projection-overdue" => Some(projection(false, true)),
        CASH_PROJECTION_ALL_KEY => Some(projection(true, true)),
        SCHEDULE3_SHEET_KEY => Some(ReportKind::Analysis(AnalysisKind::Schedule3BalanceSheet)),
        SCHEDULE3_PROFIT_KEY => Some(ReportKind::Analysis(AnalysisKind::Schedule3ProfitAndLoss)),
        other => s111_report_of(other),
    }
}

/// The report of round s111 a key with a part of its own names: a statement in a foreign currency,
/// or one ledger's interest.
fn s111_report_of(key: &str) -> Option<ReportKind> {
    if let Some(id) = key.strip_prefix("interest-of:") {
        let id = LedgerId(id.parse().ok()?);
        return Some(ReportKind::Analysis(AnalysisKind::LedgerInterest(id)));
    }
    let mut parts = key.strip_prefix("in-currency:")?.splitn(3, ':');
    let statement = match parts.next()? {
        "trial-balance" => CurrencyStatement::TrialBalance,
        "balance-sheet" => CurrencyStatement::BalanceSheet,
        "profit-and-loss" => CurrencyStatement::ProfitAndLoss,
        _ => return None,
    };
    let currency = CurrencyId(parts.next()?.parse().ok()?);
    let rate = Rate(parts.next()?.parse().ok()?);
    let kind = AnalysisKind::InCurrency(statement, currency, rate);
    Some(ReportKind::Analysis(kind))
}

/// The report a [`report_key`] names.
#[must_use]
pub fn report_from_key(key: &str) -> Option<ReportKind> {
    match key {
        "trial-balance" => Some(ReportKind::TrialBalance),
        "balance-sheet" => Some(ReportKind::BalanceSheet),
        "profit-and-loss" => Some(ReportKind::ProfitAndLoss),
        "day-book" => Some(ReportKind::DayBook),
        "sales-register" => Some(ReportKind::Register(BaseVoucherKind::Sales)),
        "purchase-register" => Some(ReportKind::Register(BaseVoucherKind::Purchase)),
        "receivables" => Some(ReportKind::Outstanding { receivable: true }),
        "payables" => Some(ReportKind::Outstanding { receivable: false }),
        "stock-summary" => Some(ReportKind::StockSummary),
        "godown-summary" => Some(ReportKind::GodownSummary),
        "batch-summary" => Some(ReportKind::BatchSummary),
        "cost-category-summary" => Some(ReportKind::CostCategorySummary),
        "cheque-register" => Some(ReportKind::ChequeRegister),
        "ratio-analysis" => Some(ReportKind::Analysis(AnalysisKind::RatioAnalysis)),
        "cash-flow" => Some(ReportKind::Analysis(AnalysisKind::CashFlow)),
        "cash-flow-summary" => Some(ReportKind::Analysis(AnalysisKind::CashFlowSummary)),
        "funds-flow" => Some(ReportKind::Analysis(AnalysisKind::FundsFlow)),
        "funds-flow-summary" => Some(ReportKind::Analysis(AnalysisKind::FundsFlowSummary)),
        "msme-dues" => Some(ReportKind::Analysis(AnalysisKind::MsmeDues)),
        "msme-year-end" => Some(ReportKind::Analysis(AnalysisKind::MsmeYearEnd)),
        "msme-interest" => Some(ReportKind::Analysis(AnalysisKind::MsmeInterest)),
        "msme-paid-later" => Some(ReportKind::Analysis(AnalysisKind::MsmePaidLater)),
        "parties-over-limit" => Some(ReportKind::Analysis(AnalysisKind::CreditLimits)),
        "forex-gain-loss" => Some(ReportKind::Forex(ForexReport::Unadjusted)),
        "forex-receivables" => Some(ReportKind::Forex(ForexReport::Outstanding {
            receivable: true,
        })),
        "forex-payables" => Some(ReportKind::Forex(ForexReport::Outstanding {
            receivable: false,
        })),
        "integrity-certificate" => Some(ReportKind::Audit(AuditReportKind::IntegrityCertificate)),
        other => {
            if let Some(kind) = s111_report(other) {
                Some(kind)
            } else if let Some(name) = other.strip_prefix("budget-tb:").filter(|n| !n.is_empty()) {
                Some(ReportKind::Analysis(AnalysisKind::TrialBalanceBudget(
                    name.to_owned(),
                )))
            } else if let Some((id, name)) = other
                .strip_prefix("budget-group:")
                .and_then(|rest| rest.split_once(':'))
                .filter(|(_, name)| !name.is_empty())
            {
                id.parse().ok().map(|id| {
                    ReportKind::Analysis(AnalysisKind::GroupSummaryBudget(
                        GroupId(id),
                        name.to_owned(),
                    ))
                })
            } else if let Some(name) = other.strip_prefix("budget:").filter(|n| !n.is_empty()) {
                Some(ReportKind::Analysis(AnalysisKind::BudgetVariance(
                    name.to_owned(),
                )))
            } else if let Some(id) = parse_id(other, "group:") {
                Some(ReportKind::GroupLedgers(GroupId(id)))
            } else if let Some(id) = parse_id(other, "cost-centre:") {
                Some(ReportKind::CostCentreBreakup(ledgerly_core::CostCentreId(
                    id,
                )))
            } else if let Some(id) = parse_id(other, "forex-ledger:") {
                Some(ReportKind::Forex(ForexReport::Ledger(LedgerId(id))))
            } else if let Some(id) = parse_id(other, "forex-vouchers:") {
                Some(ReportKind::Forex(ForexReport::LedgerVouchers(LedgerId(id))))
            } else if let Some(id) = parse_id(other, "cost-ledger:") {
                Some(ReportKind::CostLedgerBreakup(LedgerId(id)))
            } else {
                parse_id(other, "ledger:").map(|id| ReportKind::LedgerVouchers(LedgerId(id)))
            }
        }
    }
}

/// The Cash Flow Projection with the choices of its Basis of Values.
fn projection(cash: bool, overdue: bool) -> ReportKind {
    let kind = AnalysisKind::CashFlowProjection { cash, overdue };
    ReportKind::Analysis(kind)
}

/// The number after `prefix` in `key`, if `key` is exactly `prefix` and digits.
fn parse_id(key: &str, prefix: &str) -> Option<u64> {
    key.strip_prefix(prefix)?.parse().ok()
}

// ---- the report menu -------------------------------------------------------------------------

/// The reports of the report menu, in menu order, with the title each shows.
#[must_use]
pub fn report_menu() -> Vec<(&'static str, ReportKind)> {
    vec![
        ("Trial Balance", ReportKind::TrialBalance),
        ("Balance Sheet", ReportKind::BalanceSheet),
        ("Profit and Loss", ReportKind::ProfitAndLoss),
        ("Day Book", ReportKind::DayBook),
        (
            "Sales Register",
            ReportKind::Register(BaseVoucherKind::Sales),
        ),
        (
            "Purchase Register",
            ReportKind::Register(BaseVoucherKind::Purchase),
        ),
        ("Stock Summary", ReportKind::StockSummary),
        ("Godown Summary", ReportKind::GodownSummary),
        ("Batch Summary", ReportKind::BatchSummary),
        ("Cost Category Summary", ReportKind::CostCategorySummary),
        ("Cheque Register", ReportKind::ChequeRegister),
        (
            "Ratio Analysis",
            ReportKind::Analysis(AnalysisKind::RatioAnalysis),
        ),
        ("Cash Flow", ReportKind::Analysis(AnalysisKind::CashFlow)),
        ("Funds Flow", ReportKind::Analysis(AnalysisKind::FundsFlow)),
        (
            "Unadjusted Forex Gain/Loss",
            ReportKind::Forex(ForexReport::Unadjusted),
        ),
        (
            "Bills Receivable",
            ReportKind::Outstanding { receivable: true },
        ),
        (
            "Bills Payable",
            ReportKind::Outstanding { receivable: false },
        ),
        (
            "MSME Supplier Dues",
            ReportKind::Analysis(AnalysisKind::MsmeDues),
        ),
        (
            "MSME Year-end Disallowance",
            ReportKind::Analysis(AnalysisKind::MsmeYearEnd),
        ),
        (
            "Parties Over Credit Limit",
            ReportKind::Analysis(AnalysisKind::CreditLimits),
        ),
        (
            "Receivables in a Foreign Currency",
            ReportKind::Forex(ForexReport::Outstanding { receivable: true }),
        ),
        (
            "Payables in a Foreign Currency",
            ReportKind::Forex(ForexReport::Outstanding { receivable: false }),
        ),
        (
            "Integrity Certificate",
            ReportKind::Audit(AuditReportKind::IntegrityCertificate),
        ),
    ]
}

/// The palette key that opens the ledger form with `name` filled in. The name is kept as typed.
#[must_use]
pub fn new_ledger_key(name: &str) -> String {
    format!("new-ledger:{name}")
}

/// The name a [`new_ledger_key`] carries, or `None` for any other key.
#[must_use]
pub fn new_ledger_name(key: &str) -> Option<&str> {
    key.strip_prefix("new-ledger:")
}

/// One palette row per report menu entry. A report that has no key is left out (none of the menu
/// reports is such a one).
#[must_use]
pub fn menu_entries() -> Vec<PaletteEntry> {
    report_menu()
        .into_iter()
        .filter_map(|(title, kind)| {
            let key = report_key(&kind)?;
            Some(
                PaletteEntry::new(PaletteTarget::Report(key), in_sentence_case(title))
                    .with_aliases(short_names(&kind).iter().copied()),
            )
        })
        .collect()
}

/// A report's title as its page, its breadcrumb and the sidebar write it ("Trial balance", not
/// "Trial Balance"), so one report has one name on every screen (UX review F-22).
#[must_use]
pub fn in_sentence_case(title: &str) -> String {
    let words = title.split(' ').enumerate().map(|(at, word)| {
        let name = word.chars().skip(1).any(char::is_lowercase);
        if at > 0 && name {
            word.to_lowercase()
        } else {
            word.to_owned()
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// The short names a report is commonly written as, which find it in the palette (UX review
/// F-16, "TB for Trial balance").
fn short_names(kind: &ReportKind) -> &'static [&'static str] {
    if *kind == ReportKind::TrialBalance {
        &["TB"]
    } else if *kind == ReportKind::BalanceSheet {
        &["BS"]
    } else if *kind == ReportKind::ProfitAndLoss {
        &["P&L", "PL"]
    } else {
        &[]
    }
}

/// The rows the host feeds the palette: every keymap command (with the commands that are not
/// keymap actions after the four voucher ones), then the report menu. Ledgers,
/// vouchers and settings come from the API search ([`crate::palette::PaletteSearch`]).
#[must_use]
pub fn host_entries(keymap: &Keymap) -> Vec<PaletteEntry> {
    let mut entries = command_entries(keymap);
    // The mock lists these straight after the four voucher commands (`PAL_CMDS`).
    let at = entries.len().min(crate::palette::LEAD_COMMAND_COUNT);
    entries.splice(
        at..at,
        RunCommand::ALL
            .into_iter()
            .filter(|command| {
                crate::release::has(ledgerly_api::AiFeature::BillReading)
                    || *command != RunCommand::ReadBillPhoto
            })
            .map(RunCommand::entry),
    );
    entries.extend(menu_entries());
    entries
}

// ---- the other screens -----------------------------------------------------------------------

/// The palette key of the home screen.
pub const HOME_KEY: &str = "home";
/// The palette key of the GST screen.
pub const GST_KEY: &str = "gst-returns";
/// The palette key of the e-Invoice report screen (S23).
pub const EINVOICE_KEY: &str = "einvoice";
/// The palette key of the TDS and TCS screen (S25).
pub const TDS_KEY: &str = "tds";
/// The palette key of the payroll screen (S26).
pub const PAYROLL_KEY: &str = "payroll";
/// The palette key that opens the payroll screen's employee group creation form (S26).
pub const PAYROLL_GROUP_KEY: &str = "payroll-create-group";
/// The palette key that opens the payroll screen's attendance/production type creation form.
pub const PAYROLL_TYPE_KEY: &str = "payroll-create-type";
/// The palette key that opens the payroll screen's unit (work) creation form.
pub const PAYROLL_UNIT_KEY: &str = "payroll-create-unit";
/// The palette key that opens a new attendance voucher on the payroll screen's attendance tab.
pub const PAYROLL_ATTENDANCE_KEY: &str = "payroll-create-attendance";
/// The palette key of the cheque books screen (S25).
pub const CHEQUES_KEY: &str = "cheque-books";
/// The palette key of the currencies screen (S26).
pub const CURRENCIES_KEY: &str = "currencies";
/// The palette key of the opening bills of a party (round s111): the currencies screen with that
/// form open, which a company that keeps only rupees would not look for there.
pub const OPENING_BILLS_KEY: &str = "opening-bills";
/// The palette key of the MSME suppliers screen (s110).
pub const MSME_SUPPLIERS_KEY: &str = "msme-suppliers";
/// The palette key of the bank rates for the interest on late payments to MSMEs (round s111).
pub const MSME_BANK_RATES_KEY: &str = "msme-bank-rates";
/// The palette key of the Credit limits screen (round s110), reached from the palette.
pub const CREDIT_LIMITS_KEY: &str = "credit-limits";
/// The palette key of the Interest calculation screen (round s111).
pub const INTEREST_KEY: &str = "interest-calculation";
/// The palette key of the Interest Receivable and Payable report (round s111). Its row stands
/// beside the screen's ([`screen_entries`]).
pub const INTEREST_REPORT_KEY: &str = "interest-receivable-payable";
/// The palette key of the Statement in a foreign currency screen (round s111).
pub const IN_CURRENCY_KEY: &str = "statement-in-currency";
/// The palette key of the Schedule III Balance Sheet (round s111).
pub const SCHEDULE3_SHEET_KEY: &str = "schedule3-balance-sheet";
/// The palette key of the Schedule III Statement of Profit and Loss (round s111).
pub const SCHEDULE3_PROFIT_KEY: &str = "schedule3-profit-and-loss";
/// The palette key of the Schedule III heads screen (round s111).
pub const SCHEDULE3_HEADS_KEY: &str = "schedule3-heads";
/// The palette key of the Cost centre classes screen (round s111).
pub const COST_CLASSES_KEY: &str = "cost-classes";
/// The palette key of the Cash Flow Projection (round s111).
pub const CASH_PROJECTION_KEY: &str = "cash-flow-projection";
/// The palette key of the Cash Flow Projection with the cash account and the overdue bills.
pub const CASH_PROJECTION_ALL_KEY: &str = "cash-flow-projection-all";
/// The palette key of the import screen.
pub const IMPORT_KEY: &str = "import-tally";
/// The palette key of the import screen scrolled to the import from an XML file (Alt+O).
pub const IMPORT_FILE_KEY: &str = "import-file";
/// The palette key of the masters screen (ledgers).
pub const MASTERS_KEY: &str = "masters";
/// The palette key of the bank reconciliation of the company's one bank ledger.
pub const BANK_RECON_KEY: &str = "bank-reconciliation";
/// The palette key of the Review queue screen.
pub const REVIEW_KEY: &str = "review";
/// The palette key of the Ask your books screen.
pub const ASK_KEY: &str = "ask";
/// The palette key of a new sales invoice (F8), for a launch that has no `Screen` in hand.
pub const SALES_KEY: &str = "sales-invoice";
/// The palette key of the Plain-words entry screen.
pub const QUICK_ENTRY_KEY: &str = "quick-entry";
/// The palette key of the Purchase from bill photo screen.
pub const PURCHASE_BILL_KEY: &str = "purchase-bill";
/// The palette key of the Keyboard map screen.
pub const KEYS_KEY: &str = "keys";
/// The palette key of the AI and privacy screen.
pub const AI_SETTINGS_KEY: &str = "ai-settings";
/// The palette key of the Company details screen.
pub const COMPANY_KEY: &str = "company";
/// The palette key of the Invoice printing screen (round s110).
pub const INVOICE_PRINTING_KEY: &str = "invoice-printing";
/// The palette key of the GSTINs of the company (round s110).
pub const GSTINS_KEY: &str = "gst-registrations";
/// Sharing the open company with other computers (round s30).
pub const LAN_KEY: &str = "several-computers";
/// Opening a company another computer shares.
pub const JOIN_KEY: &str = "open-shared-company";
/// The palette key of the Company setup screen.
pub const SETUP_KEY: &str = "setup";
/// The palette key of the Backups and updates screen (round s23).
pub const BACKUP_KEY: &str = "backup";
/// Backups and updates, taking a backup as it opens (the palette's Back up now, round s32).
pub const BACKUP_NOW_KEY: &str = "backup:now";
/// Backups and updates on its Updates tab (the palette's Check for updates, round s32).
pub const UPDATES_KEY: &str = "backup:updates";
/// The palette key of the Users and security screen (S23).
pub const SECURITY_KEY: &str = "security";
/// The palette key of the Export to XML screen (S23).
pub const EXPORT_XML_KEY: &str = "export-xml";
/// The palette key of the Import from a spreadsheet screen (S23).
pub const SHEET_IMPORT_KEY: &str = "sheet-import";
/// The palette key of the sales bills pending list (round s25).
pub const SALES_PENDING_KEY: &str = "sales-bills-pending";
/// The palette key of the purchase bills pending list (round s25).
pub const PURCHASE_PENDING_KEY: &str = "purchase-bills-pending";
/// The palette key of the sales order outstandings (round s25).
pub const SALES_ORDERS_KEY: &str = "sales-order-outstandings";
/// The palette key of the purchase order outstandings (round s25).
pub const PURCHASE_ORDERS_KEY: &str = "purchase-order-outstandings";
/// The palette key of the Price List screen (round s25). The keyboard research names no key for
/// it, so it is reached from the palette.
pub const PRICE_LIST_KEY: &str = "price-list";
/// The palette key of the Bill of materials screen (round s25), reached from the palette.
pub const BOM_KEY: &str = "bom";
/// The palette key of the Budgets screen (round s26), reached from the palette.
pub const BUDGETS_KEY: &str = "budgets";
/// The palette key of the Scenarios screen (round s111), reached from the palette.
pub const SCENARIOS_KEY: &str = "scenarios";
/// The palette key of the statements, reminders and balance confirmations (round s110).
pub const PARTY_DOCS_KEY: &str = "party-docs";

/// The icon a palette row for `target` shows. Screens take the icon the mock's `PAL_SCREENS`
/// gives them (`design/mock-v2/index.html:1109`); the kinds take the icons of `palResults`
/// (lines 1113-1128): commands `sliders`, vouchers `file`, ledgers `users`, questions `spark`.
/// A report the mock does not list takes `scale`, its report icon; the import screen, which the
/// mock does not have, takes `recv` (a file coming in).
#[must_use]
pub fn row_icon(target: &PaletteTarget) -> Icon {
    match target {
        PaletteTarget::Command(_) | PaletteTarget::Run(_) => Icon::Sliders,
        PaletteTarget::Master(key) => {
            if new_ledger_name(key).is_some() {
                Icon::Plus
            } else {
                Icon::Users
            }
        }
        PaletteTarget::Voucher(_) => Icon::File,
        PaletteTarget::Setting(_) => Icon::Shield,
        PaletteTarget::AiIntent(_) => Icon::Spark,
        PaletteTarget::Fill(text) => fill_icon(text),
        PaletteTarget::Report(key) => report_icon(key),
    }
}

/// The icon of a row that fills the query box: a bare prefix takes the icon the mock gives it
/// (`index.html:1116`); a prefix with text after it is a search (`search`, `index.html:1129`).
fn fill_icon(text: &str) -> Icon {
    match text {
        "#" => Icon::File,
        "@" => Icon::Users,
        ">" => Icon::Sliders,
        "?" => Icon::Spark,
        "+" => Icon::Chat,
        // The text is free, not one of our enums: anything longer than a prefix is a search.
        _ => Icon::Search,
    }
}

/// The icon of the screen or report a palette key opens (see [`row_icon`]).
fn report_icon(key: &str) -> Icon {
    match key {
        HOME_KEY => Icon::Home,
        "day-book" => Icon::Book,
        GST_KEY | EINVOICE_KEY => Icon::Gst,
        TDS_KEY | PARTY_DOCS_KEY | INVOICE_PRINTING_KEY | GSTINS_KEY => Icon::File,
        BANK_RECON_KEY | CHEQUES_KEY | CURRENCIES_KEY | OPENING_BILLS_KEY => Icon::Bank,
        MASTERS_KEY
        | CREDIT_LIMITS_KEY
        | SECURITY_KEY
        | LAN_KEY
        | PAYROLL_KEY
        | PAYROLL_GROUP_KEY
        | PAYROLL_TYPE_KEY
        | PAYROLL_UNIT_KEY
        | PAYROLL_ATTENDANCE_KEY
        | MSME_SUPPLIERS_KEY
        | MSME_BANK_RATES_KEY => Icon::Users,
        REVIEW_KEY => Icon::Inbox,
        KEYS_KEY => Icon::Kbd,
        AI_SETTINGS_KEY => Icon::Shield,
        SETUP_KEY | COMPANY_KEY => Icon::Building,
        BACKUP_KEY | BACKUP_NOW_KEY | UPDATES_KEY => Icon::Db,
        ASK_KEY => Icon::Spark,
        QUICK_ENTRY_KEY => Icon::Chat,
        PURCHASE_BILL_KEY => Icon::Purchase,
        JOIN_KEY => Icon::Link,
        IMPORT_KEY | SHEET_IMPORT_KEY => Icon::Recv,
        EXPORT_XML_KEY => Icon::Upload,
        other if other.starts_with("bank:") => Icon::Bank,
        other if other.starts_with("ledger:") => Icon::Users,
        // A key is free text, not one of our enums: every other report draws the report icon.
        _ => Icon::Scale,
    }
}

/// The palette key of the bank reconciliation of `ledger`.
#[must_use]
pub fn bank_key(ledger: LedgerId) -> String {
    format!("bank:{}", ledger.0)
}

/// The rows of [`screen_entries`] that round s111 added.
fn s111_entries() -> Vec<PaletteEntry> {
    let screen =
        |key: &str, title: &str| PaletteEntry::new(PaletteTarget::Report(key.to_owned()), title);
    vec![
        screen(MSME_BANK_RATES_KEY, "MSME bank rates"),
        // Two reports, listed with the screens they are fed from.
        screen("msme-interest", "MSME interest on late payment"),
        screen("msme-paid-later", "MSME deductions on payment"),
        screen(IN_CURRENCY_KEY, "Statement in a foreign currency"),
        screen(INTEREST_KEY, "Interest calculation"),
        screen(INTEREST_REPORT_KEY, "Interest receivable and payable"),
        screen(SCHEDULE3_SHEET_KEY, "Schedule III balance sheet"),
        screen(
            SCHEDULE3_PROFIT_KEY,
            "Schedule III statement of profit and loss",
        ),
        screen(SCHEDULE3_HEADS_KEY, "Schedule III heads"),
        screen(CASH_PROJECTION_KEY, "Cash flow projection"),
        screen(
            CASH_PROJECTION_ALL_KEY,
            "Cash flow projection with cash and overdue bills",
        ),
        screen(COST_CLASSES_KEY, "Cost centre classes"),
        screen(SCENARIOS_KEY, "Scenarios"),
        // Round s111: opened from here, as each ledger's break-up is; the report menu lists the
        // reports a mock state draws. "Register of payments", not "Payment register": a report
        // whose name starts with "payment" would be listed before New payment.
        screen("cash-bank-book", "Cash/Bank Book").with_aliases(["Cash book, Bank book"]),
        screen("payment-register", "Register of payments"),
        screen("receipt-register", "Register of receipts"),
        screen("contra-register", "Register of contras"),
        screen("journal-register", "Register of journals"),
        screen("credit-note-register", "Register of credit notes"),
        screen("debit-note-register", "Register of debit notes"),
        screen("memorandum-register", "Register of memorandums"),
        screen(
            "reversing-journal-register",
            "Register of reversing journals",
        ),
    ]
}

/// The palette rows for the screens that are not reports: Home, the Review queue, GST returns,
/// the import, the masters, the bank reconciliation, the mock's other screens, and one bank
/// reconciliation per bank ledger of `books` (none while no books are loaded).
#[must_use]
pub fn screen_entries(books: Option<&Books>) -> Vec<PaletteEntry> {
    let screen =
        |key: &str, title: &str| PaletteEntry::new(PaletteTarget::Report(key.to_owned()), title);
    let mut entries = vec![
        screen(HOME_KEY, "Home"),
        screen(EINVOICE_KEY, "e-Invoice"),
        screen(TDS_KEY, "TDS and TCS"),
        screen(PAYROLL_KEY, "Payroll"),
        screen(PAYROLL_GROUP_KEY, "Create employee group"),
        screen(PAYROLL_TYPE_KEY, "Create attendance/production type"),
        screen(PAYROLL_UNIT_KEY, "Create unit (work)"),
        screen(PAYROLL_ATTENDANCE_KEY, "Create attendance voucher"),
        screen(CHEQUES_KEY, "Cheque books"),
        screen(CURRENCIES_KEY, "Currencies"),
        screen(OPENING_BILLS_KEY, "Opening bills of a party"),
        screen(MSME_SUPPLIERS_KEY, "MSME suppliers"),
        screen(CREDIT_LIMITS_KEY, "Credit limits"),
    ];
    entries.extend(s111_entries());
    entries.extend([
        screen(SALES_PENDING_KEY, "Sales bills pending"),
        screen(PURCHASE_PENDING_KEY, "Purchase bills pending"),
        screen(SALES_ORDERS_KEY, "Sales order outstandings"),
        screen(PURCHASE_ORDERS_KEY, "Purchase order outstandings"),
        screen(PRICE_LIST_KEY, "Price list"),
        screen(BOM_KEY, "Bill of materials"),
        screen(BUDGETS_KEY, "Budgets"),
        screen(PARTY_DOCS_KEY, "Statements and letters"),
        screen(REVIEW_KEY, "Review queue"),
        screen(GST_KEY, "GST returns"),
        screen(IMPORT_KEY, "Import from another app"),
        screen(IMPORT_FILE_KEY, "Import masters or vouchers from a file"),
        // An item's or a ledger's GST rate and HSN code are set in its master.
        screen(MASTERS_KEY, "Masters").with_aliases(["Tax rate, GST rate, HSN code"]),
        screen(BANK_RECON_KEY, "Bank reconciliation"),
        screen(SECURITY_KEY, "Users and security"),
        screen(INVOICE_PRINTING_KEY, "Invoice printing"),
        screen(GSTINS_KEY, "GSTINs of the company"),
        screen(LAN_KEY, "Several computers"),
        screen(JOIN_KEY, "Open a shared company"),
        screen(EXPORT_XML_KEY, "Export to XML"),
        screen(SHEET_IMPORT_KEY, "Import from a spreadsheet").with_aliases(["Excel, XLSX, CSV"]),
        screen(KEYS_KEY, "Keyboard map"),
        screen(AI_SETTINGS_KEY, "AI and privacy"),
        screen(SETUP_KEY, "Company setup"),
    ]);
    // The three assistant screens are each routed only in a release that has the feature.
    let at = entries.len().saturating_sub(3);
    entries.splice(
        at..at,
        [
            (AiFeature::PlainWords, QUICK_ENTRY_KEY, "Plain-words entry"),
            (AiFeature::Ask, ASK_KEY, "Ask your books"),
            (
                AiFeature::BillReading,
                PURCHASE_BILL_KEY,
                "Purchase from bill photo",
            ),
        ]
        .into_iter()
        .filter(|(feature, ..)| crate::release::has(*feature))
        .map(|(_, key, title)| screen(key, title)),
    );
    entries.push(screen(BACKUP_KEY, "Backups and updates"));
    if books.is_some() {
        entries.push(screen(COMPANY_KEY, "Company details"));
    }
    if let Some(books) = books {
        for ledger in books.masters.ledgers.values() {
            if ledger.bank.is_some() {
                entries.push(PaletteEntry::new(
                    PaletteTarget::Report(bank_key(ledger.id)),
                    format!("Bank reconciliation: {}", ledger.name),
                ));
            }
        }
        entries.extend(ledger_breakup_entries(books));
    }
    entries
}

/// One Ledger Break-up row per ledger with cost centres applicable, A to Z (round s32, mock
/// `cost-centres.ledger-breakup`). The product's Ledger Break-up asks for the ledger first; the
/// palette is the app's way to pick it, as it is for each bank's reconciliation.
fn ledger_breakup_entries(books: &Books) -> Vec<PaletteEntry> {
    let mut ledgers: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.cost_centres_applicable)
        .collect();
    ledgers.sort_by(|a, b| a.name.cmp(&b.name));
    ledgers
        .into_iter()
        .filter_map(|l| {
            report_key(&ReportKind::CostLedgerBreakup(l.id)).map(|key| {
                PaletteEntry::new(
                    PaletteTarget::Report(key),
                    format!("Ledger Break-up: {}", l.name),
                )
            })
        })
        .collect()
}

// ---- the sidebar -----------------------------------------------------------------------------

/// One row of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarEntry {
    /// The label shown in the sidebar, in the mock's words.
    pub label: &'static str,
    /// The key hint shown beside the label (classic preset keys, as the mock shows them), if any.
    pub hint: Option<&'static str>,
    /// The count shown beside the label (open proposals in the Review queue). `None` until the
    /// shell fills it from the API; no count is guessed here.
    pub count: Option<u64>,
    /// What choosing the row does: the same target the palette uses for it.
    pub target: PaletteTarget,
}

/// A titled group of sidebar rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarGroup {
    /// The group's title.
    pub title: &'static str,
    /// The rows, in display order.
    pub entries: Vec<SidebarEntry>,
}

/// One sidebar row with no count.
fn row(label: &'static str, hint: Option<&'static str>, target: PaletteTarget) -> SidebarEntry {
    SidebarEntry {
        label,
        hint,
        count: None,
        target,
    }
}

/// The sidebar routes, as the mock's side bar shows them (`design/mock-v2/DESIGN.md`, "Side bar
/// groups"): Overview, Enter, Books, Compliance and Settings, in that order. The reports the app
/// has and the mock does not (Trial Balance, Profit and Loss, Stock Summary, the receivables and
/// payables reports, the Integrity Certificate) are not here; they stay in the palette.
///
/// Sales, Purchase, Payment and Receipt are [`PaletteTarget::Command`] rows: the host opens the
/// voucher they name. Every other row is a report-key row that [`open_target`] opens. The count of
/// the Review queue is left `None` for the shell to fill.
#[must_use]
pub fn sidebar() -> Vec<SidebarGroup> {
    let screen = |key: &str| PaletteTarget::Report(key.to_owned());
    let mut groups = vec![
        SidebarGroup {
            title: "Overview",
            entries: vec![
                row("Home", None, screen(HOME_KEY)),
                row("Review queue", None, screen(REVIEW_KEY)),
            ],
        },
        SidebarGroup {
            title: "Enter",
            entries: vec![
                row(
                    "Sales",
                    Some("F8"),
                    PaletteTarget::Command(Action::NewSales),
                ),
                row(
                    "Purchase",
                    Some("F9"),
                    PaletteTarget::Command(Action::NewPurchase),
                ),
                row(
                    "Payment",
                    Some("F5"),
                    PaletteTarget::Command(Action::NewPayment),
                ),
                row(
                    "Receipt",
                    Some("F6"),
                    PaletteTarget::Command(Action::NewReceipt),
                ),
            ],
        },
        SidebarGroup {
            title: "Books",
            entries: vec![
                // UX review F-26 (round s29): the statements are one click away, not only in the
                // palette.
                row("Day book", None, screen("day-book")),
                row("Trial balance", None, screen("trial-balance")),
                row("Balance sheet", None, screen("balance-sheet")),
                row("Profit and loss", None, screen("profit-and-loss")),
                row("Stock summary", None, screen("stock-summary")),
                row("Outstanding", None, screen("receivables")),
                row("Masters", None, screen(MASTERS_KEY)),
            ],
        },
        SidebarGroup {
            title: "Compliance",
            entries: vec![
                row("GST returns", None, screen(GST_KEY)),
                row("TDS", None, screen(TDS_KEY)),
                row("Payroll", None, screen(PAYROLL_KEY)),
                row("Bank reconciliation", None, screen(BANK_RECON_KEY)),
            ],
        },
        SidebarGroup {
            title: "Settings",
            entries: vec![
                row("AI and privacy", None, screen(AI_SETTINGS_KEY)),
                row("Keyboard map", Some("?"), screen(KEYS_KEY)),
                row("Backups and updates", None, screen(BACKUP_KEY)),
                row("Company details", None, screen(COMPANY_KEY)),
                row("Company setup", None, screen(SETUP_KEY)),
            ],
        },
    ];
    if crate::release::has(AiFeature::PlainWords)
        && let Some(enter) = groups.get_mut(1)
    {
        // Plain-words entry needs the assistant, so only a release that carries it lists it.
        enter
            .entries
            .push(row("Plain-words entry", None, screen(QUICK_ENTRY_KEY)));
    }
    groups
}

/// The moment [`today`] and [`hour_now`] report instead of the real clock, when set.
static CLOCK_OVERRIDE: std::sync::OnceLock<(Date, u8)> = std::sync::OnceLock::new();

/// Makes [`today`] and [`hour_now`] report `date` and `hour` for the rest of the process. For the
/// capture harness, so a screenshot of the sample company shows its own "today" (21 Nov 2026).
/// Only the first call has an effect; the app itself never calls this.
pub fn set_clock_override(date: Date, hour: u8) {
    let _first = CLOCK_OVERRIDE.set((date, hour));
}

/// Today's date in India (UTC+05:30), which the import screen and new vouchers start from.
#[must_use]
pub fn today() -> Date {
    if let Some((date, _)) = CLOCK_OVERRIDE.get() {
        return *date;
    }
    let now = time::OffsetDateTime::now_utc();
    match time::UtcOffset::from_hms(5, 30, 0) {
        Ok(india) => now.to_offset(india).date(),
        // The offset is a constant in range; a failure would leave the UTC date.
        Err(_) => now.date(),
    }
}

/// The hour of the day now, 0 to 23, on India Standard Time (UTC+05:30), as [`today`] dates it.
#[must_use]
pub fn hour_now() -> u8 {
    if let Some((_, hour)) = CLOCK_OVERRIDE.get() {
        return *hour;
    }
    let now = time::OffsetDateTime::now_utc();
    match time::UtcOffset::from_hms(5, 30, 0) {
        Ok(india) => now.to_offset(india).hour(),
        Err(_) => now.hour(),
    }
}

/// The calendar month of `date`, as a period from its first day to its last.
///
/// # Errors
/// [`NavError::Period`] when `date` is outside the supported calendar range.
fn calendar_month(date: Date) -> Result<Period, NavError> {
    let first = Date::from_calendar_date(date.year(), date.month(), 1)
        .map_err(|_| PeriodError::OutOfRange)?;
    let mut last = first;
    while let Some(next) = last.next_day() {
        if next.month() != first.month() {
            break;
        }
        last = next;
    }
    Ok(Period::new(first, last)?)
}

/// The return period a GST screen opens with: the month whose GSTR-1 is next due (UX review F-41:
/// on 1 December that is November's), or the month of `today` when the books do not hold that one,
/// while `today` is in the company's financial year; otherwise the calendar month
/// of the last voucher dated in that year, or the first month of the year when it has none.
///
/// `today` is passed in so the rule can be tested; [`gst_screen`] passes [`today`]. The API has no
/// clock of its own that the app can read (`ledgerly_api::Api` keeps its `Clock` private), so the
/// app's India date stands in for it.
///
/// # Errors
/// [`NavError::Period`] when the financial year or the month is not a valid period.
pub fn gst_return_period(books: &Books, today: Date) -> Result<Period, NavError> {
    let year = FinancialYear {
        start: books.company.fy_start,
    }
    .period()?;
    let books_from = calendar_month(books.company.books_begin)?;
    let next_due = ledgerly_api::gstr1_next_due(today)
        .map(|(period, _)| period)
        .filter(|p| year.contains(p.from()) && p.from() >= books_from.from());
    let anchor = if let Some(period) = next_due.filter(|_| year.contains(today)) {
        period.from()
    } else if year.contains(today) {
        today
    } else {
        books
            .vouchers
            .values()
            .map(|voucher| voucher.date)
            .filter(|date| year.contains(*date))
            .max()
            .unwrap_or(year.from())
    };
    calendar_month(anchor)
}

/// A return period as the label reads: its month, for example `November 2026`, or for a quarter
/// (QRMP, round s39) its first and last months, for example `October to December 2026`.
#[must_use]
pub fn return_label(period: Period) -> String {
    let tr = crate::i18n::current();
    let month = crate::ui::format::month_name_in(period.from().month(), &tr);
    if period.from().month() == period.to().month() && period.from().year() == period.to().year() {
        return format!("{month} {}", period.from().year());
    }
    let last = crate::ui::format::month_name_in(period.to().month(), &tr);
    tr.tf(
        "gst.quarter_label",
        &[
            ("first", &month),
            ("last", &last),
            ("year", &period.to().year().to_string()),
        ],
    )
}

/// The calendar quarter `date` falls in (January to March, April to June, July to September,
/// October to December), the return period of a quarterly (QRMP) filer; `None` at the edges of
/// the calendar.
#[must_use]
pub fn gst_quarter(date: Date) -> Option<Period> {
    use time::Month;
    let (first, last) = match date.month() {
        Month::January | Month::February | Month::March => (Month::January, Month::March),
        Month::April | Month::May | Month::June => (Month::April, Month::June),
        Month::July | Month::August | Month::September => (Month::July, Month::September),
        Month::October | Month::November | Month::December => (Month::October, Month::December),
    };
    let from = Date::from_calendar_date(date.year(), first, 1).ok()?;
    let to = Date::from_calendar_date(
        date.year(),
        last,
        time::util::days_in_month(last, date.year()),
    )
    .ok()?;
    Period::new(from, to).ok()
}

/// The GST screen for the company's GST registration, loading GSTR-1 and GSTR-3B for the return
/// period of [`gst_return_period`] (monthly), opening on the GSTR-1 tab as the mock does.
///
/// # Errors
/// [`NavError::Unsupported`] when the company has no GST registration, or several that are all on
/// composition; [`NavError::Period`] for an invalid financial year.
pub fn gst_screen(books: &Books) -> Result<GstScreen, NavError> {
    let period = gst_return_period(books, today())?;
    let (gstin, state) = match books.company.registrations.as_slice() {
        [only] => (only.gstin.clone(), only.state),
        [] => {
            return Err(NavError::Unsupported {
                what: "GST returns".to_owned(),
                reason: "the company has no GST registration".to_owned(),
            });
        }
        // Each registration has its own returns (round s110): the first that is not on
        // composition is shown, and the screen lists the rest. Choosing a composition one there
        // opens CMP-08 ([`returns_screen_of`]).
        many => many
            .iter()
            .find(|r| r.type_over(period) != ledgerly_model::TypeOver::Composition)
            .map(|r| (r.gstin.clone(), r.state))
            .ok_or_else(|| NavError::Unsupported {
                what: "GST returns".to_owned(),
                reason: "every GSTIN of the company is on composition and files CMP-08".to_owned(),
            })?,
    };
    let year = FinancialYear {
        start: books.company.fy_start,
    }
    .period()?;
    let mut screen = GstScreen::new(return_label(period), Some(gstin.clone()))
        .with_state(state)
        .with_year(year)
        .with_registrations(&books.company);
    if let Some((_, due)) = ledgerly_api::gstr1_next_due(today()).filter(|(p, _)| *p == period) {
        screen = screen.with_due(due);
    }
    screen.switch_tab(GstTab::Gstr1);
    screen.request_load(gstin, period);
    Ok(screen)
}

/// The screen of the returns `gstin` files, on that GSTIN: CMP-08 while it is on composition,
/// GSTR-1 and GSTR-3B otherwise (round s111). A company can hold both kinds, one of them cancelled.
///
/// # Errors
/// As [`gst_screen`] and [`crate::screens::cmp08::cmp08_screen`];
/// [`NavError::Unsupported`] for a GSTIN the company does not hold.
pub fn returns_screen_of(
    books: &Books,
    gstin: &ledgerly_core::Gstin,
) -> Result<Box<dyn Screen>, NavError> {
    let mut held = books.company.registrations.iter();
    let Some(at) = held.position(|r| r.gstin == *gstin) else {
        return Err(NavError::Unsupported {
            what: "GST returns".to_owned(),
            reason: format!("{gstin} is not a registration of the company"),
        });
    };
    let on_composition = books
        .company
        .registrations
        .get(at)
        .is_some_and(|r| r.composition_on(today()));
    if on_composition && let Some(mut screen) = crate::screens::cmp08::cmp08_screen(books, today())?
    {
        screen.choose_registration(at);
        return Ok(Box::new(screen));
    }
    let mut screen = gst_screen(books)?;
    screen.choose_registration(at);
    Ok(Box::new(screen))
}

/// The bank reconciliation of `ledger`, as of the end of [`default_period`].
///
/// # Errors
/// [`NavError::BadKey`] when `ledger` is not a bank ledger of `books`; [`NavError::Period`] for
/// an invalid financial year.
pub fn bank_screen(books: &Books, ledger: LedgerId) -> Result<BankScreen, NavError> {
    let Some(found) = books
        .masters
        .ledgers
        .get(&ledger)
        .filter(|l| l.bank.is_some())
    else {
        return Err(NavError::BadKey(bank_key(ledger)));
    };
    let as_of = default_period(books)?.to();
    let account = found
        .bank
        .as_ref()
        .map(|details| masked_account(&details.account_number));
    let mut screen = BankScreen::worker(&found.name, ledger, as_of).following_books();
    if let Some(account) = account {
        screen = screen.with_account(account);
    }
    if let Some(bank) = ledgerly_api::incomplete_banks(books)
        .iter()
        .find(|b| b.ledger == ledger)
    {
        screen = screen.with_details_note(missing_words(bank, &crate::i18n::current()));
    }
    Ok(screen)
}

/// The account number as the bank screens show it: the last four characters after `XXXX`
/// (the mock's `XXXX 4471`), or the whole number when it has four or fewer.
fn masked_account(number: &str) -> String {
    let chars: Vec<char> = number.chars().collect();
    if chars.len() <= 4 {
        return number.to_owned();
    }
    let tail: String = chars.iter().skip(chars.len() - 4).collect();
    format!("XXXX {tail}")
}

/// The bank ledgers of `books`, in ledger id order.
fn bank_ledgers(books: &Books) -> Vec<(LedgerId, String, String)> {
    books
        .masters
        .ledgers
        .values()
        .filter_map(|ledger| {
            ledger.bank.as_ref().map(|details| {
                (
                    ledger.id,
                    ledger.name.clone(),
                    masked_account(&details.account_number),
                )
            })
        })
        .collect()
}

/// How many bank ledgers `books` has.
#[must_use]
pub fn bank_ledger_count(books: &Books) -> usize {
    bank_ledgers(books).len()
}

/// The bank ledgers of `books` with their names, in ledger id order (the ones bank
/// reconciliation offers).
#[must_use]
pub fn bank_accounts(books: &Books) -> Vec<(LedgerId, String)> {
    bank_ledgers(books)
        .into_iter()
        .map(|(id, name, _)| (id, name))
        .collect()
}

/// The chooser of the company's bank ledgers, with `focus` selected first when it is one.
///
/// # Errors
/// [`NavError::Unsupported`] when the company has no bank ledger; [`NavError::Period`] for an
/// invalid financial year.
pub fn bank_chooser_screen(
    books: &Books,
    focus: Option<LedgerId>,
) -> Result<BankChooserScreen, NavError> {
    let banks = bank_ledgers(books);
    if banks.is_empty() {
        return Err(no_bank(books));
    }
    let as_of = default_period(books)?.to();
    let choices = banks
        .into_iter()
        .map(|(id, name, account)| BankChoice::new(id, &name, &account))
        .collect();
    let tr = crate::i18n::current();
    let notes = closed_banks(books)
        .iter()
        .map(|bank| missing_words(bank, &tr))
        .collect();
    Ok(BankChooserScreen::new(choices, as_of, focus).with_details_notes(notes))
}

/// The bank accounts of `books` with no bank details, which no bank screen can open.
fn closed_banks(books: &Books) -> Vec<ledgerly_api::IncompleteBank> {
    let mut banks = ledgerly_api::incomplete_banks(books);
    banks.retain(|bank| bank.closed);
    banks
}

/// Why no bank reconciliation opens: there is no bank account, or which bank details the accounts
/// lack and where to enter them.
fn no_bank(books: &Books) -> NavError {
    let tr = crate::i18n::current();
    let closed: Vec<String> = closed_banks(books)
        .iter()
        .map(|bank| missing_words(bank, &tr))
        .collect();
    NavError::Unsupported {
        what: "Bank reconciliation".to_owned(),
        reason: if closed.is_empty() {
            "the company has no bank ledger".to_owned()
        } else {
            closed.join(" ")
        },
    }
}

/// What Bank reconciliation opens: the only bank ledger's screen, or, when the company has
/// several (or one more without bank details, which the chooser names), the chooser that asks which account (the help page "Bank Reconciliation reports",
/// <https://help.tallysolutions.com/bank-recon-reports/>, read 2026-11-25). The palette's
/// "Bank Reconciliation: name" rows open one bank directly.
///
/// # Errors
/// [`NavError::Unsupported`] when the company has no bank ledger. Otherwise as
/// [`bank_screen`].
pub fn bank_entry_screen(books: &Books) -> Result<Box<dyn Screen>, NavError> {
    let banks = bank_ledgers(books);
    match banks.as_slice() {
        [(only, _, _)] if closed_banks(books).is_empty() => {
            Ok(Box::new(bank_screen(books, *only)?))
        }
        [] => Err(no_bank(books)),
        [_, ..] => Ok(Box::new(bank_chooser_screen(books, None)?)),
    }
}

/// The stock screens the palette opens (round s25): the bills pending, the order outstandings and
/// the Price List.
fn stock_screen(key: &str, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    match key {
        SALES_PENDING_KEY => company_open(ctx, "Sales bills pending").map(|()| {
            Box::new(crate::screens::bills_pending::BillsPendingScreen::new(
                ledgerly_api::TrackingSide::Sales,
                today(),
            )) as Box<dyn Screen>
        }),
        PURCHASE_PENDING_KEY => company_open(ctx, "Purchase bills pending").map(|()| {
            Box::new(crate::screens::bills_pending::BillsPendingScreen::new(
                ledgerly_api::TrackingSide::Purchase,
                today(),
            )) as Box<dyn Screen>
        }),
        SALES_ORDERS_KEY => company_open(ctx, "Sales order outstandings").map(|()| {
            Box::new(
                crate::screens::order_outstanding::OrderOutstandingScreen::new(
                    ledgerly_api::TrackingSide::Sales,
                    today(),
                ),
            ) as Box<dyn Screen>
        }),
        PURCHASE_ORDERS_KEY => company_open(ctx, "Purchase order outstandings").map(|()| {
            Box::new(
                crate::screens::order_outstanding::OrderOutstandingScreen::new(
                    ledgerly_api::TrackingSide::Purchase,
                    today(),
                ),
            ) as Box<dyn Screen>
        }),
        PRICE_LIST_KEY => company_open(ctx, "Price list").map(|()| {
            Box::new(crate::screens::price_list::PriceListScreen::new(today())) as Box<dyn Screen>
        }),
        BOM_KEY => company_open(ctx, "Bill of materials")
            .map(|()| Box::new(crate::screens::bom::BomScreen::new()) as Box<dyn Screen>),
        other => Err(NavError::Unsupported {
            what: other.to_owned(),
            reason: "it is not a stock screen".to_owned(),
        }),
    }
}

fn msme_suppliers_screen(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "MSME suppliers")?;
    Ok(Box::new(
        crate::screens::msme_suppliers::MsmeSuppliersScreen::new(),
    ))
}

/// The screens of round s111.
fn s111_screen(key: &str, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    use crate::screens::{in_currency, interest, msme_bank_rates, scenarios};
    match key {
        IN_CURRENCY_KEY => company_open(ctx, "Statement in a foreign currency")
            .map(|()| Box::new(in_currency::InCurrencyScreen::new()) as Box<dyn Screen>),
        MSME_BANK_RATES_KEY => company_open(ctx, "MSME bank rates")
            .map(|()| Box::new(msme_bank_rates::MsmeBankRatesScreen::new()) as Box<dyn Screen>),
        SCENARIOS_KEY => company_open(ctx, "Scenarios")
            .map(|()| Box::new(scenarios::ScenariosScreen::new()) as Box<dyn Screen>),
        SCHEDULE3_HEADS_KEY => schedule3_heads_screen(ctx),
        COST_CLASSES_KEY => cost_classes_screen(ctx),
        INTEREST_KEY => company_open(ctx, "Interest calculation")
            .map(|()| Box::new(interest::InterestScreen::new()) as Box<dyn Screen>),
        other => Err(NavError::Unsupported {
            what: other.to_owned(),
            reason: "it is not a screen".to_owned(),
        }),
    }
}

/// The Credit limits screen (round s110).
fn credit_limits_screen(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "Credit limits")?;
    Ok(Box::new(
        crate::screens::credit_limits::CreditLimitsScreen::new(),
    ))
}

/// The Schedule III heads screen (round s111).
fn schedule3_heads_screen(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "Schedule III heads")?;
    Ok(Box::new(
        crate::screens::schedule3_heads::Schedule3HeadsScreen::new(),
    ))
}

/// The Cost centre classes screen (round s111).
fn cost_classes_screen(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "Cost centre classes")?;
    Ok(Box::new(
        crate::screens::cost_classes::CostClassesScreen::new(),
    ))
}

/// The Invoice printing screen of the open company.
fn invoice_printing(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "Invoice printing")?;
    Ok(Box::new(
        crate::screens::setup::printing::InvoicePrintingScreen::default(),
    ))
}

/// The GSTINs of the open company.
fn gstins(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "GSTINs of the company")?;
    Ok(Box::new(
        crate::screens::setup::registrations::GstRegistrationsScreen::default(),
    ))
}

/// The payroll screens the palette opens: the workings, or a payroll master being created.
fn payroll_screen(key: &str, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    match key {
        PAYROLL_KEY => company_open(ctx, "Payroll").map(|()| {
            Box::new(crate::screens::payroll::PayrollScreen::new(today())) as Box<dyn Screen>
        }),
        PAYROLL_GROUP_KEY => payroll_creating(ctx, crate::screens::payroll::PayMasterKind::Groups),
        PAYROLL_TYPE_KEY => payroll_creating(ctx, crate::screens::payroll::PayMasterKind::Types),
        PAYROLL_UNIT_KEY => payroll_creating(ctx, crate::screens::payroll::PayMasterKind::Units),
        PAYROLL_ATTENDANCE_KEY => company_open(ctx, "Payroll").map(|()| {
            Box::new(crate::screens::payroll::PayrollScreen::creating_attendance(
                today(),
            )) as Box<dyn Screen>
        }),
        other => Err(NavError::Unsupported {
            what: other.to_owned(),
            reason: "it is not a payroll screen".to_owned(),
        }),
    }
}

/// The currencies screen, for the opening bills with their form open.
fn currencies(key: &str, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    use crate::screens::currencies::CurrenciesScreen;
    if key == OPENING_BILLS_KEY {
        company_open(ctx, "Opening bills of a party")?;
        return Ok(Box::new(CurrenciesScreen::at_opening_bills()));
    }
    company_open(ctx, "Currencies")?;
    Ok(Box::new(CurrenciesScreen::new()))
}

/// The screen a non-report key names, or `None` when `key` is not one of them.
pub fn screen_for_key(key: &str, ctx: &AppCtx) -> Option<Result<Box<dyn Screen>, NavError>> {
    let built: Result<Box<dyn Screen>, NavError> = match key {
        HOME_KEY => company_open(ctx, "Home")
            .map(|()| Box::new(super::gateway::GatewayScreen::new()) as Box<dyn Screen>),
        // A composition company files CMP-08, not GSTR-1 and GSTR-3B (CGST Act s.10).
        GST_KEY => {
            books_of(ctx).and_then(|b| match crate::screens::cmp08::cmp08_screen(b, today())? {
                Some(cmp08) => Ok(Box::new(cmp08) as Box<dyn Screen>),
                None => Ok(Box::new(gst_screen(b)?) as Box<dyn Screen>),
            })
        }
        EINVOICE_KEY => books_of(ctx).and_then(|b| {
            let period = gst_return_period(b, today())?;
            Ok(Box::new(crate::screens::einvoice::EInvoiceScreen::new(period)) as Box<dyn Screen>)
        }),
        SALES_PENDING_KEY | PURCHASE_PENDING_KEY | SALES_ORDERS_KEY | PURCHASE_ORDERS_KEY
        | PRICE_LIST_KEY | BOM_KEY => stock_screen(key, ctx),
        PARTY_DOCS_KEY => party_docs(ctx),
        TDS_KEY => company_open(ctx, "TDS and TCS")
            .map(|()| Box::new(crate::screens::tds::TdsScreen::new(today())) as Box<dyn Screen>),
        PAYROLL_KEY
        | PAYROLL_GROUP_KEY
        | PAYROLL_TYPE_KEY
        | PAYROLL_UNIT_KEY
        | PAYROLL_ATTENDANCE_KEY => payroll_screen(key, ctx),
        CHEQUES_KEY => company_open(ctx, "Cheque books")
            .map(|()| Box::new(crate::screens::cheques::ChequesScreen::new()) as Box<dyn Screen>),
        BUDGETS_KEY => company_open(ctx, "Budgets")
            .map(|()| Box::new(crate::screens::budgets::BudgetsScreen::new()) as Box<dyn Screen>),
        MSME_SUPPLIERS_KEY => msme_suppliers_screen(ctx),
        CREDIT_LIMITS_KEY => credit_limits_screen(ctx),
        IN_CURRENCY_KEY | INTEREST_KEY | MSME_BANK_RATES_KEY | SCENARIOS_KEY
        | SCHEDULE3_HEADS_KEY | COST_CLASSES_KEY => s111_screen(key, ctx),
        CURRENCIES_KEY | OPENING_BILLS_KEY => currencies(key, ctx),
        IMPORT_KEY => ImportScreen::new(today())
            .map(|s| Box::new(s) as Box<dyn Screen>)
            .map_err(NavError::from),
        IMPORT_FILE_KEY => ImportScreen::for_file(today())
            .map(|s| Box::new(s) as Box<dyn Screen>)
            .map_err(NavError::from),
        MASTERS_KEY => {
            company_open(ctx, "Masters").map(|()| Box::new(MastersScreen::new()) as Box<dyn Screen>)
        }
        BANK_RECON_KEY => books_of(ctx).and_then(bank_entry_screen),
        SALES_KEY => books_of(ctx)
            .and_then(|b| kind_screen(b, BaseVoucherKind::Sales, || sales_screen(b, today()))),
        REVIEW_KEY => Ok(Box::new(ReviewScreen::default())),
        ASK_KEY => Ok(Box::new(AskScreen::default())),
        QUICK_ENTRY_KEY => Ok(Box::new(QuickEntryScreen::default())),
        PURCHASE_BILL_KEY => Ok(Box::new(PurchaseBillScreen::default())),
        KEYS_KEY => Ok(Box::new(KeymapScreen::default())),
        AI_SETTINGS_KEY => Ok(Box::new(AiSettingsScreen::default())),
        EXPORT_XML_KEY => company_open(ctx, "Export to XML").map(|()| {
            Box::new(crate::screens::ca::ExportScreen::for_company(ctx)) as Box<dyn Screen>
        }),
        SHEET_IMPORT_KEY => company_open(ctx, "Import from a spreadsheet").map(|()| {
            Box::new(crate::screens::ca::SheetImportScreen::default()) as Box<dyn Screen>
        }),
        SECURITY_KEY => company_open(ctx, "Users and security").map(|()| {
            Box::new(crate::screens::security::SecurityScreen::default()) as Box<dyn Screen>
        }),
        COMPANY_KEY => company_open(ctx, "Company details").map(|()| {
            Box::new(crate::screens::setup::details::CompanyDetailsScreen::default())
                as Box<dyn Screen>
        }),
        INVOICE_PRINTING_KEY => invoice_printing(ctx),
        GSTINS_KEY => gstins(ctx),
        LAN_KEY => company_open(ctx, "Several computers")
            .map(|()| Box::new(crate::screens::lan::LanScreen::default()) as Box<dyn Screen>),
        JOIN_KEY => Ok(Box::new(crate::screens::lan::JoinScreen::default())),
        SETUP_KEY => Ok(Box::new(SetupScreen::default())),
        BACKUP_KEY | BACKUP_NOW_KEY | UPDATES_KEY => Ok(backup_screen(key)),
        other => {
            let id = parse_id(other, "bank:")?;
            books_of(ctx)
                .and_then(|b| Ok(Box::new(bank_screen(b, LedgerId(id))?) as Box<dyn Screen>))
        }
    };
    Some(built)
}

/// The letters to customers and suppliers for the default period and as on today, none marked.
fn party_docs(ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    let period = default_period(books_of(ctx)?)?;
    Ok(Box::new(crate::screens::party_docs::PartyDocsScreen::new(
        ledgerly_api::PartyDocKind::Statement,
        period,
        today(),
        [],
    )))
}

/// Backups and updates as `key` opens it: plain, taking a backup (the palette's Back up now) or
/// on the Updates tab (its Check for updates).
fn backup_screen(key: &str) -> Box<dyn Screen> {
    match key {
        BACKUP_NOW_KEY => Box::new(BackupScreen::default().backing_up_now()),
        UPDATES_KEY => Box::new(BackupScreen::new(crate::screens::backup::Tab::Updates)),
        _ => Box::new(BackupScreen::default()),
    }
}

// ---- parameters and screens ------------------------------------------------------------------

/// The period a report opens with: [`ledgerly_api::default_report_period`], the one rule Ask your
/// books also opens with.
///
/// # Errors
/// [`NavError::Period`] when the company's financial year is not a valid period.
pub fn default_period(books: &Books) -> Result<Period, NavError> {
    Ok(ledgerly_api::default_report_period(books)?)
}

/// The parameters a report of `kind` opens with in `books`:
/// [`ledgerly_api::default_report_params`], except that a register opens by month, whose vouchers
/// Enter then opens ("The report displays a month-wise view",
/// <https://help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/>, read
/// 2026-12-21).
///
/// # Errors
/// [`NavError::Period`] when the company's financial year is not a valid period.
pub fn default_params(kind: ReportKind, books: &Books) -> Result<ReportParams, NavError> {
    let by_month = matches!(kind, ReportKind::Register(_));
    let mut params = ledgerly_api::default_report_params(kind, books)?;
    if by_month {
        params.columns = ledgerly_api::ColumnSpec::Monthly;
    }
    Ok(params)
}

/// A worker-mode report screen for `kind`: it asks the API worker for the report on its first
/// frame.
///
/// # Errors
/// [`NavError::Period`] for an invalid financial year, [`NavError::Setup`] if the screen cannot
/// be built.
pub fn report_screen(kind: ReportKind, books: &Books) -> Result<ReportViewScreen, NavError> {
    let params = default_params(kind, books)?;
    ReportViewScreen::worker(ReportSource::worker(params)).ok_or(NavError::Setup)
}

/// Whether a company is open (its worker runs or its books are loaded); the books may still be on
/// the way.
/// The payroll screen, opening the Masters tab's create form of `kind` (a palette row).
fn payroll_creating(
    ctx: &AppCtx,
    kind: crate::screens::payroll::PayMasterKind,
) -> Result<Box<dyn Screen>, NavError> {
    company_open(ctx, "Payroll").map(|()| {
        Box::new(crate::screens::payroll::PayrollScreen::creating(
            today(),
            kind,
        )) as Box<dyn Screen>
    })
}

fn company_open(ctx: &AppCtx, screen: &'static str) -> Result<(), NavError> {
    if ctx.api.is_some() || ctx.books.is_some() {
        Ok(())
    } else {
        Err(NavError::NoCompanyOpen(screen))
    }
}

/// The books of the open company.
fn books_of(ctx: &AppCtx) -> Result<&Books, NavError> {
    ctx.books.as_ref().ok_or(NavError::NoCompany)
}

/// The screen for a report menu entry or a report pick.
///
/// # Errors
/// [`NavError::NoCompany`] when no books are loaded, otherwise as [`report_screen`].
pub fn open_report(kind: ReportKind, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    Ok(Box::new(report_screen(kind, books_of(ctx)?)?))
}

/// The screen a palette pick opens.
///
/// # Errors
/// [`NavError::NotNavigation`] for a command or an assistant request (the host handles those),
/// [`NavError::Unsupported`] for a setting or a report with no key, [`NavError::BadKey`] for a key
/// this module did not write, [`NavError::NoCompany`] when no books are loaded,
/// [`NavError::VoucherNotFound`] for a voucher the books do not hold.
pub fn open_target(target: &PaletteTarget, ctx: &AppCtx) -> Result<Box<dyn Screen>, NavError> {
    match target {
        PaletteTarget::Command(_)
        | PaletteTarget::Run(_)
        | PaletteTarget::AiIntent(_)
        | PaletteTarget::Fill(_) => Err(NavError::NotNavigation),
        PaletteTarget::Report(key) => {
            if let Some(screen) = screen_for_key(key, ctx) {
                return screen;
            }
            let kind = report_from_key(key).ok_or_else(|| report_key_error(key))?;
            open_report(kind, ctx)
        }
        PaletteTarget::Master(key) => {
            if let Some(name) = new_ledger_name(key) {
                return Ok(Box::new(MastersScreen::creating_ledger(name)));
            }
            let id = parse_id(key, "ledger:").ok_or_else(|| NavError::BadKey(key.clone()))?;
            open_report(ReportKind::LedgerVouchers(LedgerId(id)), ctx)
        }
        PaletteTarget::Voucher(key) => {
            let id = parse_id(key, "voucher:").ok_or_else(|| NavError::BadKey(key.clone()))?;
            if !books_of(ctx)?.vouchers.contains_key(&VoucherId(id)) {
                return Err(NavError::VoucherNotFound(id));
            }
            Ok(Box::new(VoucherViewScreen::new(VoucherId(id))))
        }
        PaletteTarget::Setting(name) => Err(NavError::Unsupported {
            what: format!("opening the setting \"{name}\""),
            reason: "there is no settings screen yet".to_owned(),
        }),
    }
}

/// The error for a report key that names no report.
fn report_key_error(key: &str) -> NavError {
    match key.strip_prefix("unsupported-report:") {
        Some(title) => NavError::Unsupported {
            what: format!("the report \"{title}\""),
            reason: "the app cannot open it from a search result yet".to_owned(),
        },
        None => NavError::BadKey(key.to_owned()),
    }
}

/// A new sales invoice of the company's first active sales voucher type, dated `today`. Every
/// way in (F8 on Home, the sidebar's Sales row, the palette command) opens it here; it is
/// [`invoice_screen`] for [`BaseVoucherKind::Sales`].
///
/// # Errors
/// As [`invoice_screen`].
pub fn sales_screen(books: &Books, today: Date) -> Result<Box<dyn Screen>, NavError> {
    invoice_screen(books, BaseVoucherKind::Sales, today)
}

/// The screen a kind's key opens (round s37): with more than one active voucher type of `kind`,
/// the list of them to pick from ([`VoucherTypePickScreen`]), after the refusals that hold for
/// every type of the kind (a stock voucher in a company without inventory); otherwise what
/// `single` opens, the kind's only type, as before. "F8 (Sales) > select the POS voucher type"
/// (help.tallysolutions.com/point-of-sale-tally/, read 2026-12-06); the page does not say when the
/// list appears, so "more than one" is ours.
///
/// # Errors
/// [`NavError::Unsupported`] when the kind is refused for every type; otherwise what `single`
/// returns.
pub fn kind_screen(
    books: &Books,
    kind: BaseVoucherKind,
    single: impl FnOnce() -> Result<Box<dyn Screen>, NavError>,
) -> Result<Box<dyn Screen>, NavError> {
    let active = books
        .masters
        .voucher_types
        .values()
        .filter(|t| t.base == kind && t.active)
        .count();
    if active < 2 {
        return single();
    }
    if let Some(refusal) = kind_refusal(books, kind) {
        return Err(refusal);
    }
    Ok(Box::new(VoucherTypePickScreen::new(
        books,
        PickFor::Kind(kind),
    )))
}

/// F10, Other Vouchers: the list of every active voucher type that has an entry screen
/// ("Create Voucher > press F10 (Other Vouchers) > type or select the Stock Journal voucher
/// class", help.tallysolutions.com/inventory-entry-tally/, read 2026-12-06).
#[must_use]
pub fn other_vouchers_screen(books: &Books) -> Box<dyn Screen> {
    Box::new(VoucherTypePickScreen::new(books, PickFor::Other))
}

/// Why no type of `kind` can be entered in these books, if one holds for every type: stock
/// vouchers need a company that keeps inventory, as each stock screen's own `open` says.
fn kind_refusal(books: &Books, kind: BaseVoucherKind) -> Option<NavError> {
    let stock = match kind {
        BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => true,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal => false,
    };
    (stock && !books.company.features.inventory).then(|| NavError::Unsupported {
        what: format!("a new {kind:?} voucher"),
        reason: "the company does not keep inventory (F11)".to_owned(),
    })
}

/// A new voucher of the voucher type `id`, dated `today`, on its kind's entry screen: what the
/// list of voucher types opens on Enter.
///
/// # Errors
/// [`NavError::Unsupported`] when the type is not in the books or is inactive, its kind is refused
/// (as `kind_refusal` says), its kind has no entry screen (Memorandum, Reversing Journal), or the screen
/// cannot open it.
pub fn type_screen(
    books: &Books,
    id: ledgerly_core::VoucherTypeId,
    today: Date,
) -> Result<Box<dyn Screen>, NavError> {
    let Some(vt) = books.masters.voucher_types.get(&id).filter(|t| t.active) else {
        return Err(NavError::Unsupported {
            what: "a new voucher".to_owned(),
            reason: "the voucher type is not an active type of this company".to_owned(),
        });
    };
    if let Some(refusal) = kind_refusal(books, vt.base) {
        return Err(refusal);
    }
    let fy = FinancialYear {
        start: books.company.fy_start,
    };
    let note = |kind: NoteKind| -> Result<Box<dyn Screen>, NavError> {
        Ok(Box::new(
            StockNoteScreen::for_type(kind, vt.id, vt.name.clone(), fy, today)
                .numbered(vt.numbering.method)
                .for_company(&books.company),
        ))
    };
    match vt.base {
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote => {
            invoice_of_type(books, vt.id, format!("a new {}", vt.name), today)
        }
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal => match VoucherEntryScreen::open(books, vt.id, fy, today) {
            Ok(Outcome::Value(screen)) => Ok(Box::new(screen)),
            Ok(Outcome::Unsupported(u)) => Err(NavError::Unsupported {
                what: u.what,
                reason: u.reason,
            }),
            Err(e) => Err(NavError::Unsupported {
                what: format!("a new {}", vt.name),
                reason: e.to_string(),
            }),
        },
        BaseVoucherKind::StockJournal => Ok(Box::new(
            StockJournalScreen::for_type(vt.id, vt.name.clone(), fy, today)
                .numbered(vt.numbering.method),
        )),
        BaseVoucherKind::PhysicalStock => Ok(Box::new(
            PhysicalStockScreen::for_type(vt.id, vt.name.clone(), fy, today)
                .numbered(vt.numbering.method),
        )),
        BaseVoucherKind::DeliveryNote => note(NoteKind::DeliveryNote),
        BaseVoucherKind::ReceiptNote => note(NoteKind::ReceiptNote),
        BaseVoucherKind::RejectionIn => note(NoteKind::RejectionIn),
        BaseVoucherKind::RejectionOut => note(NoteKind::RejectionOut),
        BaseVoucherKind::SalesOrder => note(NoteKind::SalesOrder),
        BaseVoucherKind::PurchaseOrder => note(NoteKind::PurchaseOrder),
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal => {
            Err(NavError::Unsupported {
                what: format!("a new {}", vt.name),
                reason: "there is no entry screen for this type of voucher".to_owned(),
            })
        }
    }
}

/// A new invoice of the company's first active voucher type of `kind` (sales, purchase, credit
/// note or debit note), dated `today`. F9, Alt+F6 and Alt+F5 open purchase and the notes here.
///
/// A company that keeps inventory gets an item invoice. One that does not gets an accounting
/// invoice: ledgers under Particulars, the mode TallyPrime documents for a sale without stock
/// items (help.tallysolutions.com/sales-of-goods-services/, read 2026-11-23) and for a purchase of
/// services (help.tallysolutions.com/purchase-goods-and-services-tally/, read 2026-11-23).
/// Choosing the mode from Maintain Inventory is a product choice: the pages read are silent on
/// what that setting does to the mode.
///
/// # Errors
/// [`NavError::Unsupported`] when `kind` is not entered as an invoice, the company has no active
/// voucher type of that kind, or the screen cannot open it.
pub fn invoice_screen(
    books: &Books,
    kind: BaseVoucherKind,
    today: Date,
) -> Result<Box<dyn Screen>, NavError> {
    let what = format!("a new {kind:?} invoice");
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == kind && t.active)
        .map(|t| t.id)
        .ok_or_else(|| NavError::Unsupported {
            what: what.clone(),
            reason: "the company has no active voucher type of this kind".to_owned(),
        })?;
    invoice_of_type(books, id, what, today)
}

/// A new invoice of voucher type `id`, dated `today`; `what` names it in a refusal.
fn invoice_of_type(
    books: &Books,
    id: ledgerly_core::VoucherTypeId,
    what: String,
    today: Date,
) -> Result<Box<dyn Screen>, NavError> {
    let mode = if books.company.features.inventory {
        InvoiceMode::Item
    } else {
        InvoiceMode::Accounting
    };
    let fy = FinancialYear {
        start: books.company.fy_start,
    };
    match ItemInvoiceScreen::open_in(books, id, fy, today, mode) {
        Ok(Outcome::Value(screen)) => Ok(Box::new(screen)),
        Ok(Outcome::Unsupported(u)) => Err(NavError::Unsupported {
            what: u.what,
            reason: u.reason,
        }),
        Err(e) => Err(NavError::Unsupported {
            what,
            reason: e.to_string(),
        }),
    }
}
