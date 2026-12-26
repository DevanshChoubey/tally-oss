//! GST workspace. **Card U8** implements this module.
//!
//! Frozen interface (plan card U8):
//!
//! ```text
//! pub struct <Name>Screen { .. }
//! impl Screen for <Name>Screen { .. }
//! ```
//!
//! Here `<Name>` is `Gst`. The screen has three tabs numbered as the mock numbers them: GSTR-1 (key
//! `1`), GSTR-3B (key `2`) and 2B and IMS (key `3`). It opens on GSTR-1 when the
//! shell opens it ([`crate::shell::navigate::gst_screen`]).
//!
//! * **Exception buckets** (spec 6.3): Ready, Not relevant, Mismatch and Needs correction. Every
//!   item arrives with its bucket already decided by the engine; the screen never classifies a
//!   document itself. Counts are shown on the status tiles, which also filter the table. Enter
//!   opens the voucher to fix on top of the screen. [`GstScreen::take_reapply_request`] records a
//!   bulk re-apply for a host; no button is drawn while the shell does not take it
//!   (`design/PARITY-GAPS.md`). The drawing is in the `draw` module, laid out as the mock-v2
//!   GST screen.
//! * **2B and IMS table**: one row per supplier invoice. J and K (or the arrow keys) move the
//!   row, A accepts, R rejects, P marks pending, Enter opens the voucher. The engine's suggestion
//!   is shown beside the buttons but is never applied: an action exists only after the user
//!   presses a key or clicks a button on that row (spec 6.3 "user confirms every action"). The
//!   confirmed actions are handed to the host for the action file
//!   ([`GstScreen::confirmed_actions`], [`GstScreen::take_export_request`]); nothing is uploaded
//!   from here.
//!
//! Rule C4 (the UI never sums anything): every amount, including the difference column, is
//! supplied by the host from the engine. A missing amount shows as an em dash, never as `0.00`. The
//! only numbers the screen computes are counts of rows. The reconciliation, GSTR-1 and GSTR-3B
//! data arrive through [`GstScreen::set_recon`], [`GstScreen::set_gstr1`] and
//! [`GstScreen::set_gstr3b`] as a [`Feed`], so a return the engine cannot build yet is shown as
//! "Not supported yet" and never as an empty table.
//!
//! The types here are the screen's own view model. The matching engine (card G11) and the IMS file
//! format (card F3) are not wired in yet (Wave 2); [`ConfirmedAction`] carries what the action
//! file needs. Credit notes that may stay pending for one period (spec 6.3) are not modelled: a
//! row's `Pending` action is the user's choice, and the period rule is the engine's.

use crate::i18n::Tr;
use egui::{Key, Ui};
use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, Gstin, Paise, Period, StateCode, Unsupported, VoucherId};
use thiserror::Error;

use crate::{AppCtx, Screen, ScreenAction};

mod answers;
mod draw;
mod explain;
pub mod look;
mod worker;

pub use answers::PaymentAnswersForm;
pub use worker::{FigureRow, Figures};

// ---------------------------------------------------------------------------------------------
// View model
// ---------------------------------------------------------------------------------------------

/// The three tabs of the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GstTab {
    /// GSTR-1 (outward supplies).
    Gstr1,
    /// GSTR-3B (summary return).
    Gstr3b,
    /// GSTR-2B and IMS reconciliation.
    Reconciliation,
}

impl GstTab {
    /// Tab title in the words of `tr`. The form names stay in Latin letters.
    #[must_use]
    pub fn label_in(self, tr: &Tr) -> String {
        match self {
            GstTab::Gstr1 => "GSTR-1".to_owned(),
            GstTab::Gstr3b => "GSTR-3B".to_owned(),
            GstTab::Reconciliation => tr.t("gst.tab.reconciliation"),
        }
    }

    /// The tabs in display order (as in the mock).
    pub const ALL: [GstTab; 3] = [GstTab::Gstr1, GstTab::Gstr3b, GstTab::Reconciliation];

    /// Tab title.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            GstTab::Gstr1 => "GSTR-1",
            GstTab::Gstr3b => "GSTR-3B",
            GstTab::Reconciliation => "2B and IMS",
        }
    }

    /// The key that opens the tab (the mock's `1`, `2`, `3`).
    #[must_use]
    pub fn key(self) -> Key {
        match self {
            GstTab::Gstr1 => Key::Num1,
            GstTab::Gstr3b => Key::Num2,
            GstTab::Reconciliation => Key::Num3,
        }
    }

    /// The key as shown on the tab.
    #[must_use]
    pub fn key_hint(self) -> &'static str {
        match self {
            GstTab::Gstr1 => "1",
            GstTab::Gstr3b => "2",
            GstTab::Reconciliation => "3",
        }
    }
}

/// Exception bucket of a document on a return (spec 6.3). The engine decides the bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bucket {
    /// Ready to file.
    Ready,
    /// Does not belong on this return.
    NotRelevant,
    /// Books and portal disagree.
    Mismatch,
    /// The books need a fix before the document can be filed.
    NeedsCorrection,
}

impl Bucket {
    /// Chip label in the words of `tr`.
    #[must_use]
    pub fn label_in(self, tr: &Tr) -> String {
        match self {
            Bucket::Ready => tr.t("gst.bucket.ready"),
            Bucket::NotRelevant => tr.t("gst.bucket.not_relevant"),
            Bucket::Mismatch => tr.t("gst.bucket.mismatch"),
            Bucket::NeedsCorrection => tr.t("gst.bucket.needs_correction"),
        }
    }

    /// The buckets in display order.
    pub const ALL: [Bucket; 4] = [
        Bucket::Ready,
        Bucket::NotRelevant,
        Bucket::Mismatch,
        Bucket::NeedsCorrection,
    ];

    /// Chip label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Bucket::Ready => "Ready",
            Bucket::NotRelevant => "Not relevant",
            Bucket::Mismatch => "Mismatch",
            Bucket::NeedsCorrection => "Needs correction",
        }
    }
}

/// Data the host hands to the screen: not loaded, not supported, or loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feed<T> {
    /// The host has not supplied it yet.
    NotLoaded,
    /// The engine cannot produce it (rule A1); shown as such.
    Unsupported(Unsupported),
    /// The data.
    Loaded(T),
}

/// One exception on GSTR-1 or GSTR-3B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExceptionItem {
    /// The bucket the engine put it in.
    pub bucket: Bucket,
    /// Short title, for example a document number.
    pub title: String,
    /// What is wrong, or why it is fine.
    pub detail: String,
    /// The voucher to open to fix it, when there is one.
    pub voucher: Option<VoucherId>,
}

/// The user's (or the engine's suggested) IMS action on a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImsAction {
    /// Accept the document: its ITC counts this month.
    Accept,
    /// Reject the document.
    Reject,
    /// Leave it pending.
    Pending,
}

impl ImsAction {
    /// Button label in the words of `tr`.
    #[must_use]
    pub fn label_in(self, tr: &Tr) -> String {
        match self {
            ImsAction::Accept => tr.t("gst.ims.accept"),
            ImsAction::Reject => tr.t("gst.ims.reject"),
            ImsAction::Pending => tr.t("gst.ims.pending"),
        }
    }

    /// Past tense in the words of `tr`, for the notice line.
    #[must_use]
    pub fn past_in(self, tr: &Tr) -> String {
        match self {
            ImsAction::Accept => tr.t("gst.ims.past.accept"),
            ImsAction::Reject => tr.t("gst.ims.past.reject"),
            ImsAction::Pending => tr.t("gst.ims.past.pending"),
        }
    }

    /// The actions in display order.
    pub const ALL: [ImsAction; 3] = [ImsAction::Accept, ImsAction::Reject, ImsAction::Pending];

    /// Button label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            ImsAction::Accept => "Accept",
            ImsAction::Reject => "Reject",
            ImsAction::Pending => "Pending",
        }
    }

    /// Past tense, for the notice line.
    #[must_use]
    pub fn past(self) -> &'static str {
        match self {
            ImsAction::Accept => "accepted",
            ImsAction::Reject => "rejected",
            ImsAction::Pending => "left pending",
        }
    }

    /// The key that sets the action on the selected row (the mock's A, R, P).
    #[must_use]
    pub fn key(self) -> Key {
        match self {
            ImsAction::Accept => Key::A,
            ImsAction::Reject => Key::R,
            ImsAction::Pending => Key::P,
        }
    }
}

/// How a books invoice and a 2B line compare. The engine decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchState {
    /// Same supplier, number, date and values.
    Matched,
    /// The taxable value or tax differs.
    ValueDiffers,
    /// The date differs.
    DateDiffers,
    /// In 2B but not in the books.
    NotInBooks,
    /// In 2B and looks like a second copy of a booked invoice.
    PossibleDuplicate,
    /// In the books but the supplier has not filed it yet.
    NotIn2b,
    /// A voucher fits by number, but one side has no tax split, so nothing is compared.
    NotComparable,
}

impl MatchState {
    /// Label of the match column in the words of `tr`.
    #[must_use]
    pub fn label_in(self, tr: &Tr) -> String {
        match self {
            MatchState::Matched => tr.t("gst.match.matched"),
            MatchState::ValueDiffers => tr.t("gst.match.value_differs"),
            MatchState::DateDiffers => tr.t("gst.match.date_differs"),
            MatchState::NotInBooks => tr.t("gst.match.not_in_books"),
            MatchState::PossibleDuplicate => tr.t("gst.match.possible_duplicate"),
            MatchState::NotIn2b => tr.t("gst.match.not_in_2b"),
            MatchState::NotComparable => tr.t("gst.match.not_comparable"),
        }
    }

    /// Label of the match column.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            MatchState::Matched => "Matched",
            MatchState::ValueDiffers => "Value differs",
            MatchState::DateDiffers => "Date differs",
            MatchState::NotInBooks => "Not in books",
            MatchState::PossibleDuplicate => "Possible duplicate",
            MatchState::NotIn2b => "Not in 2B yet",
            MatchState::NotComparable => "Not comparable",
        }
    }

    /// `true` when the document is in GSTR-2B, so an IMS action can be set on it.
    #[must_use]
    pub fn in_2b(self) -> bool {
        match self {
            MatchState::Matched
            | MatchState::ValueDiffers
            | MatchState::DateDiffers
            | MatchState::NotInBooks
            | MatchState::PossibleDuplicate
            | MatchState::NotComparable => true,
            MatchState::NotIn2b => false,
        }
    }
}

/// One row of the 2B and IMS table. Every figure comes from the engine (rule C4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconRow {
    /// Supplier name.
    pub supplier: String,
    /// Supplier GSTIN.
    pub gstin: Gstin,
    /// Supplier's invoice number as printed.
    pub invoice_no: String,
    /// Date in the books, when the invoice is booked.
    pub books_date: Option<Date>,
    /// Date in GSTR-2B, when the invoice is in 2B.
    pub portal_date: Option<Date>,
    /// Taxable value in the books.
    pub taxable_books: Option<Paise>,
    /// Taxable value in 2B.
    pub taxable_2b: Option<Paise>,
    /// Tax in the books.
    pub tax_books: Option<Paise>,
    /// Tax in 2B.
    pub tax_2b: Option<Paise>,
    /// Tax in 2B less tax in the books, computed by the engine.
    pub difference: Option<Paise>,
    /// How the books and 2B compare.
    pub state: MatchState,
    /// The exception bucket.
    pub bucket: Bucket,
    /// The engine's suggested action. Never applied without the user.
    pub suggested: ImsAction,
    /// The purchase voucher in the books, when there is one.
    pub voucher: Option<VoucherId>,
    /// Taxable value plus tax in the books, from the engine (the mock's "Books" column).
    pub total_books: Option<Paise>,
    /// Taxable value plus tax in 2B, from the engine (the mock's "2B" column).
    pub total_2b: Option<Paise>,
    /// The action recorded in the company file for this document, when one was.
    pub stored_action: Option<ImsAction>,
    /// The match level the engine reached, as a word for the status badge (for example
    /// `Exact`, `Rule`), when it has one.
    pub level: Option<&'static str>,
    /// The 2B file marks the document reverse charge. Such records are not part of IMS (GSTN IMS
    /// FAQ 8 and 17), so the row is compared with the books but takes no IMS action.
    pub reverse_charge: bool,
}

impl ReconRow {
    /// `true` when the document is in 2B.
    #[must_use]
    pub fn in_2b(&self) -> bool {
        self.state.in_2b()
    }

    /// `true` when an IMS action can be set on this row: the document is in 2B and is not under
    /// reverse charge (reverse-charge records are not part of IMS, GSTN IMS FAQ 8 and 17).
    #[must_use]
    pub fn in_ims(&self) -> bool {
        self.in_2b() && !self.reverse_charge
    }

    /// The invoice dates as shown: the books date, and the 2B date when it differs.
    #[must_use]
    pub fn dates_text(&self) -> String {
        match (self.books_date, self.portal_date) {
            (Some(books), Some(portal)) if books != portal => format!(
                "{} (in 2B: {})",
                date_cell(Some(books)),
                date_cell(Some(portal))
            ),
            (Some(books), Some(_) | None) => date_cell(Some(books)),
            (None, Some(portal)) => format!("in 2B: {}", date_cell(Some(portal))),
            (None, None) => date_cell(None),
        }
    }
}

/// A date as every screen shows one (`1 Apr 2026`, UX review F-40), or
/// [`crate::ui::format::EMPTY`] when there is no date.
#[must_use]
pub fn date_cell(date: Option<Date>) -> String {
    match date {
        Some(d) => crate::ui::format::date(d),
        None => crate::ui::format::EMPTY.to_owned(),
    }
}

/// An amount with Indian grouping, or [`crate::ui::format::EMPTY`] when the engine gave no amount
/// (UX review F-37). A missing amount is never shown as `0.00`.
#[must_use]
pub fn amount_cell(amount: Option<Paise>) -> String {
    match amount {
        Some(p) => format_inr(p),
        None => crate::ui::format::EMPTY.to_owned(),
    }
}

/// The difference column: the same convention as every amount cell, so a missing difference
/// reads as an em dash beside the three amounts it is computed from.
#[must_use]
pub fn difference_cell(difference: Option<Paise>) -> String {
    amount_cell(difference)
}

/// An action the user confirmed, for the IMS action file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedAction {
    /// Supplier GSTIN.
    pub supplier_gstin: Gstin,
    /// Supplier's invoice number.
    pub invoice_no: String,
    /// The invoice date in 2B.
    pub portal_date: Option<Date>,
    /// What the user chose.
    pub action: ImsAction,
}

/// Why an IMS action could not be set.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ActionError {
    /// No reconciliation is loaded.
    #[error("the 2B and IMS reconciliation is not available, so there is nothing to act on")]
    NoReconciliation,
    /// The row does not exist.
    #[error("row {row} does not exist")]
    NoSuchRow {
        /// The row index asked for.
        row: usize,
    },
    /// The document is not in GSTR-2B.
    #[error(
        "{invoice_no} from {supplier} is not in 2B yet, so there is nothing to act on in IMS; ask the supplier to file"
    )]
    NotIn2b {
        /// Supplier name.
        supplier: String,
        /// Invoice number.
        invoice_no: String,
    },
    /// The period's GSTR-3B was marked filed, so its IMS actions are final.
    #[error("GSTR-3B for this period was filed on {filed_on}; its IMS actions are final")]
    Final {
        /// The day it was marked filed, as dd-mm-yyyy.
        filed_on: String,
    },
    /// The record is under reverse charge, which is not part of IMS (GSTN IMS FAQ 8 and 17).
    #[error(
        "{invoice_no} is under reverse charge, which is not part of IMS: no IMS action is recorded"
    )]
    ReverseCharge {
        /// Invoice number.
        invoice_no: String,
    },
}

/// A command from the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GstCmd {
    /// Show a tab.
    SwitchTab(GstTab),
    /// Next row (J, Down).
    Next,
    /// Previous row (K, Up).
    Prev,
    /// Set an IMS action on the selected row (A, R, P).
    Decide(ImsAction),
    /// Open the voucher of the selected row (Enter).
    Open,
    /// Leave the screen (Esc).
    Close,
    /// Export the GSTR-1 JSON (Ctrl+E).
    ExportJson,
    /// Open or close the return-period picker (Alt+F2).
    PickPeriod,
    /// Choose a 2B file to import (Ctrl+O).
    ImportFile,
    /// Ask the assistant to explain the selected record's value difference (X).
    Explain,
}

// ---------------------------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------------------------

/// A confirmed action keyed by supplier GSTIN and invoice number, so it can follow the row
/// across a refresh.
type RememberedAction = (Gstin, String, ImsAction);

/// The action remembered for a supplier GSTIN and invoice number, if any.
fn remembered_for(
    actions: &[RememberedAction],
    gstin: &Gstin,
    invoice_no: &str,
) -> Option<ImsAction> {
    actions
        .iter()
        .find(|(g, n, _)| g == gstin && n.as_str() == invoice_no)
        .map(|(_, _, action)| *action)
}

/// Whether the voucher table behind the GSTR-1 section table is unfolded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VoucherFold {
    /// Only the section table shows.
    Folded,
    /// The voucher table shows beneath it.
    Open,
}

/// The GST workspace screen.
#[derive(Debug)]
pub struct GstScreen {
    /// The strings of the language the user chose, set each frame from the app context.
    tr: Tr,
    period_label: String,
    own_gstin: Option<Gstin>,
    /// The state of the registration, named in the subtitle.
    state: Option<StateCode>,
    /// The company's GSTINs, when it has several (round s110): the screen shows one at a time.
    registrations: Vec<Gstin>,
    /// Those of them on composition now: their statement is on the CMP-08 screen (round s111).
    composition: Vec<Gstin>,
    /// The one of those just chosen: that screen takes this one's place.
    leave_for: Option<Gstin>,
    tab: GstTab,
    gstr1: Feed<Vec<ExceptionItem>>,
    gstr3b: Feed<Vec<ExceptionItem>>,
    recon: Feed<Vec<ReconRow>>,
    /// The name of the 2B file imported for the period; `None` when there is none.
    recon_file: Option<String>,
    /// The day GSTR-3B for the period was marked filed; the period's actions are final then.
    filed_on: Option<Date>,
    /// Why the last 2B file was refused (the mock's `recon-error`), until another is chosen.
    import_error: Option<String>,
    /// The user's confirmed action per reconciliation row, parallel to `recon`.
    decisions: Vec<Option<ImsAction>>,
    /// Confirmed actions kept while the reconciliation feed is not loaded, so that a refresh
    /// which fails does not erase them. Restored by the next loaded feed.
    held: Vec<RememberedAction>,
    bucket_filter: Option<Bucket>,
    open_only: bool,
    /// Position, in the visible list, of the selected row.
    focus: usize,
    scroll_pending: bool,
    notice: Option<String>,
    drill: Option<VoucherId>,
    reapply: Option<GstTab>,
    export: Option<Vec<ConfirmedAction>>,
    /// The GSTR-1 JSON built by the worker, with its file name, until the user saves it.
    export_json: Option<(String, String)>,
    revision: u64,
    /// The load from the API worker (see the `worker` module).
    run: worker::GstRun,
    /// Figures of the GSTR-1 tab, from the worker.
    figures1: Figures,
    /// The GSTR-1 section table, from the worker.
    sections: Vec<ledgerly_api::Gstr1Section>,
    /// Whether `sections` was supplied; a screen with no sections counts nothing.
    sections_loaded: bool,
    /// Whether the voucher table behind the section table is unfolded. Folded by default, as the
    /// mock shows the section table alone.
    vouchers: VoucherFold,
    /// The selected section of the GSTR-1 table (J / K), when the table is loaded.
    section_focus: usize,
    /// The vouchers the return holds back, in the return's order.
    held_vouchers: Vec<VoucherId>,
    /// Set when the user asked to fix the item master from the side card, until taken.
    fix_request: Option<FixRequest>,
    /// The engine's comparison of GSTR-1 with GSTR-3B table 3.1(a), as the line under the table.
    agreement: Option<String>,
    /// The financial year whose twelve months the period picker lists.
    year: Option<Period>,
    /// The GSTR-1 next due: the label of its period and the date.
    due: Option<(String, Date)>,
    /// How often the company files; quarterly (QRMP) returns are quarters (round s39).
    filing: ledgerly_api::GstFiling,
    /// The month highlighted in the open period picker, as an index into [`Self::months`].
    picker: Option<usize>,
    /// Figures of the GSTR-3B tab, from the worker.
    figures3b: Figures,
    /// The GSTR-3B table, from the worker.
    lines3b: Vec<look::Line3b>,
    /// The payment answers stored for the registration and month on show (round s70); `None`
    /// until they have been read, so a form never starts blank over answers that are stored.
    answers: Option<ledgerly_api::Gstr3bPaymentAnswers>,
    /// The payment answers form, while it is open (Alt+Y on GSTR-3B).
    answers_form: Option<answers::PaymentAnswersForm>,
    /// Esc on typed answers asks first.
    typed: crate::ui::leave::Typed,
    /// The stored answers the form opened with.
    answers_opened: ledgerly_api::Gstr3bPaymentAnswers,
    /// The AI tier the screen acts on, set each frame from the app context.
    ai_tier: Option<crate::AiTier>,
    /// The assistant's explanation of a record's value difference.
    explain: explain::Explain,
}

/// A fix the user asked for from the side card, until the host takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FixRequest {
    /// Open the item master, where an item's HSN is set.
    ItemMaster,
}

/// The screen's bucket for the engine's.
pub(super) fn section_bucket(b: ledgerly_api::Bucket) -> Bucket {
    match b {
        ledgerly_api::Bucket::Ready => Bucket::Ready,
        ledgerly_api::Bucket::NotRelevant => Bucket::NotRelevant,
        ledgerly_api::Bucket::Mismatch => Bucket::Mismatch,
        ledgerly_api::Bucket::NeedsCorrection => Bucket::NeedsCorrection,
    }
}

/// What a click in the table asks for, applied after the frame is drawn.
#[derive(Debug, Clone, Copy)]
enum UiEvent {
    Tab(GstTab),
    Filter(Option<Bucket>),
    Focus(usize),
    Section(usize),
    OpenSection(usize),
    Drill(usize),
    Decide(usize, ImsAction),
    ExportJson,
    ImportFile,
    MarkFiled,
    PeriodPicker,
    ChoosePeriod(usize),
    ChooseGstin(usize),
    ToggleVouchers,
    Explain(usize),
    ExplainDecide(bool),
    SaveAnswers,
    CloseAnswers,
}

impl GstScreen {
    /// A screen for one return period. The reconciliation tab is shown first, as in the mock.
    #[must_use]
    pub fn new(period_label: impl Into<String>, own_gstin: Option<Gstin>) -> Self {
        GstScreen {
            tr: Tr::default(),
            period_label: period_label.into(),
            own_gstin,
            state: None,
            registrations: Vec::new(),
            composition: Vec::new(),
            leave_for: None,
            tab: GstTab::Reconciliation,
            gstr1: Feed::NotLoaded,
            gstr3b: Feed::NotLoaded,
            recon: Feed::NotLoaded,
            recon_file: None,
            filed_on: None,
            import_error: None,
            decisions: Vec::new(),
            held: Vec::new(),
            bucket_filter: None,
            open_only: false,
            focus: 0,
            scroll_pending: false,
            notice: None,
            drill: None,
            reapply: None,
            export: None,
            export_json: None,
            revision: 0,
            run: worker::GstRun::default(),
            figures1: Figures::default(),
            sections: Vec::new(),
            sections_loaded: false,
            vouchers: VoucherFold::Folded,
            section_focus: 0,
            held_vouchers: Vec::new(),
            fix_request: None,
            agreement: None,
            year: None,
            due: None,
            filing: ledgerly_api::GstFiling::Monthly,
            picker: None,
            figures3b: Figures::default(),
            lines3b: Vec::new(),
            answers: None,
            answers_form: None,
            typed: crate::ui::leave::Typed::default(),
            answers_opened: ledgerly_api::Gstr3bPaymentAnswers::default(),
            ai_tier: None,
            explain: explain::Explain::default(),
        }
    }

    /// The same screen naming `state`, the state of the registration, in its subtitle.
    #[must_use]
    pub fn with_state(mut self, state: StateCode) -> Self {
        self.state = Some(state);
        self
    }

    /// The same screen with the financial year whose months the period picker (Alt+F2) lists.
    #[must_use]
    pub fn with_year(mut self, year: Period) -> Self {
        self.year = Some(year);
        self
    }

    /// The same screen saying when the GSTR-1 of the period it opens with is due (UX review F-41).
    #[must_use]
    pub fn with_due(mut self, due: Date) -> Self {
        self.due = Some((self.period_label.clone(), due));
        self
    }

    /// The same screen offering each GSTIN of `company`, when it has several (round s110).
    #[must_use]
    pub fn with_registrations(mut self, company: &ledgerly_model::Company) -> Self {
        if company.registrations.len() > 1 {
            self.registrations = company
                .registrations
                .iter()
                .map(|r| r.gstin.clone())
                .collect();
            let today = crate::shell::navigate::today();
            self.composition = company
                .registrations
                .iter()
                .filter(|r| r.composition_on(today))
                .map(|r| r.gstin.clone())
                .collect();
        }
        self
    }

    /// The GSTIN whose returns are shown.
    #[must_use]
    pub fn own_gstin(&self) -> Option<&Gstin> {
        self.own_gstin.as_ref()
    }

    /// Shows the returns of the registration at `at` of the list, for the month on show. The
    /// screen starts again, so nothing of the other registration stays on it; while a change is
    /// being saved for that one it does not move. For one on composition the CMP-08 screen opens
    /// instead.
    pub fn choose_registration(&mut self, at: usize) {
        let (Some(gstin), Some((_, shown))) =
            (self.registrations.get(at).cloned(), self.run_scope())
        else {
            return;
        };
        if self.own_gstin.as_ref() == Some(&gstin) {
            return;
        }
        if self.has_pending_changes() {
            self.notice = Some(self.tr.t("gst.gstin.busy"));
            return;
        }
        if self.composition.contains(&gstin) {
            self.leave_for = Some(gstin);
            return;
        }
        // The filing frequency is each registration's own: the month asked for is the last of the
        // period on show, and a quarterly filer's load widens it again.
        let month = shown
            .to()
            .replace_day(1)
            .ok()
            .and_then(|from| Period::new(from, shown.to()).ok())
            .unwrap_or(shown);
        let mut next = GstScreen::new(
            crate::shell::navigate::return_label(month),
            Some(gstin.clone()),
        );
        next.state = gstin.state();
        next.registrations = std::mem::take(&mut self.registrations);
        next.composition = std::mem::take(&mut self.composition);
        next.tr = self.tr.clone();
        next.year = self.year;
        next.due = self.due.take();
        next.ai_tier = self.ai_tier;
        next.revision = self.revision.wrapping_add(1);
        next.tab = self.tab;
        next.request_load(gstin, month);
        *self = next;
    }

    /// The tab on show.
    #[must_use]
    pub fn tab(&self) -> GstTab {
        self.tab
    }

    #[must_use]
    /// The line under the heading: the GSTIN, the state, the period and "monthly" (or
    /// "quarterly" for a quarterly filer, round s39), joined by middle dots as in the mock
    /// (index.html:1670). A part with no source is left out. The shell opens one calendar month
    /// ([`crate::shell::navigate::gst_return_period`]); a quarterly filer's load widens it to the
    /// quarter.
    pub fn subtitle(&self, _tr: &Tr) -> String {
        self.subtitle_with(if self.filing == ledgerly_api::GstFiling::Quarterly {
            "quarterly"
        } else {
            "monthly"
        })
    }

    /// The subtitle in the words of `tr` (the period word is `gst.monthly`).
    #[must_use]
    pub fn subtitle_in(&self, tr: &Tr) -> String {
        self.subtitle_with(&tr.t(if self.filing == ledgerly_api::GstFiling::Quarterly {
            "gst.quarterly"
        } else {
            "gst.monthly"
        }))
    }

    /// The subtitle with the period word `monthly` given by the caller.
    fn subtitle_with(&self, monthly: &str) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(g) = &self.own_gstin {
            parts.push(g.to_string());
        }
        if let Some(state) = self.state {
            parts.push(state.name().to_owned());
        }
        parts.push(self.period_label.clone());
        parts.push(monthly.to_owned());
        if let Some((_, due)) = self
            .due
            .as_ref()
            .filter(|(label, _)| *label == self.period_label && self.tab == GstTab::Gstr1)
        {
            parts.push(
                self.tr
                    .tf("gst.due", &[("date", &crate::ui::format::date(*due))]),
            );
        }
        parts.join(" \u{00B7} ")
    }

    /// The GSTR-3B table's lines, as the engine's working and payment of tax gave them; empty
    /// until they are loaded.
    #[must_use]
    pub fn gstr3b_lines(&self) -> &[look::Line3b] {
        &self.lines3b
    }

    /// The GSTR-3B "Read this before filing" lines, in this screen's language.
    #[must_use]
    pub fn gstr3b_notes(&self) -> Vec<String> {
        draw::gstr3b_notes(&self.tr, self.opening_given())
    }

    /// The reconciliation rows on show, as the engine gave them; empty until they are loaded.
    #[must_use]
    pub fn recon_rows(&self) -> &[ReconRow] {
        match &self.recon {
            Feed::Loaded(rows) => rows,
            Feed::NotLoaded | Feed::Unsupported(_) => &[],
        }
    }

    /// The name of the 2B file imported for the period, `None` when none was.
    #[must_use]
    pub fn recon_file(&self) -> Option<&str> {
        self.recon_file.as_deref()
    }

    /// The day GSTR-3B for the period was marked filed, `None` when it was not.
    #[must_use]
    pub fn filed_on(&self) -> Option<Date> {
        self.filed_on
    }

    /// Why the last 2B file was refused, `None` when none was or another was chosen since.
    #[must_use]
    pub fn import_error(&self) -> Option<&str> {
        self.import_error.as_deref()
    }

    /// The message under the table, when there is one.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Counts the changes to the confirmed actions. The host recomputes GSTR-3B when it changes.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    // ---- data from the host ------------------------------------------------------------------

    /// Supplies the GSTR-1 exceptions.
    pub fn set_gstr1(&mut self, feed: Feed<Vec<ExceptionItem>>) {
        self.gstr1 = feed;
        self.clamp_focus();
    }

    /// Supplies the GSTR-1 section table (one row per table of the return).
    pub fn set_sections(&mut self, sections: Vec<ledgerly_api::Gstr1Section>) {
        self.sections = sections;
        self.sections_loaded = true;
        self.section_focus = self
            .section_focus
            .min(self.sections.len().saturating_sub(1));
    }

    /// Supplies the vouchers the return holds back (the last row of the section table).
    pub fn set_held(&mut self, held: Vec<VoucherId>) {
        self.held_vouchers = held;
    }

    /// Whether the voucher table behind the section table is unfolded.
    #[must_use]
    pub fn vouchers_shown(&self) -> bool {
        self.vouchers == VoucherFold::Open
    }

    /// Unfolds or folds the voucher table behind the section table.
    pub fn show_vouchers(&mut self, open: bool) {
        self.vouchers = if open {
            VoucherFold::Open
        } else {
            VoucherFold::Folded
        };
    }

    /// Forgets the GSTR-1 section table (the return could not be built).
    pub fn clear_sections(&mut self) {
        self.sections = Vec::new();
        self.held_vouchers = Vec::new();
        self.sections_loaded = false;
        self.section_focus = 0;
        self.agreement = None;
    }

    /// The line under the section table comparing GSTR-1 with GSTR-3B, when both were built.
    #[must_use]
    pub fn agreement_line(&self) -> Option<&str> {
        self.agreement.as_deref()
    }

    /// The engine's notes on tables that are ready, one line each under the section table: what
    /// the table leaves out and the user must add. A table that needs correction says why in the
    /// side card instead.
    #[must_use]
    pub fn section_notes(&self) -> Vec<String> {
        self.sections
            .iter()
            .filter(|s| s.code != "held" && s.status != ledgerly_api::Bucket::NeedsCorrection)
            .filter_map(|s| {
                let note = s.note.as_ref()?;
                Some(format!("{} {}: {note}", s.code, crate::i18n::lit(s.name)))
            })
            .collect()
    }

    /// Whether J / K / Enter act on the section table: the GSTR-1 tab with a table loaded.
    fn sections_active(&self) -> bool {
        self.tab == GstTab::Gstr1 && self.sections_loaded && !self.sections.is_empty()
    }

    /// The selected section of the GSTR-1 table.
    #[must_use]
    pub fn selected_section(&self) -> Option<&ledgerly_api::Gstr1Section> {
        if !self.sections_loaded {
            return None;
        }
        self.sections.get(self.section_focus)
    }

    /// Whether the selected section is one whose table is short of data the user can supply:
    /// a section the engine marked `NeedsCorrection` that is a table of the form, not the row
    /// of held-back vouchers.
    fn selected_needs_correction(&self) -> Option<&ledgerly_api::Gstr1Section> {
        self.selected_section()
            .filter(|s| s.code != "held" && s.status == ledgerly_api::Bucket::NeedsCorrection)
    }

    /// The title of the card beside the section table: what is wrong with the selected section
    /// ("HSN summary needs correction", as the mock's `gstr1-correction` state), the held-back
    /// vouchers, or "What happens next".
    #[must_use]
    pub fn side_card_title(&self) -> String {
        if let Some(section) = self.selected_needs_correction() {
            return crate::i18n::tf(
                "s110.say.section_needs",
                &[("section", &crate::i18n::lit(section.name))],
            );
        }
        match self.selected_section() {
            Some(s) if s.code == "held" => crate::i18n::lit("Vouchers held back"),
            Some(_) | None => crate::i18n::lit("What happens next"),
        }
    }

    /// The engine's reason for the selected section's status, when it gave one.
    #[must_use]
    pub fn side_card_reason(&self) -> Option<&str> {
        self.selected_needs_correction()?.note.as_deref()
    }

    /// Whether the side card offers "Fix the item master": Table 12 is short of an item's HSN or
    /// its unit's code. Any other reason (a debit note's, a ledger line's) is not in the item
    /// master, so when its voucher is known the card offers the voucher instead.
    #[must_use]
    pub fn side_card_offers_the_item_master(&self) -> bool {
        self.selected_needs_correction()
            .is_some_and(|s| s.code == "12")
            && self.voucher_to_fix().is_none()
    }

    /// The voucher Enter opens to fix the selected section: the first voucher held back on the
    /// "held" row, or the one whose reason the section gives when that reason is not about a
    /// stock item or a unit. `None` when no voucher is known or the fix is in the item master.
    #[must_use]
    pub fn voucher_to_fix(&self) -> Option<VoucherId> {
        let section = self.selected_section()?;
        if section.code == "held" {
            return self.held_vouchers.first().copied();
        }
        let reason = self.side_card_reason()?;
        // The engine's own sentences (`hsn_facts` of the GST crate) begin with what is short.
        if ["item `", "unit `"].iter().any(|s| reason.starts_with(s)) {
            return None;
        }
        let Feed::Loaded(items) = &self.gstr1 else {
            return None;
        };
        items
            .iter()
            .find(|i| i.bucket == Bucket::NeedsCorrection && i.detail == reason)
            .and_then(|i| i.voucher)
    }

    /// Whether the user asked to fix the item master, once.
    pub fn take_fix_item_master_request(&mut self) -> bool {
        self.fix_request.take().is_some()
    }

    // ---- the return period -------------------------------------------------------------------

    /// The twelve calendar months of the financial year, in order. Empty with no year set.
    fn months(&self) -> Vec<Period> {
        let Some(year) = self.year else {
            return Vec::new();
        };
        if self.filing == ledgerly_api::GstFiling::Quarterly {
            return quarters_of(year);
        }
        let (mut y, mut m) = (year.from().year(), year.from().month());
        let mut out = Vec::with_capacity(12);
        for _ in 0..12 {
            let last = time::util::days_in_month(m, y);
            let (Ok(from), Ok(to)) = (
                Date::from_calendar_date(y, m, 1),
                Date::from_calendar_date(y, m, last),
            ) else {
                break;
            };
            if let Ok(period) = Period::new(from, to) {
                out.push(period);
            }
            if m == time::Month::December {
                y = y.saturating_add(1);
            }
            m = m.next();
        }
        out
    }

    /// Whether the period picker is open.
    #[must_use]
    pub fn period_picker_open(&self) -> bool {
        self.picker.is_some()
    }

    /// The months the open picker lists, as the period button reads them.
    #[must_use]
    pub fn picker_labels(&self) -> Vec<String> {
        self.months()
            .into_iter()
            .map(crate::shell::navigate::return_label)
            .collect()
    }

    /// The month highlighted in the open picker.
    #[must_use]
    pub fn picker_selected_label(&self) -> Option<String> {
        let months = self.months();
        let at = self.picker?;
        months
            .get(at)
            .copied()
            .map(crate::shell::navigate::return_label)
    }

    /// The return period last asked for from the worker.
    #[must_use]
    pub fn requested_period(&self) -> Option<Period> {
        self.run.requested_period()
    }

    /// Opens the picker on the month on show, or says it cannot.
    fn open_picker(&mut self) {
        let months = self.months();
        if months.is_empty() {
            self.notice = Some(
                "This screen does not know the financial year, so it cannot list its months."
                    .to_owned(),
            );
            return;
        }
        let shown = self.requested_period();
        let at = months
            .iter()
            .position(|m| Some(*m) == shown)
            .or_else(|| {
                months
                    .iter()
                    .position(|m| crate::shell::navigate::return_label(*m) == self.period_label)
            })
            .unwrap_or(0);
        self.picker = Some(at);
    }

    /// Keys while the picker is open: J / K move, Enter chooses, Esc and Alt+F2 close.
    fn picker_key(&mut self, cmd: GstCmd) {
        let Some(at) = self.picker else {
            return;
        };
        let last = self.months().len().saturating_sub(1);
        match cmd {
            GstCmd::Next => self.picker = Some(at.saturating_add(1).min(last)),
            GstCmd::Prev => self.picker = Some(at.saturating_sub(1)),
            GstCmd::Open => self.choose_period(at),
            GstCmd::Close | GstCmd::PickPeriod => self.picker = None,
            GstCmd::SwitchTab(_)
            | GstCmd::Decide(_)
            | GstCmd::ExportJson
            | GstCmd::ImportFile
            | GstCmd::Explain => {}
        }
    }

    /// Shows `month` (an index into the picker's list) and reloads the return for it. Nothing of
    /// the old month stays on screen while the new one loads.
    fn choose_period(&mut self, month: usize) {
        self.picker = None;
        let Some(period) = self.months().get(month).copied() else {
            return;
        };
        let Some(gstin) = self.own_gstin.clone() else {
            self.notice = Some(crate::i18n::lit(
                "No GSTIN is known, so no return can be loaded.",
            ));
            return;
        };
        self.period_label = crate::shell::navigate::return_label(period);
        self.gstr1 = Feed::NotLoaded;
        self.gstr3b = Feed::NotLoaded;
        self.recon = Feed::NotLoaded;
        self.recon_file = None;
        self.filed_on = None;
        self.import_error = None;
        self.clear_sections();
        self.figures1 = Figures::default();
        self.figures3b = Figures::default();
        self.lines3b = Vec::new();
        self.focus = 0;
        self.bucket_filter = None;
        self.run.clear_answer();
        self.request_load(gstin, period);
    }

    fn open_section(&mut self) {
        if self.side_card_offers_the_item_master() {
            self.fix_request = Some(FixRequest::ItemMaster);
        } else if let Some(voucher) = self.voucher_to_fix() {
            self.drill = Some(voucher);
        } else if self.selected_needs_correction().is_some() {
            // The engine marked the section, so Enter never says there is nothing to fix.
            self.notice = Some(match self.side_card_reason() {
                Some(reason) => crate::i18n::tf("s110.say.section_reason", &[("reason", reason)]),
                None => crate::i18n::t("s110.say.section_no_reason"),
            });
        } else if self.selected_section().is_some() {
            self.notice = Some(crate::i18n::lit("Nothing to fix in this section."));
        }
    }

    /// Number of sections of the GSTR-1 table with this status, or `None` when no table is
    /// loaded. The tiles of the GSTR-1 tab show these counts, as the mock's do.
    #[must_use]
    pub fn section_count(&self, bucket: Bucket) -> Option<usize> {
        if !self.sections_loaded {
            return None;
        }
        Some(
            self.sections
                .iter()
                .filter(|s| section_bucket(s.status) == bucket)
                .count(),
        )
    }

    /// Supplies the GSTR-3B exceptions.
    pub fn set_gstr3b(&mut self, feed: Feed<Vec<ExceptionItem>>) {
        self.gstr3b = feed;
        self.clamp_focus();
    }

    /// Supplies the reconciliation rows. Actions the user already confirmed are kept for rows
    /// with the same supplier GSTIN and invoice number that are still in 2B and part of IMS. A
    /// confirmed action with no such row any more is dropped and the notice says so.
    ///
    /// A feed that is not loaded ([`Feed::NotLoaded`] or [`Feed::Unsupported`]) drops nothing: the
    /// confirmed actions are held and the next loaded feed restores the ones whose rows are
    /// still in 2B. The notice names only the real cause (a row that left 2B), never a feed that
    /// merely failed to load.
    pub fn set_recon(&mut self, feed: Feed<Vec<ReconRow>>) {
        let before = self.remembered_actions();
        match &feed {
            Feed::Loaded(rows) => {
                self.decisions = rows
                    .iter()
                    .map(|row| {
                        if row.in_ims() {
                            remembered_for(&before, &row.gstin, &row.invoice_no)
                                .or(row.stored_action)
                        } else {
                            None
                        }
                    })
                    .collect();
                self.held.clear();
            }
            Feed::NotLoaded | Feed::Unsupported(_) => {
                self.decisions.clear();
                self.held.clone_from(&before);
            }
        }
        self.recon = feed;
        let after = self.remembered_actions();
        if before.len() > after.len() {
            let dropped = before.len().saturating_sub(after.len()).to_string();
            self.notice = Some(
                self.tr
                    .tf("gst.notice.dropped", &[("count", dropped.as_str())]),
            );
        }
        if before != after {
            self.bump();
        }
        self.clamp_focus();
    }

    /// Every action the user has confirmed, by supplier GSTIN and invoice number. While the
    /// reconciliation is loaded these come from its rows; otherwise they are the held actions.
    fn remembered_actions(&self) -> Vec<RememberedAction> {
        match &self.recon {
            Feed::Loaded(rows) => rows
                .iter()
                .zip(self.decisions.iter())
                .filter_map(|(row, decision)| {
                    decision.map(|action| (row.gstin.clone(), row.invoice_no.clone(), action))
                })
                .collect(),
            Feed::NotLoaded | Feed::Unsupported(_) => self.held.clone(),
        }
    }

    // ---- counts ------------------------------------------------------------------------------

    fn buckets(&self, tab: GstTab) -> Option<Vec<Bucket>> {
        match tab {
            GstTab::Gstr1 => exception_buckets(&self.gstr1),
            GstTab::Gstr3b => exception_buckets(&self.gstr3b),
            GstTab::Reconciliation => match &self.recon {
                Feed::Loaded(rows) => Some(rows.iter().map(|r| r.bucket).collect()),
                Feed::NotLoaded | Feed::Unsupported(_) => None,
            },
        }
    }

    /// Number of documents on a tab, or `None` when the tab has no data.
    #[must_use]
    pub fn item_count(&self, tab: GstTab) -> Option<usize> {
        self.buckets(tab).map(|b| b.len())
    }

    /// Number of documents in a bucket on a tab, or `None` when the tab has no data.
    #[must_use]
    pub fn bucket_count(&self, tab: GstTab, bucket: Bucket) -> Option<usize> {
        self.buckets(tab)
            .map(|b| b.iter().filter(|x| **x == bucket).count())
    }

    /// Reconciliation rows in 2B that still need the user: no action yet, or Pending. This is the
    /// "IMS actions still open" count of the mock.
    #[must_use]
    pub fn open_count(&self) -> usize {
        let Feed::Loaded(rows) = &self.recon else {
            return 0;
        };
        rows.iter()
            .enumerate()
            .filter(|(i, row)| is_open(row, self.decision(*i)))
            .count()
    }

    // ---- rows on show ------------------------------------------------------------------------

    fn visible_exceptions(&self, feed: &Feed<Vec<ExceptionItem>>) -> Vec<usize> {
        let Feed::Loaded(items) = feed else {
            return Vec::new();
        };
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.bucket_filter.is_none_or(|b| item.bucket == b))
            .map(|(i, _)| i)
            .collect()
    }

    fn visible_recon(&self) -> Vec<usize> {
        let Feed::Loaded(rows) = &self.recon else {
            return Vec::new();
        };
        rows.iter()
            .enumerate()
            .filter(|(i, row)| {
                self.bucket_filter.is_none_or(|b| row.bucket == b)
                    && (!self.open_only || is_open(row, self.decision(*i)))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Indices (into the tab's data) of the rows the filters leave on show, in order.
    #[must_use]
    pub fn visible_indices(&self) -> Vec<usize> {
        match self.tab {
            GstTab::Gstr1 => self.visible_exceptions(&self.gstr1),
            GstTab::Gstr3b => self.visible_exceptions(&self.gstr3b),
            GstTab::Reconciliation => self.visible_recon(),
        }
    }

    /// Index (into the tab's data) of the selected row.
    #[must_use]
    pub fn focused_index(&self) -> Option<usize> {
        self.visible_indices().get(self.focus).copied()
    }

    fn clamp_focus(&mut self) {
        let last = self.visible_indices().len().saturating_sub(1);
        self.focus = self.focus.min(last);
    }

    /// Selects the next row (J). Stops at the last row.
    pub fn focus_next(&mut self) {
        if self.sections_active() {
            let last = self.sections.len().saturating_sub(1);
            self.section_focus = self.section_focus.saturating_add(1).min(last);
            return;
        }
        let last = self.visible_indices().len().saturating_sub(1);
        self.focus = self.focus.saturating_add(1).min(last);
        self.scroll_pending = true;
    }

    /// Selects the previous row (K). Stops at the first row.
    pub fn focus_prev(&mut self) {
        if self.sections_active() {
            self.section_focus = self.section_focus.saturating_sub(1);
            return;
        }
        self.focus = self.focus.saturating_sub(1);
        self.scroll_pending = true;
    }

    /// Shows a tab. The selection returns to the first row.
    pub fn switch_tab(&mut self, tab: GstTab) {
        if self.tab != tab {
            self.tab = tab;
            self.focus = 0;
            self.scroll_pending = true;
        }
    }

    /// Filters the tab by bucket (`None` shows every bucket).
    pub fn set_bucket_filter(&mut self, bucket: Option<Bucket>) {
        self.bucket_filter = bucket;
        self.focus = 0;
    }

    /// The bucket filter on show.
    #[must_use]
    pub fn bucket_filter(&self) -> Option<Bucket> {
        self.bucket_filter
    }

    /// Shows only reconciliation rows that still need an action.
    pub fn set_open_only(&mut self, open_only: bool) {
        self.open_only = open_only;
        self.focus = 0;
    }

    // ---- IMS actions -------------------------------------------------------------------------

    /// The action the user confirmed on a reconciliation row, if any.
    #[must_use]
    pub fn decision(&self, row: usize) -> Option<ImsAction> {
        self.decisions.get(row).copied().flatten()
    }

    fn bump(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    /// Records the user's action on a reconciliation row.
    ///
    /// # Errors
    /// [`ActionError::NoReconciliation`] when no reconciliation is loaded,
    /// [`ActionError::NoSuchRow`] for a row that does not exist, [`ActionError::NotIn2b`] for a
    /// document the supplier has not filed and [`ActionError::ReverseCharge`] for a record under
    /// reverse charge, which IMS does not hold (nothing is recorded in any of these cases).
    pub fn decide(&mut self, row: usize, action: ImsAction) -> Result<(), ActionError> {
        let Feed::Loaded(rows) = &self.recon else {
            return Err(ActionError::NoReconciliation);
        };
        let Some(r) = rows.get(row) else {
            return Err(ActionError::NoSuchRow { row });
        };
        if let Some(filed) = self.filed_on {
            return Err(ActionError::Final {
                filed_on: date_cell(Some(filed)),
            });
        }
        if !r.in_2b() {
            return Err(ActionError::NotIn2b {
                supplier: r.supplier.clone(),
                invoice_no: r.invoice_no.clone(),
            });
        }
        if r.reverse_charge {
            return Err(ActionError::ReverseCharge {
                invoice_no: r.invoice_no.clone(),
            });
        }
        let Some(slot) = self.decisions.get_mut(row) else {
            return Err(ActionError::NoSuchRow { row });
        };
        if *slot != Some(action) {
            *slot = Some(action);
            self.run
                .queue_action(r.gstin.clone(), r.invoice_no.clone(), action);
            self.bump();
        }
        self.clamp_focus();
        Ok(())
    }

    /// The actions the user confirmed, in row order. Rows without a confirmed action are left out:
    /// a suggestion alone is never exported.
    #[must_use]
    pub fn confirmed_actions(&self) -> Vec<ConfirmedAction> {
        let Feed::Loaded(rows) = &self.recon else {
            return Vec::new();
        };
        rows.iter()
            .zip(self.decisions.iter())
            .filter_map(|(row, decision)| {
                decision.map(|action| ConfirmedAction {
                    supplier_gstin: row.gstin.clone(),
                    invoice_no: row.invoice_no.clone(),
                    portal_date: row.portal_date,
                    action,
                })
            })
            .collect()
    }

    // ---- requests to the host ----------------------------------------------------------------

    /// The voucher the user asked to open (Enter or double click), once.
    pub fn take_drill_request(&mut self) -> Option<VoucherId> {
        self.drill.take()
    }

    /// The tab on which the user asked to re-apply masters in bulk, once.
    pub fn take_reapply_request(&mut self) -> Option<GstTab> {
        self.reapply.take()
    }

    /// The confirmed actions at the moment the user asked for the action file, once.
    pub fn take_export_request(&mut self) -> Option<Vec<ConfirmedAction>> {
        self.export.take()
    }

    /// Records a bulk "re-apply masters" request for the tab on show (the button does the same).
    pub fn request_reapply(&mut self) {
        self.reapply = Some(self.tab);
    }

    /// Asks for the IMS action file (the button does the same). With no confirmed action there is
    /// nothing to export: no request is made and the notice says so.
    pub fn request_export(&mut self) {
        let actions = self.confirmed_actions();
        if actions.is_empty() {
            self.notice = Some(self.tr.t("gst.notice.nothing_to_export"));
        } else {
            self.export = Some(actions);
        }
    }

    /// Asks for the GSTR-1 JSON, or says why it cannot be asked for yet (the reason is in
    /// [`GstScreen::export_blocked_reason`]).
    fn request_json_export(&mut self) {
        match self.export_blocked_reason() {
            Some(reason) => self.notice = Some(reason),
            None => self.request_json(),
        }
    }

    // ---- commands ----------------------------------------------------------------------------

    fn decide_with_notice(&mut self, row: usize, action: ImsAction) {
        match self.decide(row, action) {
            Ok(()) => {
                let invoice = match &self.recon {
                    Feed::Loaded(rows) => rows.get(row).map(|r| r.invoice_no.clone()),
                    Feed::NotLoaded | Feed::Unsupported(_) => None,
                };
                let kept = if self.run.has_scope() {
                    "Saved in your company file"
                } else {
                    "Saved here only"
                };
                self.notice = Some(format!(
                    "{}: {}. {kept}; nothing is uploaded to IMS.",
                    invoice.unwrap_or_default(),
                    action.past()
                ));
            }
            Err(e) => self.notice = Some(e.to_string()),
        }
    }

    /// Whether the assistant may explain records here: its tier is on and the period is open.
    fn explains(&self) -> bool {
        matches!(
            self.ai_tier,
            Some(crate::AiTier::Local | crate::AiTier::Cloud)
        ) && self.filed_on.is_none()
    }

    /// Whether row `index` has a value difference the assistant may explain.
    fn explainable(&self, index: usize) -> bool {
        self.explains()
            && self
                .recon_rows()
                .get(index)
                .is_some_and(|r| r.state == MatchState::ValueDiffers)
    }

    /// Asks the assistant about row `index` (X, or the Explain button).
    fn request_explain(&mut self, index: usize) {
        if self.tab != GstTab::Reconciliation || !self.explains() {
            return;
        }
        if !self.explainable(index) {
            self.notice = Some(self.tr.lit("Explain is for a record whose value differs."));
            return;
        }
        let (Some((gstin, period)), Some(row)) =
            (self.run_scope(), self.recon_rows().get(index).cloned())
        else {
            return;
        };
        self.explain.request(
            gstin,
            period,
            explain::Target {
                supplier: row.gstin,
                doc: row.invoice_no,
            },
        );
    }

    fn decide_focused(&mut self, action: ImsAction) {
        if self.tab != GstTab::Reconciliation {
            self.notice = Some(self.tr.t("gst.notice.ims_tab_only"));
            return;
        }
        match self.focused_index() {
            Some(row) => self.decide_with_notice(row, action),
            None => self.notice = Some(self.tr.t("gst.notice.no_row")),
        }
    }

    fn voucher_at(&self, index: usize) -> Option<VoucherId> {
        match self.tab {
            GstTab::Gstr1 => exception_voucher(&self.gstr1, index),
            GstTab::Gstr3b => exception_voucher(&self.gstr3b, index),
            GstTab::Reconciliation => match &self.recon {
                Feed::Loaded(rows) => rows.get(index).and_then(|r| r.voucher),
                Feed::NotLoaded | Feed::Unsupported(_) => None,
            },
        }
    }

    fn open_focused(&mut self) {
        if self.sections_active() {
            self.open_section();
            return;
        }
        let Some(index) = self.focused_index() else {
            self.notice = Some(self.tr.t("gst.notice.no_row"));
            return;
        };
        match self.voucher_at(index) {
            Some(v) => self.drill = Some(v),
            None => {
                self.notice = Some(self.tr.t("gst.notice.no_voucher"));
            }
        }
    }

    /// Runs one command and says what the stack should do.
    pub fn apply(&mut self, cmd: GstCmd) -> ScreenAction {
        self.notice = None;
        if self.picker.is_some() {
            self.picker_key(cmd);
            return ScreenAction::Stay;
        }
        match cmd {
            GstCmd::PickPeriod => self.open_picker(),
            GstCmd::SwitchTab(tab) => self.switch_tab(tab),
            GstCmd::Next => self.focus_next(),
            GstCmd::Prev => self.focus_prev(),
            GstCmd::Decide(action) => self.decide_focused(action),
            GstCmd::Open => self.open_focused(),
            GstCmd::Close if self.explain.is_open() => self.explain.close(),
            GstCmd::Close => return ScreenAction::Pop,
            GstCmd::ExportJson => self.request_json_export(),
            GstCmd::ImportFile => self.request_import(),
            GstCmd::Explain => {
                if let Some(row) = self.focused_index() {
                    self.request_explain(row);
                }
            }
        }
        ScreenAction::Stay
    }

    fn apply_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Tab(tab) => self.switch_tab(tab),
            UiEvent::Filter(bucket) => self.set_bucket_filter(bucket),
            UiEvent::Focus(pos) => self.focus = pos,
            UiEvent::Section(pos) => self.section_focus = pos,
            UiEvent::OpenSection(pos) => {
                self.section_focus = pos;
                self.open_section();
            }
            UiEvent::Drill(pos) => {
                self.focus = pos;
                self.open_focused();
            }
            UiEvent::Decide(row, action) => self.decide_with_notice(row, action),
            UiEvent::ExportJson => self.request_json_export(),
            UiEvent::ImportFile => self.request_import(),
            UiEvent::MarkFiled => self.request_mark_filed(),
            UiEvent::PeriodPicker => {
                if self.picker.is_some() {
                    self.picker = None;
                } else {
                    self.open_picker();
                }
            }
            UiEvent::ChoosePeriod(month) => self.choose_period(month),
            UiEvent::ChooseGstin(at) => self.choose_registration(at),
            UiEvent::ToggleVouchers => self.show_vouchers(!self.vouchers_shown()),
            UiEvent::Explain(row) => self.request_explain(row),
            UiEvent::ExplainDecide(accept) => self.explain.decide(accept),
            UiEvent::SaveAnswers => self.save_payment_answers(),
            UiEvent::CloseAnswers => self.close_payment_answers(),
        }
        self.clamp_focus();
    }
}

fn exception_buckets(feed: &Feed<Vec<ExceptionItem>>) -> Option<Vec<Bucket>> {
    match feed {
        Feed::Loaded(items) => Some(items.iter().map(|i| i.bucket).collect()),
        Feed::NotLoaded | Feed::Unsupported(_) => None,
    }
}

fn exception_voucher(feed: &Feed<Vec<ExceptionItem>>, index: usize) -> Option<VoucherId> {
    match feed {
        Feed::Loaded(items) => items.get(index).and_then(|i| i.voucher),
        Feed::NotLoaded | Feed::Unsupported(_) => None,
    }
}

/// A row needs the user when it is in 2B and part of IMS and has no action yet, or is pending.
fn is_open(row: &ReconRow, decision: Option<ImsAction>) -> bool {
    row.in_ims() && matches!(decision, None | Some(ImsAction::Pending))
}

/// The key bar of a tab, in the words of `tr`. `reconciliation_loaded` says whether the 2B feed
/// is loaded: the IMS keys are offered only then. The key names stay as written.
pub fn key_hints(tab: GstTab, reconciliation_loaded: bool, tr: &Tr) -> Vec<crate::screen::KeyHint> {
    use crate::screen::KeyHint;
    let tabs = tr.t("gst.key.tabs");
    let back = tr.t("chrome.back");
    let move_keys = tr.t("keys.move");
    match (tab, reconciliation_loaded) {
        (GstTab::Gstr3b, _) => vec![KeyHint::new("1 2 3", tabs), KeyHint::new("Esc", back)],
        (GstTab::Gstr1, _) => vec![
            KeyHint::new("1 2 3", tabs),
            KeyHint::new("J / K", move_keys),
            KeyHint::new("Enter", tr.t("gst.key.open")),
            KeyHint::new("Ctrl+E", tr.t("gst.export_json")),
            KeyHint::new("Esc", back),
        ],
        (GstTab::Reconciliation, true) => vec![
            KeyHint::new("J / K", move_keys),
            KeyHint::new("A", tr.t("gst.ims.accept")),
            KeyHint::new("R", tr.t("gst.ims.reject")),
            KeyHint::new("P", tr.t("gst.ims.pending")),
            KeyHint::new("Esc", back),
        ],
        (GstTab::Reconciliation, false) => {
            vec![KeyHint::new("1 2 3", tabs), KeyHint::new("Esc", back)]
        }
    }
}

impl Screen for GstScreen {
    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        if let Some(at) = self.picker {
            return self
                .months()
                .get(at)
                .map(|m| crate::shell::navigate::return_label(*m));
        }
        if self.tab == GstTab::Reconciliation {
            return self
                .focused_index()
                .and_then(|i| self.recon_rows().get(i))
                .map(|r| r.invoice_no.clone());
        }
        self.selected_section().map(|s| s.code.to_owned())
    }

    fn title(&self, tr: &Tr) -> String {
        tr.lit("GST returns")
    }

    fn page_title(&self, tr: &Tr) -> String {
        tr.t("gst.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_in(tr))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        if self.tab == GstTab::Gstr3b && self.answers_form.is_some() {
            return tr.t("gst.answers.name");
        }
        // The mock names the explanation's own key bars (`SCREENS.gst.keys`).
        if self.tab == GstTab::Reconciliation {
            if self.explain.is_asking() {
                return tr.lit("Explaining");
            }
            if self.explain.card().is_some() {
                return tr.lit("Explanation");
            }
        }
        self.page_title(tr)
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        if self.tab == GstTab::Gstr3b && self.answers_form.is_some() {
            return vec![
                crate::screen::KeyHint::new("Ctrl+A", tr.t("gst.answers.save")),
                crate::screen::KeyHint::new("Esc", tr.t("gst.answers.cancel")),
            ];
        }
        // The mock's key bars (index.html:1721), less keys with nothing to act on: GSTR-3B has
        // no rows and exports nothing, and on the 2B tab the IMS keys need rows; Y and X need
        // the engine's match (engine item E-3).
        if self.tab == GstTab::Reconciliation {
            if self.explain.is_asking() {
                return vec![crate::screen::KeyHint::new("Esc", tr.lit("Stop"))];
            }
            if self.explain.card().is_some() {
                return vec![
                    crate::screen::KeyHint::new("Ctrl+A", tr.lit("Accept")),
                    crate::screen::KeyHint::new("Alt+D", tr.lit("Reject")),
                    crate::screen::KeyHint::new("Esc", tr.t("chrome.back")),
                ];
            }
        }
        let mut hints = key_hints(self.tab, matches!(self.recon, Feed::Loaded(_)), tr);
        if self.tab == GstTab::Reconciliation && self.explains() && hints.len() > 2 {
            let at = hints.len().saturating_sub(1);
            hints.insert(at, crate::screen::KeyHint::new("X", tr.lit("Explain")));
        }
        // Alt+U opens the unpaid bills of the registration, so it is offered only with one.
        if self.tab == GstTab::Gstr3b && self.own_gstin.is_some() {
            let at = hints.len().saturating_sub(1);
            hints.insert(
                at,
                crate::screen::KeyHint::new("Alt+U", tr.t("unpaid.crumb")),
            );
        }
        // Alt+R opens the Rule 42 working of the return on show.
        if self.tab == GstTab::Gstr3b && self.own_gstin.is_some() && self.run_scope().is_some() {
            let at = hints.len().saturating_sub(1);
            hints.insert(
                at,
                crate::screen::KeyHint::new("Alt+R", tr.t("rule42.crumb")),
            );
        }
        // Alt+Y opens the payment answers of the month on show, so it is offered with a loaded
        // return of one month.
        if self.tab == GstTab::Gstr3b && self.can_answer_payment() {
            let at = hints.len().saturating_sub(1);
            hints.insert(
                at,
                crate::screen::KeyHint::new("Alt+Y", tr.t("gst.key.answers")),
            );
        }
        hints
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.ai_tier =
            crate::release::tier_for(ledgerly_api::AiFeature::Gstr2bExplanation, ctx.ai_tier);
        self.tick(ctx.api.as_ref());
        self.typed.guard(ui, self.answers_form.is_some());
        if self.is_loading() || self.explain.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        // Alt+U on GSTR-3B opens the unpaid purchase bills (the 180-day rule) of the registration.
        let unpaid = self.tab == GstTab::Gstr3b
            && !ui.ctx().egui_wants_keyboard_input()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::U));
        if unpaid
            && let Some(gstin) = self.own_gstin.clone()
            && let Some(state) = self.state.or_else(|| gstin.state())
        {
            return ScreenAction::Push(Box::new(
                crate::screens::unpaid_bills::UnpaidBillsScreen::new(
                    gstin,
                    state,
                    crate::shell::navigate::today(),
                ),
            ));
        }
        // Alt+R on GSTR-3B opens the Rule 42 working of the return on show.
        let rule_42 = self.tab == GstTab::Gstr3b
            && !ui.ctx().egui_wants_keyboard_input()
            && ui
                .ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::R));
        if rule_42
            && let Some(gstin) = self.own_gstin.clone()
            && let Some(state) = self.state.or_else(|| gstin.state())
            && let Some((_, period)) = self.run_scope()
        {
            return ScreenAction::Push(Box::new(crate::screens::rule42::Rule42Screen::new(
                gstin, state, period,
            )));
        }
        self.answers_keys(ui);
        let action = self.draw(ui);
        if let (Some(gstin), Some(books)) = (self.leave_for.take(), &ctx.books) {
            match crate::shell::navigate::returns_screen_of(books, &gstin) {
                Ok(screen) => return ScreenAction::Replace(screen),
                Err(e) => self.notice = Some(e.to_string()),
            }
        }
        // Enter or a double click asked for a voucher: open it on top, as the day book does.
        match (action, self.take_drill_request()) {
            (ScreenAction::Stay, Some(id)) => ScreenAction::Push(Box::new(
                crate::screens::report_view::VoucherViewScreen::new(id),
            )),
            (ScreenAction::Stay, None) if self.take_fix_item_master_request() => {
                ScreenAction::Push(Box::new(crate::screens::masters::MastersScreen::with_kind(
                    crate::screens::masters::MasterKind::StockItem,
                )))
            }
            (action, _) => action,
        }
    }
}

impl GstScreen {
    /// Alt+Y on GSTR-3B opens the payment answers; with the form open, Ctrl+A saves it and Esc
    /// closes it (round s70).
    fn answers_keys(&mut self, ui: &Ui) {
        if self.tab != GstTab::Gstr3b {
            return;
        }
        if self.answers_form.is_some() {
            self.read_answer_keys(ui);
            return;
        }
        let ctx = ui.ctx();
        if !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::Y))
        {
            self.open_payment_answers();
        }
    }
}

/// The calendar quarters of the financial year `year` (April to June, July to September, October
/// to December, January to March; the GST portal's QRMP FAQ, read 2026-12-07).
fn quarters_of(year: Period) -> Vec<Period> {
    let mut out = Vec::with_capacity(4);
    let mut from = year.from();
    while from <= year.to() {
        let quarter = crate::shell::navigate::gst_quarter(from);
        match quarter {
            Some(q) => {
                out.push(q);
                match q.to().next_day() {
                    Some(next) => from = next,
                    None => break,
                }
            }
            None => break,
        }
    }
    out
}
