//! Bank reconciliation. **Card U9** implements this module.
//!
//! Frozen interface (plan card U9):
//!
//! ```text
//! pub struct <Name>Screen { .. }
//! impl Screen for <Name>Screen { .. }
//! ```
//!
//! Here `<Name>` is `Bank`: [`BankScreen`]. It shows one imported statement line by line next to
//! the matcher's suggestion for each line, and a second tab with the bank reconciliation
//! statement (spec 6.5, mock "Bank matching").
//!
//! What spec 6.5 asks of the screen, and where it lives:
//!
//! * Many-to-many matches: a [`SuggestionView`] names several statement lines and several
//!   vouchers, and accepting it matches them all ([`BankScreen::accept_focused`]).
//! * Match kinds Exact, Rule, `AiSuggested` and Manual ([`MatchKind`]). A suggestion is never
//!   [`MatchKind::Manual`]; that kind is only produced by [`BankScreen::confirm_manual`]. An
//!   AI suggestion is labelled "AI proposed".
//! * Only a user-confirmed match sets the bank date: nothing leaves the screen until the user
//!   accepts a suggestion (Enter, or the Match button) or confirms a manual match. The screen
//!   then records a [`BankMatch`], which the host collects with [`BankScreen::take_confirmed`].
//! * Keys: Enter accepts the focused suggestion, S skips (and un-skips), J/K or the arrow keys
//!   move, M opens a manual match, B switches to the statement, Alt+C makes a voucher from a
//!   waiting line with no suggestion (round s32, the `make` submodule), Alt+R opens the saved bank
//!   rules (round s48, the `rules` submodule), Esc closes a manual match or a dialog and is
//!   otherwise left to the shell (spec 7: Esc goes back).
//!
//! Rule C4 (the UI never sums anything). The screen adds up nothing and compares no amounts: the
//! statement lines, the suggestions, the open vouchers and the reconciliation statement are all
//! handed in by the host, which computes them with `ledgerly-bank`, and every amount is shown as
//! given. A [`BankMatch`] is a request: the host checks that the lines and the vouchers agree
//! before it commits the event, so a manual match the engine rejects never sets a bank date. The
//! statement is [`Outcome::Unsupported`] until the host supplies it with
//! [`BankScreen::set_brs`], never a zero.
//!
//! # Worker mode (card C3)
//!
//! [`BankScreen::worker`] builds a screen that gets everything from the API worker: the
//! reconciliation statement (`Api::brs`), the newest stored statement with the matcher's
//! suggestions (`Api::stored_bank_statements`, `Api::bank_suggestions`), and each accepted
//! suggestion is sent to `Api::confirm_bank_match`. See the `worker` submodule for the rules
//! (pending line, error on a lost worker, stale answers dropped).
//!
//! This crate does not depend on `ledgerly-bank` (its manifest is frozen), so the screen defines
//! its own plain view types and the host converts. See `docs/interface-requests.md`.

use crate::i18n::Tr;
use crate::screens::gstin_choice::GstinChoice;
use std::collections::BTreeSet;

use egui::Ui;
use ledgerly_core::{BankStatementId, Date, Outcome, Paise, VoucherId};
use ledgerly_model::{BankMatch, MatchKind};
use thiserror::Error;

use crate::screen::KeyHint;
use crate::{AppCtx, Screen, ScreenAction};

mod balances;
mod chooser;
pub(crate) mod details;
mod import;
mod in_books;
mod make;
mod make_tds;
mod multi;
mod names;
mod rules;
mod view;
mod worker;

pub use balances::ClosingBalances;
pub use chooser::{BankChoice, BankChooserScreen, ChooserRow, Statement};
pub use in_books::InBooks;
pub use rules::{RuleDirection, RuleHint};

/// The page title of the screen, shown in the page head.
pub const PAGE_TITLE: &str = "Bank reconciliation";

// ---------------------------------------------------------------------------------------------
// View types handed in by the host
// ---------------------------------------------------------------------------------------------

/// Which way money moved on the statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// A deposit (a credit on the statement).
    In,
    /// A withdrawal (a debit on the statement).
    Out,
}

/// One line of the imported statement, as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementLineView {
    /// The line number inside the statement (1-based), as stored in [`BankMatch::statement_lines`].
    pub line_no: u32,
    /// The date the bank gives.
    pub date: Date,
    /// The bank's description of the line.
    pub description: String,
    /// The amount, never negative.
    pub amount: Paise,
    /// Money in or money out.
    pub flow: Flow,
}

/// How sure the matcher is, as a label. The screen shows it and never decides with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    /// High.
    High,
    /// Medium.
    Medium,
    /// Low.
    Low,
}

/// A match the matcher proposes. It is never confirmed until the user accepts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionView {
    /// The statement lines in the match (at least one). Accepting needs all of them pending.
    pub lines: Vec<u32>,
    /// The vouchers in the match (at least one). Accepting needs all of them unused.
    pub vouchers: Vec<VoucherId>,
    /// What to show for the vouchers, for example `Payment/0318, Kaveri Packaging Pvt Ltd`.
    pub voucher_label: String,
    /// Why the matcher proposes it, as text.
    pub reason: String,
    /// The matcher's confidence label.
    pub confidence: Confidence,
    /// How the match was found. Never [`MatchKind::Manual`].
    pub kind: MatchKind,
    /// The bank date the vouchers get when the user accepts.
    pub bank_date: Date,
}

/// A voucher on the bank ledger that has no bank date yet, offered for a manual match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenVoucherView {
    /// The voucher.
    pub voucher: VoucherId,
    /// Voucher date.
    pub date: Date,
    /// What to show, for example `Receipt/0219, Kisan Seva Kendra`.
    pub label: String,
    /// The amount on the bank line, never negative.
    pub amount: Paise,
    /// Money in (a receipt) or out (a payment).
    pub flow: Flow,
}

/// Which line of the mock's reconciliation statement a row is (`design/mock-v2/index.html`
/// lines 1741-1745), which sets how it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrsRowKind {
    /// The balance as per the books: a semibold line on `surface-2` (`tr.sub`).
    Books,
    /// An amount not yet reflected in the bank: a plain line, indented one level (`td.ind1`).
    Uncleared,
    /// One entry under such a total (voucher date, number and the other side): a plain line,
    /// indented one level further.
    Item,
    /// The balance the bank should show: the total line (`tr.total`).
    Expected,
    /// The balance in the imported statement: a plain line.
    Statement,
    /// The difference between the two: a plain line in bold.
    Difference,
}

/// One row of the reconciliation statement as the engine computed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrsRow {
    /// The row's label.
    pub label: String,
    /// The amount, as computed.
    pub amount: Paise,
    /// Which line of the statement it is.
    pub kind: BrsRowKind,
}

/// What the card beside the reconciliation statement says (index.html:1746).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrsVerdict {
    /// The engine's difference is nil.
    Reconciled,
    /// The engine's difference is not nil.
    NotYet,
    /// The statement has no difference line, so nothing is claimed.
    Unknown,
}

/// The verdict the engine's own Difference line gives. The card repeats no figure of its own: it
/// reads whether that line is nil.
#[must_use]
pub fn brs_verdict(view: &BrsView) -> BrsVerdict {
    match view.rows.iter().find(|r| r.kind == BrsRowKind::Difference) {
        None => BrsVerdict::Unknown,
        Some(row) if row.amount.is_zero() => BrsVerdict::Reconciled,
        Some(_) => BrsVerdict::NotYet,
    }
}

/// The height of each line of the reconciliation statement, top to bottom: the total line is
/// 36 points and every other line 34 (`table.t`, `design/mock-v2/index.html` lines 148-158).
#[must_use]
pub fn brs_line_heights(view: &BrsView) -> Vec<f32> {
    view.rows.iter().map(|r| brs_line_height(r.kind)).collect()
}

/// The height of one line of the reconciliation statement.
fn brs_line_height(kind: BrsRowKind) -> f32 {
    match kind {
        BrsRowKind::Expected => crate::ui::table::T_TOTAL_HEIGHT,
        BrsRowKind::Books
        | BrsRowKind::Uncleared
        | BrsRowKind::Item
        | BrsRowKind::Statement
        | BrsRowKind::Difference => crate::ui::table::T_ROW_HEIGHT,
    }
}

/// The bank reconciliation statement as the engine computed it (card K3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrsView {
    /// The date it is as of.
    pub as_of: Date,
    /// The rows, top to bottom.
    pub rows: Vec<BrsRow>,
}

// ---------------------------------------------------------------------------------------------
// Errors and state
// ---------------------------------------------------------------------------------------------

/// Why the screen could not be built, or an action was refused. Nothing changes on an error.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BankScreenError {
    /// Two statement lines carry the same number.
    #[error("statement line {line_no} appears twice")]
    DuplicateLine {
        /// The line number.
        line_no: u32,
    },
    /// A suggestion names a statement line the statement does not have.
    #[error("a suggestion names statement line {line_no}, which is not in the statement")]
    UnknownLine {
        /// The line number.
        line_no: u32,
    },
    /// A suggestion names no statement line, no voucher, or the same line or voucher twice.
    #[error("a suggestion must name at least one statement line and one voucher, each once")]
    MalformedSuggestion,
    /// A suggestion claims to be a manual match. Only the user makes those.
    #[error("a suggestion cannot be a manual match; only the user confirms those")]
    ManualSuggestion,
    /// Two open vouchers carry the same id.
    #[error("a voucher is offered twice")]
    DuplicateVoucher {
        /// The voucher.
        voucher: VoucherId,
    },
    /// The statement has no lines.
    #[error("the statement has no lines")]
    NoLines,
    /// The focused line is already matched or skipped.
    #[error("statement line {line_no} is not waiting for a match")]
    LineNotPending {
        /// The line number.
        line_no: u32,
    },
    /// There is nothing to accept on this line.
    #[error("there is no suggestion for statement line {line_no}; press M to match it by hand")]
    NoSuggestion {
        /// The line number.
        line_no: u32,
    },
    /// A manual match needs at least one voucher chosen.
    #[error("choose at least one voucher for the manual match")]
    NoVoucherSelected,
    /// A suggestion waits on the line, so a voucher is not made from it.
    #[error(
        "statement line {line_no} has a suggestion; accept it with Enter or set it aside with S before making a voucher from it"
    )]
    HasSuggestion {
        /// The line number.
        line_no: u32,
    },
    /// The line is, or may be, in the books already, so it is not marked with others: a voucher
    /// from it needs its own answer.
    #[error(
        "statement line {line_no} is or may be in the books already as {voucher}; press Alt+C on it alone if it is another transaction"
    )]
    MaybeInBooks {
        /// The line number.
        line_no: u32,
        /// The voucher the books have, by type, number and date.
        voucher: String,
    },
    /// A voucher from a line needs the screen on the API worker.
    #[error("a voucher from a statement line needs an open company")]
    NotWorker,
    /// The voucher is not among the open vouchers.
    #[error("that voucher is not offered for a manual match")]
    UnknownVoucher {
        /// The voucher.
        voucher: VoucherId,
    },
    /// The voucher already belongs to a confirmed match.
    #[error("that voucher is already matched")]
    VoucherAlreadyMatched {
        /// The voucher.
        voucher: VoucherId,
    },
    /// A matched line cannot be skipped.
    #[error("statement line {line_no} is matched; it cannot be skipped")]
    CannotSkipMatched {
        /// The line number.
        line_no: u32,
    },
    /// A statement line carries a negative amount. The direction is the flow, never a sign, so
    /// a negative amount would show the wrong direction of money.
    #[error(
        "statement line {line_no} has a negative amount; the amount must be zero or more and the direction comes from the flow"
    )]
    NegativeLineAmount {
        /// The line number.
        line_no: u32,
    },
    /// An open voucher carries a negative amount.
    #[error(
        "a voucher has a negative amount; the amount must be zero or more and the direction comes from the flow"
    )]
    NegativeVoucherAmount {
        /// The voucher.
        voucher: VoucherId,
    },
    /// A suggestion names a voucher that is not among the open vouchers, so accepting it would
    /// match a voucher the bank ledger does not offer.
    #[error("a suggestion names a voucher that is not an open voucher")]
    UnknownSuggestionVoucher {
        /// The voucher.
        voucher: VoucherId,
    },
}

/// Where a statement line stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStatus {
    /// Waiting for the user.
    Pending,
    /// In a match the user confirmed.
    Matched,
    /// Set aside by the user.
    Skipped,
    /// In the books already, matched through another statement that lists the same line (round
    /// s110).
    InBooks,
}

/// The tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Lines and suggestions.
    Matching,
    /// Only the lines the assistant has a suggestion for (the mock's `bank.ai-suggestions`).
    /// Offered only while the assistant is on.
    Suggestions,
    /// The reconciliation statement.
    Statement,
}

#[derive(Debug, Clone)]
pub(super) struct LineState {
    view: StatementLineView,
    status: LineStatus,
}

/// A request from inside a frame to open another screen.
#[derive(Debug, Clone, Copy)]
enum SettingsRequest {
    /// Open AI and privacy.
    Open,
}

/// The bank reconciliation screen.
#[derive(Debug)]
pub struct BankScreen {
    /// The strings of the language the user chose, set each frame from the app context.
    tr: Tr,
    ledger_name: String,
    /// The company's AI tier as of the last frame; with `Off` the side says so.
    ai_tier: Option<crate::AiTier>,
    /// Set in the frame the AI-off note's AI and privacy button is clicked.
    settings_requested: Option<SettingsRequest>,
    statement: BankStatementId,
    lines: Vec<LineState>,
    suggestions: Vec<SuggestionView>,
    open_vouchers: Vec<OpenVoucherView>,
    used_vouchers: BTreeSet<VoucherId>,
    focus: usize,
    tab: Tab,
    manual_open: bool,
    manual_cursor: usize,
    manual_selected: BTreeSet<VoucherId>,
    confirmed: Vec<BankMatch>,
    error: Option<BankScreenError>,
    brs: Outcome<BrsView>,
    /// Text shown under the reconciliation statement (why the statement side is missing).
    brs_note: Option<String>,
    /// A failure reported by the worker or the API, shown in red until the next success.
    notice: Option<String>,
    /// Present only in worker mode.
    run: Option<worker::Run>,
    /// The registry id of the file layout the import reads, as the user last chose it.
    import_layout: &'static str,
    /// Why the last import was refused or the file could not be read. Cleared by the next import.
    import_notice: Option<String>,
    /// How the last export of the reconciliation statement went, in words.
    export_notice: Option<String>,
    /// The engine's working when the last import was refused because the file does not add up.
    /// Cleared by the next import.
    import_working: Option<ledgerly_api::BalanceRefusal>,
    /// The masked account number shown after the ledger name (`XXXX 4471`), when known.
    account: Option<String>,
    /// Whether the company has another bank ledger to switch to; set by the host each frame.
    can_switch: bool,
    /// The user asked to change account this frame (key `C` or the button).
    switch_requested: bool,
    /// Lines the user skipped while they showed the assistant's suggestion, for the host to
    /// reject; oldest first.
    rejected: Vec<u32>,
    /// What the engine reported about each assistant suggestion, by statement line, for its card.
    ai_facts: std::collections::BTreeMap<u32, AiFacts>,
    /// The dialog for a voucher from a statement line (Alt+C), while open.
    voucher: Option<make::VoucherDialog>,
    /// The statement lines marked for a voucher each (Space; round s104).
    marked: BTreeSet<u32>,
    /// The dialog for the marked lines (Alt+C with lines marked), while open.
    multi: Option<multi::MultiDialog>,
    /// The saved rules' suggestions, by statement line (round s48).
    rule_hints: std::collections::BTreeMap<u32, rules::RuleHint>,
    /// The saved rules (Alt+R), while open.
    rules: Option<rules::RulesDialog>,
    /// What the last saved voucher said (the toast), and when it was first drawn.
    said: Option<(String, Option<f64>)>,
    /// The lines that are, or may be, in the books through another statement (round s110).
    in_books: std::collections::BTreeMap<u32, InBooks>,
    /// The statement's closing balance and the books on the same day (round s110).
    balances: Option<ClosingBalances>,
    /// Which bank details of the ledger are missing, in words; set by the host.
    details_note: Option<String>,
}

impl BankScreen {
    /// Offers the GSTINs of `company` in the open dialog, when it has several (round s111).
    pub fn offer_gstins(&mut self, company: &ledgerly_model::Company) {
        let open = [
            self.voucher.as_mut().map(|d| &mut d.gstin),
            self.multi.as_mut().map(|d| &mut d.gstin),
        ];
        for choice in open.into_iter().flatten().filter(|c| !c.is_offered()) {
            *choice = GstinChoice::of(company);
        }
    }

    /// Chooses `gstin` in the open dialog.
    pub fn choose_gstin(&mut self, gstin: &ledgerly_core::Gstin) {
        if let Some(d) = self.voucher.as_mut() {
            d.gstin.choose(gstin);
        }
        if let Some(d) = self.multi.as_mut() {
            d.gstin.choose(gstin);
        }
    }
}

/// What the engine reported about one of the assistant's suggestions, drawn on its card. Every
/// figure is the engine's: the provider names only the voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AiFacts {
    /// The voucher's number, or its type and date when it has none.
    pub(super) number: String,
    /// The voucher's date, when the books could be read.
    pub(super) voucher_date: Option<Date>,
    /// The amount, equal on the line and the voucher (the engine checked).
    pub(super) amount: Paise,
    /// Days between the line and the voucher, as the engine counts them.
    pub(super) days_apart: i64,
}

impl BankScreen {
    /// Shows the masked account number after the ledger name, as the mock's subtitle does.
    #[must_use]
    pub fn with_account(mut self, account: String) -> Self {
        self.account = Some(account);
        self
    }

    /// The line under the page title: the ledger, its masked account number and, in worker mode,
    /// the month the reconciliation is as of (`design/mock-v2/index.html` line 1735).
    fn subtitle_text(&self) -> String {
        let mut parts = vec![self.ledger_name.clone()];
        parts.extend(self.account.clone());
        if let Some(run) = self.run.as_ref() {
            let on = run.as_of_date();
            parts.push(format!(
                "{} {}",
                crate::ui::format::month_name_in(on.month(), &crate::i18n::current()),
                on.year()
            ));
        }
        parts.join(" \u{b7} ")
    }

    /// Builds the screen for one statement of one bank ledger.
    ///
    /// The reconciliation statement starts as [`Outcome::Unsupported`] until
    /// [`BankScreen::set_brs`] is called.
    ///
    /// # Errors
    /// [`BankScreenError`] when the statement has no lines, a line number or an open voucher
    /// repeats, or a suggestion is malformed, names an unknown line, or claims to be manual.
    pub fn new(
        ledger_name: &str,
        statement: BankStatementId,
        lines: Vec<StatementLineView>,
        suggestions: Vec<SuggestionView>,
        open_vouchers: Vec<OpenVoucherView>,
    ) -> Result<Self, BankScreenError> {
        if lines.is_empty() {
            return Err(BankScreenError::NoLines);
        }
        let mut numbers = BTreeSet::new();
        for line in &lines {
            if !numbers.insert(line.line_no) {
                return Err(BankScreenError::DuplicateLine {
                    line_no: line.line_no,
                });
            }
            if line.amount.is_negative() {
                return Err(BankScreenError::NegativeLineAmount {
                    line_no: line.line_no,
                });
            }
        }
        let mut seen = BTreeSet::new();
        for v in &open_vouchers {
            if !seen.insert(v.voucher) {
                return Err(BankScreenError::DuplicateVoucher { voucher: v.voucher });
            }
            if v.amount.is_negative() {
                return Err(BankScreenError::NegativeVoucherAmount { voucher: v.voucher });
            }
        }
        for s in &suggestions {
            check_suggestion(s, &numbers, &seen)?;
        }
        Ok(BankScreen {
            tr: Tr::default(),
            ledger_name: ledger_name.to_owned(),
            ai_tier: None,
            settings_requested: None,
            statement,
            lines: lines
                .into_iter()
                .map(|view| LineState {
                    view,
                    status: LineStatus::Pending,
                })
                .collect(),
            suggestions,
            open_vouchers,
            used_vouchers: BTreeSet::new(),
            focus: 0,
            tab: Tab::Matching,
            manual_open: false,
            manual_cursor: 0,
            manual_selected: BTreeSet::new(),
            confirmed: Vec::new(),
            error: None,
            brs: Outcome::unsupported(
                "Bank reconciliation statement",
                "the engine has not supplied it to this screen yet",
            ),
            brs_note: None,
            notice: None,
            run: None,
            import_layout: import::DEFAULT_LAYOUT,
            import_notice: None,
            export_notice: None,
            import_working: None,
            account: None,
            can_switch: false,
            switch_requested: false,
            rejected: Vec::new(),
            ai_facts: std::collections::BTreeMap::new(),
            voucher: None,
            marked: BTreeSet::new(),
            multi: None,
            rule_hints: std::collections::BTreeMap::new(),
            rules: None,
            said: None,
            in_books: std::collections::BTreeMap::new(),
            balances: None,
            details_note: None,
        })
    }

    /// Gives the screen the reconciliation statement the engine computed, or the engine's
    /// `Unsupported` answer.
    pub fn set_brs(&mut self, brs: Outcome<BrsView>) {
        self.brs = brs;
    }

    /// The reconciliation statement as last supplied.
    pub fn brs(&self) -> &Outcome<BrsView> {
        &self.brs
    }

    /// Which tab is showing.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Shows a tab. The AI suggestions tab is refused while the assistant is off, and it moves
    /// the focus to the first of its lines that still waits (else its first line).
    pub fn set_tab(&mut self, tab: Tab) {
        if tab == Tab::Suggestions && !self.offers_ai() {
            return;
        }
        self.tab = tab;
        if tab == Tab::Suggestions {
            let shown = self.shown_lines();
            let first = shown
                .iter()
                .copied()
                .find(|i| {
                    self.lines
                        .get(*i)
                        .is_some_and(|l| l.status == LineStatus::Pending)
                })
                .or_else(|| shown.first().copied());
            if let Some(i) = first {
                self.focus = i;
            }
        }
    }

    /// Whether the assistant is on for this company (as of the last frame), so its tab is offered.
    #[must_use]
    pub fn offers_ai(&self) -> bool {
        matches!(
            self.ai_tier,
            Some(crate::AiTier::Local | crate::AiTier::Cloud)
        )
    }

    /// Whether statement line `index` has a suggestion from the assistant, decided or not.
    fn has_ai_suggestion(&self, index: usize) -> bool {
        self.lines.get(index).is_some_and(|l| {
            self.suggestions
                .iter()
                .any(|s| s.kind == MatchKind::AiSuggested && s.lines.contains(&l.view.line_no))
        })
    }

    /// The indices of the lines the current tab lists: every line, or on the AI suggestions tab
    /// the lines the assistant has a suggestion for.
    #[must_use]
    pub fn shown_lines(&self) -> Vec<usize> {
        (0..self.lines.len())
            .filter(|i| self.tab != Tab::Suggestions || self.has_ai_suggestion(*i))
            .collect()
    }

    /// The number of the focused statement line.
    pub fn focused_line_no(&self) -> Option<u32> {
        self.lines.get(self.focus).map(|l| l.view.line_no)
    }

    /// Where a statement line stands, `None` for a number the statement does not have.
    pub fn status(&self, line_no: u32) -> Option<LineStatus> {
        self.lines
            .iter()
            .find(|l| l.view.line_no == line_no)
            .map(|l| l.status)
    }

    /// How many lines still wait for the user.
    pub fn pending_count(&self) -> usize {
        self.lines
            .iter()
            .filter(|l| l.status == LineStatus::Pending)
            .count()
    }

    /// The error from the last refused action, until the next action succeeds.
    pub fn last_error(&self) -> Option<&BankScreenError> {
        self.error.as_ref()
    }

    /// The suggestion that Enter would accept on a statement line: the first one that names the
    /// line, whose lines are all pending and whose vouchers are all unused.
    pub fn suggestion_for(&self, line_no: u32) -> Option<&SuggestionView> {
        self.suggestions.iter().find(|s| {
            s.lines.contains(&line_no)
                && s.lines
                    .iter()
                    .all(|n| self.status(*n) == Some(LineStatus::Pending))
                && s.vouchers.iter().all(|v| !self.used_vouchers.contains(v))
        })
    }

    /// Hands the lines whose assistant suggestion the user rejected (by skipping the line) since
    /// the last call to the host, oldest first.
    pub fn take_rejected(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.rejected)
    }

    /// Hands the matches the user confirmed since the last call to the host, oldest first.
    pub fn take_confirmed(&mut self) -> Vec<BankMatch> {
        std::mem::take(&mut self.confirmed)
    }

    /// Moves to the next line the tab lists, if there is one.
    pub fn focus_next(&mut self) {
        if let Some(i) = self.shown_lines().into_iter().find(|i| *i > self.focus) {
            self.focus = i;
        }
    }

    /// Moves to the previous line the tab lists, if there is one.
    pub fn focus_prev(&mut self) {
        if let Some(i) = self
            .shown_lines()
            .into_iter()
            .rev()
            .find(|i| *i < self.focus)
        {
            self.focus = i;
        }
    }

    /// Accepts the suggestion on the focused line: the user confirms it, so it is recorded as a
    /// [`BankMatch`] with the suggestion's kind and bank date, and focus moves to the next line
    /// that still waits.
    ///
    /// # Errors
    /// [`BankScreenError::LineNotPending`] or [`BankScreenError::NoSuggestion`]. Nothing is
    /// recorded.
    pub fn accept_focused(&mut self) -> Result<(), BankScreenError> {
        let result = self.try_accept();
        self.note(result)
    }

    fn try_accept(&mut self) -> Result<(), BankScreenError> {
        let line_no = self.require_pending()?;
        let Some(s) = self.suggestion_for(line_no).cloned() else {
            return Err(BankScreenError::NoSuggestion { line_no });
        };
        let mut lines = s.lines;
        lines.sort_unstable();
        self.record(lines, s.vouchers, s.kind, s.bank_date);
        Ok(())
    }

    /// Sets the focused line aside, or puts a skipped line back to waiting.
    ///
    /// # Errors
    /// [`BankScreenError::CannotSkipMatched`] on a matched line.
    pub fn skip_focused(&mut self) -> Result<(), BankScreenError> {
        let result = self.try_skip();
        self.note(result)
    }

    fn try_skip(&mut self) -> Result<(), BankScreenError> {
        let Some(line) = self.lines.get_mut(self.focus) else {
            return Err(BankScreenError::NoLines);
        };
        match line.status {
            LineStatus::Pending => {
                let line_no = line.view.line_no;
                if self
                    .suggestion_for(line_no)
                    .is_some_and(|s| s.kind == MatchKind::AiSuggested)
                {
                    self.rejected.push(line_no);
                }
                if let Some(line) = self.lines.get_mut(self.focus) {
                    line.status = LineStatus::Skipped;
                }
                self.advance();
                Ok(())
            }
            LineStatus::Skipped => {
                line.status = LineStatus::Pending;
                Ok(())
            }
            LineStatus::Matched | LineStatus::InBooks => Err(BankScreenError::CannotSkipMatched {
                line_no: line.view.line_no,
            }),
        }
    }

    /// Opens or closes the manual match panel. Choices are kept until the match is confirmed.
    pub fn toggle_manual(&mut self) {
        self.manual_open = !self.manual_open;
        self.manual_cursor = 0;
    }

    /// Whether the manual match panel is open.
    pub fn is_manual_open(&self) -> bool {
        self.manual_open
    }

    /// The vouchers the manual panel offers: the open vouchers not in a confirmed match.
    pub fn manual_candidates(&self) -> Vec<&OpenVoucherView> {
        self.open_vouchers
            .iter()
            .filter(|v| !self.used_vouchers.contains(&v.voucher))
            .collect()
    }

    /// Chooses a voucher for the manual match, or takes it back.
    ///
    /// # Errors
    /// [`BankScreenError::UnknownVoucher`] or [`BankScreenError::VoucherAlreadyMatched`].
    pub fn toggle_voucher(&mut self, voucher: VoucherId) -> Result<(), BankScreenError> {
        let result = self.try_toggle_voucher(voucher);
        self.note(result)
    }

    fn try_toggle_voucher(&mut self, voucher: VoucherId) -> Result<(), BankScreenError> {
        if !self.open_vouchers.iter().any(|v| v.voucher == voucher) {
            return Err(BankScreenError::UnknownVoucher { voucher });
        }
        if self.used_vouchers.contains(&voucher) {
            return Err(BankScreenError::VoucherAlreadyMatched { voucher });
        }
        if !self.manual_selected.remove(&voucher) {
            self.manual_selected.insert(voucher);
        }
        Ok(())
    }

    /// The vouchers chosen for the manual match, in id order.
    pub fn selected_vouchers(&self) -> Vec<VoucherId> {
        self.manual_selected.iter().copied().collect()
    }

    /// Confirms a manual match of the focused line with the chosen vouchers. The bank date is
    /// the date of the statement line. The screen does not compare amounts (rule C4); the host's
    /// engine rejects a match whose lines and vouchers disagree before it commits.
    ///
    /// # Errors
    /// [`BankScreenError::LineNotPending`] or [`BankScreenError::NoVoucherSelected`]. Nothing is
    /// recorded.
    pub fn confirm_manual(&mut self) -> Result<(), BankScreenError> {
        let result = self.try_confirm_manual();
        self.note(result)
    }

    fn try_confirm_manual(&mut self) -> Result<(), BankScreenError> {
        let line_no = self.require_pending()?;
        if self.manual_selected.is_empty() {
            return Err(BankScreenError::NoVoucherSelected);
        }
        let Some(date) = self.lines.get(self.focus).map(|l| l.view.date) else {
            return Err(BankScreenError::NoLines);
        };
        let vouchers: Vec<VoucherId> = std::mem::take(&mut self.manual_selected)
            .into_iter()
            .collect();
        self.manual_open = false;
        self.record(vec![line_no], vouchers, MatchKind::Manual, date);
        Ok(())
    }

    fn require_pending(&self) -> Result<u32, BankScreenError> {
        let Some(line) = self.lines.get(self.focus) else {
            return Err(BankScreenError::NoLines);
        };
        match line.status {
            LineStatus::Pending => Ok(line.view.line_no),
            LineStatus::Matched | LineStatus::Skipped | LineStatus::InBooks => {
                Err(BankScreenError::LineNotPending {
                    line_no: line.view.line_no,
                })
            }
        }
    }

    fn record(&mut self, lines: Vec<u32>, vouchers: Vec<VoucherId>, kind: MatchKind, date: Date) {
        for line in &mut self.lines {
            if lines.contains(&line.view.line_no) {
                line.status = LineStatus::Matched;
            }
        }
        self.used_vouchers.extend(vouchers.iter().copied());
        for v in &vouchers {
            self.manual_selected.remove(v);
        }
        self.confirmed.push(BankMatch {
            statement: self.statement,
            statement_lines: lines,
            vouchers,
            kind,
            bank_date: date,
            ledger: self.run.as_ref().map(worker::Run::ledger_id),
        });
        self.advance();
    }

    /// Moves focus to the next waiting line the tab lists after the focused one, else the first
    /// such line.
    fn advance(&mut self) {
        let waiting: Vec<usize> = self
            .shown_lines()
            .into_iter()
            .filter(|i| {
                self.lines
                    .get(*i)
                    .is_some_and(|l| l.status == LineStatus::Pending)
            })
            .collect();
        let next = waiting
            .iter()
            .copied()
            .find(|i| *i > self.focus)
            .or_else(|| waiting.first().copied());
        if let Some(i) = next {
            self.focus = i;
        }
    }

    fn note(&mut self, result: Result<(), BankScreenError>) -> Result<(), BankScreenError> {
        self.error = result.clone().err();
        result
    }
}

fn check_suggestion(
    s: &SuggestionView,
    numbers: &BTreeSet<u32>,
    open: &BTreeSet<VoucherId>,
) -> Result<(), BankScreenError> {
    match s.kind {
        MatchKind::Manual => return Err(BankScreenError::ManualSuggestion),
        MatchKind::Exact | MatchKind::Rule | MatchKind::AiSuggested => {}
    }
    let distinct_lines: BTreeSet<u32> = s.lines.iter().copied().collect();
    let distinct_vouchers: BTreeSet<VoucherId> = s.vouchers.iter().copied().collect();
    if s.lines.is_empty()
        || s.vouchers.is_empty()
        || distinct_lines.len() != s.lines.len()
        || distinct_vouchers.len() != s.vouchers.len()
    {
        return Err(BankScreenError::MalformedSuggestion);
    }
    if let Some(line_no) = s.lines.iter().find(|n| !numbers.contains(*n)) {
        return Err(BankScreenError::UnknownLine { line_no: *line_no });
    }
    if let Some(voucher) = s.vouchers.iter().find(|v| !open.contains(*v)) {
        return Err(BankScreenError::UnknownSuggestionVoucher { voucher: *voucher });
    }
    Ok(())
}

impl BankScreen {
    /// Whether the screen is in worker mode, where the import and the reconciliation statement
    /// come from the API.
    pub(super) fn is_worker(&self) -> bool {
        self.run.is_some()
    }

    /// The number of statement lines, zero when no statement is loaded.
    pub(super) fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The statement line at `index`, `None` past the end.
    pub(super) fn line_at(&self, index: usize) -> Option<&LineState> {
        self.lines.get(index)
    }

    /// The index of the focused statement line.
    pub(super) fn focus_index(&self) -> usize {
        self.focus
    }

    /// Moves the focus to the line at `index`.
    pub(super) fn set_focus(&mut self, index: usize) {
        self.focus = index;
    }

    /// Closes the manual match panel. Choices are kept until the match is confirmed.
    pub(super) fn close_manual(&mut self) {
        self.manual_open = false;
    }

    /// Moves the cursor of the manual panel down (`delta > 0`) or up (`delta < 0`), within the
    /// vouchers it offers.
    pub(super) fn move_manual_cursor(&mut self, delta: isize) {
        let last = self.manual_candidates().len().saturating_sub(1);
        self.manual_cursor = if delta < 0 {
            self.manual_cursor.saturating_sub(1)
        } else {
            self.manual_cursor.saturating_add(1).min(last)
        };
    }

    /// The position of the manual panel's cursor among the vouchers it offers.
    pub(super) fn manual_cursor_index(&self) -> usize {
        self.manual_cursor
    }

    /// The voucher under the manual panel's cursor, `None` when it offers none.
    pub(super) fn manual_cursor_voucher(&self) -> Option<VoucherId> {
        self.manual_candidates()
            .get(self.manual_cursor)
            .map(|v| v.voucher)
    }

    /// Whether the manual panel has `voucher` chosen.
    pub(super) fn is_voucher_chosen(&self, voucher: VoucherId) -> bool {
        self.manual_selected.contains(&voucher)
    }

    /// The reconciliation statement's note, when the statement side is missing.
    pub(super) fn brs_note(&self) -> Option<&str> {
        self.brs_note.as_deref()
    }

    /// The file layout the import reads.
    pub(super) fn import_layout(&self) -> &'static str {
        self.import_layout
    }

    /// Chooses the file layout the import reads.
    pub(super) fn set_import_layout(&mut self, layout: &'static str) {
        self.import_layout = layout;
    }

    /// How the last export of the reconciliation statement went ("Exported to ..." or why it was
    /// not written), until the next one.
    #[must_use]
    pub fn export_notice(&self) -> Option<&str> {
        self.export_notice.as_deref()
    }

    /// Why the last import was refused, until the next import attempt.
    pub(super) fn import_notice(&self) -> Option<&str> {
        self.import_notice.as_deref()
    }

    /// The working behind the last refusal, when the file did not add up.
    pub fn import_working(&self) -> Option<&ledgerly_api::BalanceRefusal> {
        self.import_working.as_ref()
    }
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

/// The date as the app writes every date (B8): `5 Nov 2026`, from `ui::format::date`.
pub fn format_line_date(date: Date) -> String {
    crate::ui::format::date(date)
}

/// The amount of a statement line with its direction: `+ 1,47,384.50` in, `- 50,000.00` out.
/// The amount is `ui::format::amount`, the app's one amount format.
pub fn format_flow(amount: Paise, flow: Flow) -> String {
    let sign = match flow {
        Flow::In => '+',
        Flow::Out => '-',
    };
    format!("{sign} {}", crate::ui::format::amount(amount))
}

/// The English label of a match kind. The screen draws [`kind_label_in`]; this stays for callers
/// that have no translation table.
pub fn kind_label(kind: MatchKind) -> &'static str {
    match kind {
        MatchKind::Exact => "Exact",
        MatchKind::Rule => "Rule",
        MatchKind::AiSuggested => "AI proposed",
        MatchKind::Manual => "Manual",
    }
}

/// The label of a match kind in the words of `tr`. An assistant suggestion is marked as the
/// assistant's (spec 6.8).
pub fn kind_label_in(kind: MatchKind, tr: &Tr) -> String {
    match kind {
        MatchKind::Exact => tr.t("bank.kind.exact"),
        MatchKind::Rule => tr.t("bank.kind.rule"),
        MatchKind::AiSuggested => tr.t("bank.kind.ai_proposed"),
        MatchKind::Manual => tr.t("bank.kind.manual"),
    }
}

/// The confidence of a suggestion in the words of `tr`.
pub fn confidence_label_in(c: Confidence, tr: &Tr) -> String {
    match c {
        Confidence::High => tr.t("bank.confidence.high"),
        Confidence::Medium => tr.t("bank.confidence.medium"),
        Confidence::Low => tr.t("bank.confidence.low"),
    }
}

/// The word for where a statement line stands, in the words of `tr`.
pub fn status_label_in(s: LineStatus, tr: &Tr) -> String {
    match s {
        LineStatus::Pending => tr.t("bank.status.pending"),
        LineStatus::Matched => tr.t("bank.status.matched"),
        LineStatus::Skipped => tr.t("bank.status.skipped"),
        LineStatus::InBooks => tr.t("bank.status.in_books"),
    }
}

/// The key bar of a tab, in the words of `tr`. The key names themselves stay as written.
pub fn key_hints(tab: Tab, tr: &Tr) -> Vec<KeyHint> {
    match tab {
        Tab::Matching => vec![
            KeyHint::new("Enter", tr.t("bank.key.match")),
            KeyHint::new("S", tr.t("bank.key.skip")),
            KeyHint::new("J / K", tr.t("keys.move")),
            KeyHint::new("M", tr.t("bank.key.match_by_hand")),
            KeyHint::new("Alt+C", tr.t("bank.key.create_voucher")),
            KeyHint::new("B", tr.t("bank.key.statement")),
            KeyHint::new("Ctrl+O", tr.t("bank.key.import")),
        ],
        Tab::Suggestions => vec![
            KeyHint::new("Y", tr.t("bank.key.accept_suggestion")),
            KeyHint::new("N", tr.t("bank.key.reject")),
            KeyHint::new("J / K", tr.t("keys.move")),
            KeyHint::new("A", tr.t("bank.key.all_lines")),
            KeyHint::new("B", tr.t("bank.key.statement")),
        ],
        Tab::Statement => vec![
            KeyHint::new("B", tr.t("bank.key.all_lines")),
            KeyHint::new("Ctrl+O", tr.t("bank.key.import")),
        ],
    }
}

impl Screen for BankScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.tf("bank.title", &[("ledger", self.ledger_name.as_str())])
    }

    fn page_title(&self, tr: &Tr) -> String {
        tr.t("bank.page_title")
    }

    fn subtitle(&self, _tr: &Tr) -> Option<String> {
        Some(self.subtitle_text())
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.rules.is_some() {
            return vec![
                KeyHint::new("Tab", tr.t("bank.voucher.key.next")),
                KeyHint::new("Ctrl+A", tr.t("bank.rules.add")),
                KeyHint::new("Alt+D", tr.t("bank.rules.remove")),
                KeyHint::new("Esc", tr.t("bank.voucher.back")),
            ];
        }
        if self.voucher.is_some() || self.multi.is_some() {
            return vec![
                KeyHint::new("Tab", tr.t("bank.voucher.key.next")),
                KeyHint::new("Ctrl+A", tr.t("bank.voucher.save")),
                KeyHint::new("Esc", tr.t("bank.voucher.back")),
            ];
        }
        match self.tab {
            Tab::Matching => vec![
                KeyHint::new("Enter", crate::i18n::lit("Match")),
                KeyHint::new("S", crate::i18n::lit("Skip")),
                KeyHint::new("J / K", crate::i18n::lit("Move")),
                KeyHint::new("M", crate::i18n::lit("Match by hand")),
                KeyHint::new("Space", tr.t("bank.multi.key.mark")),
                KeyHint::new("Alt+C", tr.t("bank.key.create_voucher")),
                KeyHint::new("Alt+R", tr.t("bank.rules.key")),
                KeyHint::new("B", crate::i18n::lit("Reconciliation statement")),
                KeyHint::new("Ctrl+O", crate::i18n::lit("Import statement")),
            ],
            Tab::Suggestions => vec![
                KeyHint::new("Y", crate::i18n::lit("Accept suggestion")),
                KeyHint::new("N", crate::i18n::lit("Reject")),
                KeyHint::new("J / K", crate::i18n::lit("Move")),
                KeyHint::new("A", crate::i18n::lit("All lines")),
                KeyHint::new("B", crate::i18n::lit("Reconciliation statement")),
            ],
            Tab::Statement => vec![
                KeyHint::new("B", crate::i18n::lit("All lines")),
                KeyHint::new("Ctrl+E", crate::i18n::lit("Export")),
                KeyHint::new("Ctrl+O", crate::i18n::lit("Import statement")),
            ],
        }
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.is_loading() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.can_switch = ctx
            .books
            .as_ref()
            .is_some_and(|books| crate::shell::navigate::bank_ledger_count(books) > 1);
        self.ai_tier =
            crate::release::tier_for(ledgerly_api::AiFeature::BankSuggestion, ctx.ai_tier);
        if let Some(books) = ctx.books.as_ref() {
            self.offer_gstins(&books.company);
        }
        self.draw(ui);
        if self.settings_requested.take().is_some()
            && let Ok(action) = crate::screens::ai_gate::open_settings(ctx)
        {
            return action;
        }
        if std::mem::take(&mut self.switch_requested)
            && self.can_switch
            && let Some(books) = ctx.books.as_ref()
        {
            let current = self.run.as_ref().map(worker::Run::ledger_id);
            if let Ok(chooser) = crate::shell::navigate::bank_chooser_screen(books, current) {
                return ScreenAction::Replace(Box::new(chooser));
            }
        }
        ScreenAction::Stay
    }
}
