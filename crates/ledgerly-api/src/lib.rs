//! Command and query facade used by the app, the CLI and the MCP server (card W1, Wave 2).
//!
//! The entry point is [`Api`]: [`Api::execute`] runs a [`Command`], [`Api::report`] runs a
//! [`ledgerly_reports::ReportParams`] and [`Api::search`] finds ledgers, vouchers, reports and
//! settings. Every figure comes from the engine or the report engines (spec section 4).

mod advance_print;
mod ai;
mod ai_cloud_bill;
mod ai_drafts;
mod ai_explain;
mod ai_features;
mod ai_purchase;
mod ai_settings;
mod analysis;
mod as_voucher;
mod ask_books;
mod backup;
mod balance;
mod bank;
mod bank_ai;
mod bank_details;
mod bank_overlap;
mod bank_rules;
mod bank_voucher;
mod bank_voucher_tds;
mod billed;
mod books_changed;
mod brs_statement;
mod budgets;
mod certificate;
mod challan_print;
mod cheque_print;
mod cheque_ranges;
mod command;
mod company_details;
mod company_vault;
mod composition;
mod copy_choice;
mod cost_class;
mod credit_limit;
#[cfg(test)]
mod damaged_settings_tests;
mod day_book_meta;
mod delete_voucher;
mod deleted_names;
mod delivery_address;
mod einvoice;
mod einvoice_export;
mod einvoice_exported;
mod einvoice_irn;
mod einvoice_report;
mod entry;
mod error;
mod events;
mod eway_bill;
mod eway_note;
pub mod facade;
mod filed_date_guard;
mod forex;
mod group_company;
mod gst;
mod gst_filing;
mod gstr1_filed;
mod gstr1_sections;
mod gstr1_table13;
mod gstr3b_answers;
mod gstr3b_earlier;
mod gstr3b_payment;
mod gstr9;
mod home;
#[cfg(test)]
mod import_cancel_tests;
mod import_watch;
mod insert_voucher;
mod interest;
mod invoice_forex;
mod invoice_settings;
mod itc_adjustment;
mod itc_draft;
pub mod lan;
mod maintenance;
mod manufacture;
mod migration_check;
mod msme;
mod new_company;
mod nudges;
mod optional_guard;
mod own_transfers;
mod paid_from;
mod party_docs;
mod party_terms;
pub mod password;
pub mod payroll;
pub mod plain_invoice;
mod prices;
mod print;
mod rcm_documents;
mod rcm_einvoice;
mod rcm_issued;
mod rcm_journal;
mod rcm_marks;
mod read_only;
mod received_in;
mod recon;
mod record_changed;
mod records_about;
mod registration;
mod registration_address;
mod registration_change;
mod registration_history;
mod repair;
mod repair_words;
mod repeats;
mod report;
mod return_against;
mod return_facts;
mod review;
mod rule42;
mod save_feedback;
mod scenarios;
mod schedule3;
mod search;
pub mod security;
pub mod shared;
mod sheet_import;
mod sign_in_guesses;
mod stock_gate;
mod stock_tracking;
mod taken_ids;
mod tally_file_import;
mod tally_import;
mod tally_xml_export;
mod tax_pick;
pub mod tds;
mod unpaid_bills;
pub mod update_check;
mod upgrade;
mod upi_setting;
mod users;
mod voucher_audit;
mod voucher_gst;

pub use ai::{AiLogEntry, AiTier};
pub use ai_drafts::{
    AI_CONFIDENCE_THRESHOLD_PERMILLE, Accepted, AiActivityEntry, AiDecision, AiDraft, AiLogRow,
    AiOutput, DraftEdits, NewAiDraft,
};
pub use interest::{INTEREST_PREFIX, InterestLedger};
pub use ledgerly_reports::in_currency::CurrencyStatement;
pub use msme::{MSME_BANK_RATE_KEY, MSME_SUPPLIER_PREFIX};
pub use paid_from::{PaidFrom, PaymentInstrument};
pub use party_terms::PartyTerms;
// The assistant's typed proposals, for the app (which reaches the assistant only through here).
pub use ai_cloud_bill::{CloudBillChoice, CloudBillConsent, CloudBillText};
pub use ai_explain::{ExplainRead, ExplanationFigures, ExplanationView};
pub use ai_features::{AiGate, BillRead, WordsRead};
pub use ai_purchase::{BillCheck, BillEdits, EarlierRead, ProposedBill, SAME_BILL, SameBill};
pub use ai_settings::{
    ANTHROPIC_MESSAGES_URL, AiSettings, CLOUD_FORMATS, CloudAssistant, CloudSettings,
    DEFAULT_BILL_MODEL, DEFAULT_WORDS_MODEL, KEY_SERVICE, KeyState, LOCAL_MODEL_FILE_KEY,
    cloud_model_for, cloud_request_url,
};
pub use ask_books::{AskAnswer, default_report_params, default_report_period};
pub use backup::{
    BACKUP_DATES_KEY, BACKUP_FOLDER_KEY, BACKUP_FREQUENCY_KEY, BACKUP_KEEP_KEY, BACKUP_METHOD_KEY,
    BACKUP_WEEKDAYS_KEY, BackupDays, BackupFrequency, BackupSettings, BackupTaken, DEFAULT_KEEP,
    MAX_KEEP, Restored, backup_chain, backup_method_from_word, backup_method_word,
    is_encrypted_backup, parse_backup_dates, restore_backup, restore_encrypted_backup,
};
pub use balance::BalanceChange;
pub use bank::{BalanceRefusal, balance_refusal};
pub use bank_ai::{AiBankMatch, BankAiAnswer};
pub use bank_details::{BankDetail, IncompleteBank, incomplete_banks};
pub use bank_overlap::{BookedLine, VoucherTitle};
pub use bank_voucher::{BankLineVoucher, BankVouchersMade};
pub use bank_voucher_tds::BankLineTds;
pub use books_changed::BooksChange;
pub use command::{Command, CommandResult, CreatedId, CurrencyCommand};
pub use composition::{
    cmp08_not_worked_out, cmp08_text, composition_category_from_stored, composition_category_stored,
};
pub use credit_limit::{
    CREDIT_POLICY_KEY, CREDIT_POST_DATED_PREFIX, CreditPolicy, CreditRefusal, CreditTermsRow,
    credit_text,
};
pub use delete_voucher::DeletionPreview;
pub use einvoice::{
    EXPORT_COUNTRY_CODE_KEY, EXPORT_PORT_CODE_KEY, EXPORT_SERVICE_PLACE_KEY,
    EXPORT_SHIPPING_BILL_DATE_KEY, EXPORT_SHIPPING_BILL_NO_KEY,
};
pub use einvoice_export::{EInvoiceExportResult, EInvoiceExportRow};
pub use einvoice_exported::EInvoiceExported;
pub use einvoice_irn::{
    BulkOutcome, EDocStatus, EwbStatus, IrpAnswer, IrpParseError, ist_time, parse_irp_response,
};
pub use einvoice_report::{EInvoiceReport, EInvoiceRow, EInvoiceSection};
pub use eway_bill::{EwbAnswer, EwbExtension, PartBJson, parse_ewb_response, portal_time};
pub use eway_note::{NOTE_SUB_SUPPLIES, NoteMovement};
pub use group_company::{
    BETWEEN_NOTE as GROUP_BETWEEN_NOTE, GROUP_FILE_EXTENSION, GroupCompany, GroupError,
    GroupExport, GroupFault, GroupMember, GroupRefusal, GroupReport, MemberFault, MemberLayout,
    MemberRefusal, TOTAL_LABEL as GROUP_TOTAL_LABEL,
};
pub use gst_filing::GstFiling;
pub use gstr9::{gstr9_text, gstr9_to_put_right};
pub use insert_voucher::{InsertionPreview, duplicate_in, duplicate_of};
pub use itc_adjustment::ItcAdjustmentDraft;
pub use ledgerly_assist::AssistError;
pub use ledgerly_assist::bill_file::{
    BillFileError, BillPage, MAX_FILE_BYTES, MAX_PDF_PAGES, PageContent, PageTurn, open_bill,
};
pub use ledgerly_assist::cloud::{
    CloudProvider, CloudRequest, CloudResponse, CloudTransport, KeyVault, KeyringStore,
    MemoryVault, UreqTransport,
};
pub use ledgerly_assist::ocr::{OcrLine, OcrOutput, RejectedField, state_of};
pub use ledgerly_assist::ocr_models::{
    BillOcr, ModelFetch, OCR_MODEL_FILES, OCRS_VERSION, OcrModelsError, OcrsReader, UreqModelFetch,
    download_ocr_models,
};
pub use ledgerly_assist::provider::{
    AiProvider, CloudModel, FIXED_ANSWERS_NAME, FixedAnswers, LocalModel, LocalModelFile,
    ProviderInfo, ProviderPlace, ProviderStatus,
};
pub use ledgerly_assist::review::{DraftField, NEEDS_REVIEW_PERMILLE, needs_review};
pub use ledgerly_assist::validate::DraftCheck;
pub use ledgerly_assist::validate::purchase::{
    EngineFigures, LineAmount, PrintedFigure, line_amount, printed_head, same_unit,
};
pub use ledgerly_assist::{
    DifferenceQuestion, Direction, DraftDiscount, DraftItem, DraftLine, MappingSuggestion,
    MatchSuggestion, Proposal, ReconExplanation, ReportQuery, SourceRef, Transcribed, VoucherDraft,
};
pub use ledgerly_engine::credit_limit::{CreditExcess, OverdueBill};
pub use ledgerly_engine::currency::DatedRates;
pub use ledgerly_gst::advance::{
    ADVANCE_DESCRIPTION_KEY, ADVANCE_GOODS_RATE_KEY, ADVANCE_KEY, ADVANCE_KEYS, ADVANCE_PLACE_KEY,
    AdvanceDetails, AdvanceRate,
};
pub use ledgerly_gst::advance_book::{AdvanceIssue, AdvanceRow, AdvanceTables, AdvanceTax};
pub use ledgerly_gst::composition::{
    Cmp08Amounts, Cmp08Layout, Cmp08Outward, Cmp08Working, CompositionCategory,
};
pub use ledgerly_gst::gstr1::{EcoIssue, EcoRow, EcoTables};
pub use ledgerly_gst::gstr1_amend::{
    AmendmentIssue, AmendmentTables, Amendments, FiledGstr1, LateDocument,
};
pub use ledgerly_gst::gstr3b_amend::EarlierReturns;
pub use ledgerly_gst::gstr9::{Gstr9Amounts, Gstr9Working, Table4Row, Table5Row, Table17Row};
pub use ledgerly_gst::itc_adjustment::{
    AdjustmentKind, AdjustmentReason, ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY,
};
pub use ledgerly_gst::itc_conditions::{
    AnnualCommonCredit, CommonCredit, CommonCreditInputs, ReavailedCredit, ReturnCycle,
    Rule37Reavail, UnpaidReversal,
};
pub use ledgerly_gst::own_supply::{RULE_28_KEY, Rule28Value};
pub use ledgerly_gst::recon2b::{
    DifferenceCause, DifferenceGaps, DocAmounts, ImsAction, MatchLevel, ReconState,
};
pub use ledgerly_gst::revoked_cancellation::{CreditLimit, ExtendedCredit};
pub use ledgerly_gst::rule42_report::{
    Rule42Marks, Rule42Month, Rule42Note, Rule42Year, Rule42YearRow,
};
pub use ledgerly_gst::rule42_text::{rule42_month_text, rule42_year_text};
pub use ledgerly_gst::unpaid_bills::{
    BillStatus, ReavailedBill, Reavailing, UnpaidBill, UnpaidBillsWorking,
};
pub use ledgerly_gst_formats::ewb::{
    SubSupplyType, TransMode, Transport as EwbTransport, VehicleType,
};
pub use ledgerly_gst_formats::gstr1::PORT_CODE_MAX_CHARS;
pub use ledgerly_model::edoc::{EwbCancelReason, EwbExtendReason, IrnCancelReason, IrnSource};
pub use ledgerly_model::{AiActivity, AiActivityKind, AiFeature, RegistrationCancellation};
pub use ledgerly_print::cheque::ChequeLayout;
pub use ledgerly_reports::budgets::{Budget, BudgetBasis, BudgetLine, BudgetTarget, CentreFigure};
pub use ledgerly_reports::cheque_register::ChequeRange;
pub use ledgerly_reports::trial_balance::LedgerClosing;
pub use ledgerly_stock::manufacture::{BomFill, Manufactured};
pub use ledgerly_stock::order_terms::OrderTerms;
pub use ledgerly_stock::orders::Outstanding as OrderOutstanding;
pub use ledgerly_stock::orders::PrecloseRequest;
pub use ledgerly_stock::positions::Position as StockPosition;
pub use ledgerly_stock::prices::{ListedPrice, PriceSource};
pub use ledgerly_stock::tracking::{Pending as TrackingPending, TrackingSide};
// Where the books stand, for a screen that keeps what it worked out on them (round s110).
pub use ledgerly_store::shared::Head as BooksHead;
pub use party_docs::{
    PartyDocKind, PartyDocParty, PartyDocRequest, PartyDocSkip, PartyDocSkipped, PartyDocWording,
    PartyDocWritten, PartyDocsRun, PartyDocsStop, PartySide,
};
pub use password::Password;
pub use rcm_einvoice::self_invoice_needs_irn;
pub use rcm_issued::{
    RcmCardStatus, RcmDocKind, RcmDocStatus, RcmIssued, RcmPaymentStatus, RcmWithdrawn,
};
pub use rcm_journal::{
    Head as RcmHead, HeadLedgers, RCM_ADJUSTMENT_KEY, RCM_PAYMENT_KEY, RcmJournal,
    RcmLedgerQuestion, RcmLedgers, RcmPosition, RcmSide,
};
pub use recon::{Gstr2bReconciliation, Gstr2bRow};
pub use record_changed::PriceListChange;
pub use registration::registration_question;
pub use scenarios::ScenarioMaster;
pub use users::{ADMINISTRATOR, UserAccount};
// Report types the app names when it builds and reads reports (card W7). The app depends on this
// crate only, so the report model is re-exported here instead of adding a manifest dependency.
pub use advance_print::{AdvanceVoucherKind, advance_voucher_choice};
pub use as_voucher::is_gst_tax_ledger;
pub use bank_rules::BankRuleSuggestion;
pub use brs_statement::{BrsLine, BrsStatement};
pub use certificate::{CERTIFICATE_TITLE, print_integrity_certificate};
pub use company_vault::{open_vault, verify_vault_file};
pub use copy_choice::copy_choices;
pub use day_book_meta::EntryOrigin;
pub use delivery_address::{
    DELIVERY_ADDRESS_KEY, DELIVERY_GSTIN_KEY, DELIVERY_NAME_KEY, DELIVERY_PIN_KEY,
    DELIVERY_PLACE_KEY, DELIVERY_STATE_KEY, URP, delivery_gstin, delivery_pin,
};
pub use entry::{ENTRY_FORM, EntriesSaved, EntryFile};
pub use error::ApiError;
pub use facade::Api;
pub use gst::{
    Bucket, BucketedVoucher, EcommercePays, Gstr1, Gstr1Return, Gstr3bTaxAmounts, Gstr3bWorking,
    HsnGap, HsnSplit, InterIntra, InterStateRecipient, InterStateSupply, InwardExemptSupplies,
    InwardReverseCharge, ItcReverseCharge, ItcTable4, RulePack,
};
pub use gstr1_filed::gstr1_amendments_text;
pub use gstr1_sections::{Gstr1Section, TaxableAgreement};
pub use gstr3b_answers::Gstr3bPaymentAnswers;
pub use gstr3b_payment::{Gstr3bPayment, HomeGst};
pub use home::{
    CUSTOMER_LATE_DAYS, CashAndBank, HomeFigures, LateBills, MonthSales, SUPPLIER_LATE_DAYS,
};
pub use invoice_settings::{InvoiceSettings, MAX_SIGNATORY_CHARS, MAX_TERMS_CHARS, invoice_banks};
pub use ledgerly_engine::bills::OpenBill;
pub use ledgerly_engine::cost_class::{CostClass, CostClassPart, split as split_by_cost_class};
pub use ledgerly_engine::upgrade::PredefinedStep;
pub use ledgerly_gst::classify::SUPPLY_OPTION_KEY;
pub use ledgerly_gst::compute::GstBreakup;
pub use ledgerly_gst::compute::NoTaxSupplier;
pub use ledgerly_gst::rcm::RcmPayable;
pub use ledgerly_gst::registration_type::type_word as registration_type_word;
pub use ledgerly_gst::setoff::{
    Rule86bAnswers, Rule86bEarlierMonths, Rule86bException, Rule86bStatus, SetOff,
    rule_86b_clause_f_in_force,
};
pub use ledgerly_model::{
    AdditionalCost, Address, BomLineKind, Books, Company, EntityKind, Features, JournalSide,
    LineRare, LineRareFields, NegativeStockPolicy, RareFields, Voucher, VoucherRare,
};
pub use ledgerly_print::copies::CopyLabel;
pub use ledgerly_print::logo::{Logo, MAX_LOGO_BYTES, MAX_LOGO_SIDE};
pub use ledgerly_print::pdf::RULE_46S_DECLARATION;
pub use ledgerly_print::pdf::{EDOC_QR_BOX, PageImage, PageItem, PageLayout, PrintedDocument};
pub use ledgerly_print::setup::{MAX_COPIES, PageSelection, Paper, PrintSetup};
pub use ledgerly_reports::analysis::{
    AnalysisDrill, AnalysisKind, drill_params as analysis_drill_params,
};
pub use ledgerly_reports::budget_columns::UNSHOWN as BUDGET_UNSHOWN;
pub use ledgerly_reports::layouts::{
    Columnar, ColumnarDetail, ColumnarPick, ReportLayout, RestColumns,
};
pub use ledgerly_reports::ledger::{BalanceExtreme, BalanceExtremes, highest_and_lowest};
pub use ledgerly_reports::outstanding::days_overdue;
pub use ledgerly_reports::params::{
    day_periods, half_year_periods, month_periods, quarter_periods, year_periods,
};
pub use ledgerly_reports::schedule3 as schedule3_form;
pub use ledgerly_reports::stock_summary::UNSHOWN as STOCK_UNSHOWN;
pub use ledgerly_reports::valuation_columns::{
    CURRENT_LABEL as VALUATION_CURRENT_LABEL, METHODS as VALUATION_METHODS,
    method_label as valuation_method_label, offered as valuation_columns_offered,
    stock_summary_offered as stock_valuation_columns_offered,
};
pub use ledgerly_reports::{
    AuditReportKind, Cell, ColumnHeader, ColumnSpec, Detail, DrillKey, ForexReport, Report,
    ReportFilter, ReportKind, ReportParams, ReportRow, RowKind,
};
pub use ledgerly_store::StoreError;
pub use ledgerly_store::backup::{
    BackupFile, BackupKind, BackupMethod, RebuildOutcome, RebuildReport,
};
pub use ledgerly_store::repair::{Listed, REPAIR_KEY, RepairRecord, Repaired};
pub use ledgerly_store::verify::{ChainProblem, VerifyReport};
pub use ledgerly_store::{RecoveryKey, VaultSecret, is_vault_file};
pub use registration_change::registration_change_duty;
pub use repair::{RepairOutcome, RepairRequest, repair_company};

/// The company record of the plain company file at `path`, read without changing the file (the
/// company switch names the files of the data folder with it).
///
/// # Errors
/// As [`ledgerly_store::SqliteStore::peek_company`]: an encrypted file, a file that is not a
/// company file, or one that cannot be read.
pub fn peek_company(path: &std::path::Path) -> Result<Company, StoreError> {
    ledgerly_store::SqliteStore::peek_company(path)
}
pub use import_watch::ImportWatch;
pub use ledgerly_engine::vouchers::DraftTotals;
pub use ledgerly_tally_bridge::file_export::LeftOut;
pub use ledgerly_tally_bridge::file_import::MasterBehaviour;
pub use ledgerly_tally_bridge::left_out::LeftOutVoucher;
pub use ledgerly_tally_bridge::migration_check::{FileCheck, MigrationCheck};
pub use ledgerly_tally_bridge::pull::{MASTER_PARTS, PartCount, PullCounts, PullWatch};
pub use maintenance::{VoucherCheck, verify_file};
pub use new_company::{CompanyRefusal, NewCompany};
pub use nudges::{
    DUPLICATE_NARRATION_KEY, DUPLICATE_WINDOW_KEY, DuplicatePayment, DuplicateRule, Gstr1Due,
    HomeNudges, MAX_DUPLICATE_WINDOW, PaymentRef, gstr1_next_due,
};
pub use plain_invoice::PlainInvoice;
pub use report::ExportFormat;
pub use return_against::{InvoicedAgainst, InvoicedLine};
pub use save_feedback::{SaveCheck, SaveVerdict, SavedVoucher, VoucherAction};
pub use search::{MatchedOn, SearchHit};
pub use sheet_import::{
    GroupColumns, InventoryColumns, LedgerGstColumns, MappingTemplate, MasterColumns, PlannedGroup,
    SHARED_TEMPLATES_FILE, SheetColumn, SheetException, SheetImportSummary, SheetMapping,
    SheetPlan, SheetRepeat, SheetRow, StockItemColumns, VoucherColumns, sheet_names,
};
pub use stock_gate::{STOCK_POLICY_KEY, StockBelowZero, StockRefusal, stock_text};
pub use tally_file_import::{
    BACKUP_FOLDER, FileImportSummary, ImportException, ImportNote, RepeatedVoucher,
    VoucherBehaviour, XmlImport,
};
pub use tally_import::{ImportSummary, PreparedImport, TallyCompanies};
pub use tally_xml_export::{MASTERS_FILE, VOUCHERS_FILE, XmlExportSummary};
pub use tax_pick::{
    MissingTaxLedger, TaxLedgerCandidate, TaxLedgerPicks, TaxLedgerQuestion, TaxPick,
    saved_tax_picks,
};
pub use upgrade::{APP_VERSION_KEY, UpgradeReport};
pub use voucher_audit::{ChangeKind, VoucherAudit, VoucherChange, VoucherDetail};
pub use voucher_gst::{EligibleItc, InvoiceGst, PartyBill, RateRow};

pub use ledgerly_bank::brs::Brs;
pub use ledgerly_bank::matcher::{Candidate, LineDirection, MatchRule};
pub use ledgerly_bank::statement::BankStatement;
pub use review::{
    DraftFigure, ReviewDraft, ReviewItem, ReviewQueue, ReviewSource, UnlistedSource, VoucherFacts,
    Waiting,
};
