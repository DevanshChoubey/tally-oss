//! Masters screens. **Card U6** implements this module.
//!
//! Frozen interface (plan card U6):
//!
//! ```text
//! pub struct <Name>Screen { .. }
//! impl Screen for <Name>Screen { .. }
//! ```
//!
//! Here `<Name>` is `Masters`: one screen that lists, creates, alters and deletes every master
//! kind in [`MasterKind`], one kind at a time (spec 7).
//!
//! What it does, and where it lives:
//!
//! * A list per kind, sorted by name, with search over name, alias and GSTIN ([`list_rows`]).
//! * Alt+C creates ([`MastersScreen::begin_create`]), Ctrl+Enter alters the master under the
//!   cursor ([`MastersScreen::begin_alter`]), Alt+D deletes after a Y/N question
//!   ([`MastersScreen::request_delete`], [`MastersScreen::confirm_delete`]), Ctrl+A and Ctrl+S
//!   save ([`MastersScreen::save`]), Esc goes back ([`MastersScreen::escape`]), Alt+Left and
//!   Alt+Right change the kind.
//! * The screen never writes to the store (rule D3 belongs to the host). A save, or a confirmed
//!   delete, is queued as a [`MasterRequest`] that the host takes with
//!   [`MastersScreen::take_requests`], runs as one audited command, and answers by refreshing the
//!   books, or by calling [`MastersScreen::report_host_error`].
//! * The rules a form enforces are in the `draft` module, and apply to a test exactly as to a
//!   click: unique names and aliases, group trees without loops, nature only on primary groups,
//!   GSTIN and PAN checks, no deleting reserved groups or ledgers (spec 5 invariant 5), no
//!   deleting a master the books still use, and the company's feature switches.
//!
//! Rule C4 (the UI never sums anything): this screen shows an opening balance as stored and adds
//! nothing. The ledger list's closing balances are the engine's trial balance, asked for on the
//! API worker ([`balances`]). The item list's closing quantities and values, and its closing
//! stock total, are the engine's stock summary, asked for the same way ([`stock`]).
//!
//! Not built here, and said so rather than faked ([`MasterError::Unsupported`]):
//!
//! * Voucher types and batches: listed, not edited. Numbering has no verified behaviour yet, and
//!   batches belong to stock entry.
//! * Compound units, alternate units, per-date GST history, standard cost rates and opening stock:
//!   listed, kept as they are when the item is altered, not edited.
//! * The GST unit quantity code is checked for shape (three capital letters), not against the
//!   official list, which is not sourced.
//!
//! Known cost: the list is rebuilt each frame from the books. That is fine for thousands of
//! masters; a very large company needs the host to hand in a revision number so the list can be
//! cached (not asked for yet, nothing to key a cache on).

pub mod balances;
pub mod bills;
mod check;
mod command;
mod draft;
pub(crate) mod form_ui;
mod godown_form;
mod item_gst;
mod list;
mod look;
pub mod party_changes;
pub mod party_terms;
pub mod stock;
pub mod view;

use crate::i18n::Tr;
use egui::{Align, Id, Key, Layout, Modifiers, RichText, Ui};
use ledgerly_core::{Date, LedgerId, Outcome, Period, StockItemId, Unsupported};
use ledgerly_model::{Books, Features, MasterSnapshot, Masters, NumberingMethod, RegistrationType};

use command::command_for;
use list::snapshot_name;
use thiserror::Error;

use crate::screen::KeyHint;
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::{self, CommandReply};
use crate::theme::{SPACE_2, SPACE_3, TEXT_H2, TEXT_META};
use crate::ui::badge::BadgeKind;
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::card::card;
use crate::ui::empty::empty_state_with_icon;
use crate::ui::form::Stop;
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::prov::{self, ProvKind};
use crate::ui::tabs::tabs;
use crate::ui::{bold_font, tokens};
use crate::worker::{ApiWorker, Ticket};
use crate::{AppCtx, Screen, ScreenAction};
use ledgerly_api::{Command, CreatedId};

/// The methods of voucher numbering, in the order the numbering page lists them: Automatic,
/// Automatic (Manual Override), Manual, Multi-user Auto and None
/// (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07; round s38).
pub const NUMBERING_METHODS: [NumberingMethod; 5] = [
    NumberingMethod::Automatic,
    NumberingMethod::AutomaticManualOverride,
    NumberingMethod::Manual,
    NumberingMethod::MultiUserAuto,
    NumberingMethod::None,
];

pub use draft::{
    BankDraft, ClosingRow, CostCentreDraft, GodownDraft, GroupDraft, GstDraft, LedgerDraft,
    MasterDraft, PartyDraft, StandardPriceRow, StockItemDraft, TaxDraft, TreeDraft, UNASSIGNED_ID,
    UnitDraft, VoucherTypeDraft, creation_allowed, parse_rupees,
};
pub use form_ui::{address_id, line_ids, set_closing_allowed, set_more_details};
pub use item_gst::ItemGstRow;
pub use list::{MasterRow, list_rows, snapshot_of};
pub use look::filter_id;

// ---------------------------------------------------------------------------------------------
// Kinds, references, requests, errors
// ---------------------------------------------------------------------------------------------

/// A kind of master this screen lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MasterKind {
    /// Account group.
    Group,
    /// Ledger.
    Ledger,
    /// Voucher type (created and altered; not deleted).
    VoucherType,
    /// Unit of measure.
    Unit,
    /// Stock group.
    StockGroup,
    /// Stock item.
    StockItem,
    /// Godown.
    Godown,
    /// Batch (listed only).
    Batch,
    /// Cost category.
    CostCategory,
    /// Cost centre.
    CostCentre,
}

impl MasterKind {
    /// Every kind, in the order the tabs show them.
    pub const ALL: [MasterKind; 10] = [
        MasterKind::Group,
        MasterKind::Ledger,
        MasterKind::VoucherType,
        MasterKind::Unit,
        MasterKind::StockGroup,
        MasterKind::StockItem,
        MasterKind::Godown,
        MasterKind::Batch,
        MasterKind::CostCategory,
        MasterKind::CostCentre,
    ];

    /// The singular name, for messages.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            MasterKind::Group => "group",
            MasterKind::Ledger => "ledger",
            MasterKind::VoucherType => "voucher type",
            MasterKind::Unit => "unit",
            MasterKind::StockGroup => "stock group",
            MasterKind::StockItem => "stock item",
            MasterKind::Godown => "godown",
            MasterKind::Batch => "batch",
            MasterKind::CostCategory => "cost category",
            MasterKind::CostCentre => "cost centre",
        }
    }

    /// The translation key of the singular name.
    fn label_key(self) -> &'static str {
        match self {
            MasterKind::Group => "masters.kind.group",
            MasterKind::Ledger => "masters.kind.ledger",
            MasterKind::VoucherType => "masters.kind.voucher_type",
            MasterKind::Unit => "masters.kind.unit",
            MasterKind::StockGroup => "masters.kind.stock_group",
            MasterKind::StockItem => "masters.kind.stock_item",
            MasterKind::Godown => "masters.kind.godown",
            MasterKind::Batch => "masters.kind.batch",
            MasterKind::CostCategory => "masters.kind.cost_category",
            MasterKind::CostCentre => "masters.kind.cost_centre",
        }
    }

    /// The translation key of the plural name.
    fn plural_key(self) -> &'static str {
        match self {
            MasterKind::Group => "masters.kind_plural.group",
            MasterKind::Ledger => "masters.kind_plural.ledger",
            MasterKind::VoucherType => "masters.kind_plural.voucher_type",
            MasterKind::Unit => "masters.kind_plural.unit",
            MasterKind::StockGroup => "masters.kind_plural.stock_group",
            MasterKind::StockItem => "masters.kind_plural.stock_item",
            MasterKind::Godown => "masters.kind_plural.godown",
            MasterKind::Batch => "masters.kind_plural.batch",
            MasterKind::CostCategory => "masters.kind_plural.cost_category",
            MasterKind::CostCentre => "masters.kind_plural.cost_centre",
        }
    }

    /// The singular name in language `tr`.
    #[must_use]
    pub fn label_in(self, tr: &crate::i18n::Tr) -> String {
        tr.t(self.label_key())
    }

    /// The plural name in language `tr`.
    #[must_use]
    pub fn plural_in(self, tr: &crate::i18n::Tr) -> String {
        tr.t(self.plural_key())
    }

    /// The plural name, for tabs and titles.
    #[must_use]
    pub fn plural(self) -> &'static str {
        match self {
            MasterKind::Group => "Groups",
            MasterKind::Ledger => "Ledgers",
            MasterKind::VoucherType => "Voucher types",
            MasterKind::Unit => "Units",
            MasterKind::StockGroup => "Stock groups",
            MasterKind::StockItem => "Stock items",
            MasterKind::Godown => "Godowns",
            MasterKind::Batch => "Batches",
            MasterKind::CostCategory => "Cost categories",
            MasterKind::CostCentre => "Cost centres",
        }
    }
}

/// One master, named by kind and raw id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MasterRef {
    /// The kind.
    pub kind: MasterKind,
    /// The id inside that kind (the number inside `GroupId`, `LedgerId` and so on).
    pub id: u64,
}

/// What the host should do for a confirmed form or delete.
///
/// A [`MasterRequest::Create`] carries [`UNASSIGNED_ID`]; the store assigns the real id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MasterRequest {
    /// Create this master.
    Create(MasterSnapshot),
    /// Replace the master with the same id by this one.
    Alter(MasterSnapshot),
    /// Delete this master.
    Delete(MasterRef),
}

/// Why a form, a delete or a key did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MasterError {
    /// A name field is empty.
    #[error("{field} is empty; type one")]
    NameEmpty {
        /// The field.
        field: String,
    },
    /// The name or alias is used by another master of the same kind.
    #[error(
        "'{name}' is already used by another master of this kind; names and aliases must be unique"
    )]
    NameTaken {
        /// The repeated text.
        name: String,
    },
    /// A field is not acceptable.
    #[error("{field}: {reason}")]
    Invalid {
        /// The field.
        field: String,
        /// What is wrong and what to do.
        reason: String,
    },
    /// A reserved master may not change this way.
    #[error("'{name}' is a reserved master and cannot be {what}")]
    Reserved {
        /// The master.
        name: String,
        /// What was attempted.
        what: String,
    },
    /// Something in the books still refers to the master.
    #[error("'{name}' cannot be deleted: it is used by {by}")]
    InUse {
        /// The master.
        name: String,
        /// What uses it.
        by: String,
    },
    /// The company has switched the feature off.
    #[error("turn on the {feature} feature first (F11)")]
    FeatureOff {
        /// The feature's name.
        feature: &'static str,
    },
    /// The master no longer exists.
    #[error("that {kind} no longer exists")]
    NotFound {
        /// The kind, singular.
        kind: &'static str,
    },
    /// No behaviour is verified for this yet.
    #[error("{what} is not supported yet: {reason}")]
    Unsupported {
        /// What was asked.
        what: String,
        /// Why it is not available.
        reason: String,
    },
    /// Nothing is selected in the list.
    #[error("select a master in the list first")]
    NothingSelected,
    /// A form or a question is already open.
    #[error("finish or leave the open form first")]
    Busy,
    /// There is no form to save.
    #[error("no form is open")]
    NoForm,
    /// There is no delete to confirm.
    #[error("there is no delete to confirm")]
    NothingToConfirm,
    /// An amount does not fit.
    #[error(transparent)]
    Money(#[from] ledgerly_core::MoneyError),
}

impl MasterError {
    /// The message in the language the screen is showing. The text inside `reason`, `what` and
    /// `by` comes from the validation and the engine and is shown as it is.
    #[must_use]
    pub fn text(&self) -> String {
        use crate::i18n::{t, tf};
        match self {
            MasterError::NameEmpty { field } => tf(
                "masters.err.name_empty",
                &[("field", &crate::i18n::lit(field))],
            ),
            MasterError::NameTaken { name } => tf("masters.err.name_taken", &[("name", name)]),
            MasterError::Invalid { field, reason } => tf(
                "masters.err.invalid",
                &[("field", field), ("reason", reason)],
            ),
            MasterError::Reserved { name, what } => {
                let key = match what.as_str() {
                    "deleted" => "masters.err.reserved_deleted",
                    "moved to another group" => "masters.err.reserved_moved",
                    "moved or reclassified (only its name and aliases can change)" => {
                        "masters.err.reserved_reclassified"
                    }
                    other => return tf("masters.err.reserved", &[("name", name), ("what", other)]),
                };
                tf(key, &[("name", name)])
            }
            MasterError::InUse { name, by } => {
                tf("masters.err.in_use", &[("name", name), ("by", by)])
            }
            MasterError::FeatureOff { feature } => {
                tf("masters.err.feature_off", &[("feature", feature)])
            }
            MasterError::NotFound { kind } => tf("masters.err.not_found", &[("kind", kind)]),
            MasterError::Unsupported { what, reason } => tf(
                "masters.err.unsupported",
                &[("what", what), ("reason", reason)],
            ),
            MasterError::NothingSelected => t("masters.err.nothing_selected"),
            MasterError::Busy => t("masters.err.busy"),
            MasterError::NoForm => t("masters.err.no_form"),
            MasterError::NothingToConfirm => t("masters.err.nothing_to_confirm"),
            MasterError::Money(e) => e.to_string(),
        }
    }
}

impl From<Unsupported> for MasterError {
    fn from(u: Unsupported) -> Self {
        MasterError::Unsupported {
            what: u.what,
            reason: u.reason,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------------------------

/// Keys. Ctrl is `Modifiers::COMMAND`. Provisional until the key map (card U2) is merged and the
/// screen can ask it for its bindings (spec 7: keys are rebindable).
mod bindings {
    use egui::{Key, Modifiers};

    /// Save: Ctrl+A and Ctrl+S (spec 7).
    pub(super) const SAVE: [(Modifiers, Key); 2] =
        [(Modifiers::COMMAND, Key::A), (Modifiers::COMMAND, Key::S)];
    /// Create a master (spec 7: Alt+C).
    pub(super) const CREATE: (Modifiers, Key) = (Modifiers::ALT, Key::C);
    /// Alter the master under the cursor (spec 7: Ctrl+Enter).
    pub(super) const ALTER: (Modifiers, Key) = (Modifiers::COMMAND, Key::Enter);
    /// Delete the master under the cursor (spec 7: Alt+D).
    pub(super) const DELETE: (Modifiers, Key) = (Modifiers::ALT, Key::D);
    /// Previous master kind. Provisional: no source for this binding.
    pub(super) const PREV_KIND: (Modifiers, Key) = (Modifiers::ALT, Key::ArrowLeft);
    /// Next master kind. Provisional: no source for this binding.
    pub(super) const NEXT_KIND: (Modifiers, Key) = (Modifiers::ALT, Key::ArrowRight);
}

/// Which way the cursor moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Toward the top of the list.
    Up,
    /// Toward the bottom of the list.
    Down,
}

enum Notice {
    Error(String),
    Warn(String),
    Info(String),
}

struct FormState {
    draft: MasterDraft,
    initial: MasterDraft,
    editing: Option<u64>,
    /// The master being altered, as the form opened it.
    opened: Option<ledgerly_model::MasterSnapshot>,
    /// The draft as it was when Esc first asked whether to discard it.
    armed: Option<MasterDraft>,
    /// The form has just opened: its first field takes the keyboard (UX review F-03).
    fresh: bool,
    /// The field that had the keyboard last, and what kind of field it is. The form gives it back
    /// after another form was drawn in its place, or after Esc, which egui takes the keyboard on.
    at: Option<(Id, Stop)>,
    /// Where the keyboard goes when the form is drawn next.
    resume: Option<Resume>,
    /// The draft as it was when Enter on the last field asked whether to accept it. A second
    /// Enter there saves it; Esc, or any change, takes the question back.
    accepting: Option<MasterDraft>,
    /// The draft the last save refused: its error is shown until the draft changes.
    refused: Option<MasterDraft>,
}

#[derive(Clone, Copy)]
enum Resume {
    /// The field it was in.
    There,
    /// The field after it: a master was made for it, and it now holds that master.
    Next,
}

impl FormState {
    /// Notes the field that has the keyboard, or gives the keyboard back when the form asked.
    fn keep_keyboard(&mut self, ctx: &egui::Context) {
        let form = form_ui::form_id();
        if std::mem::take(&mut self.fresh) {
            self.resume = None;
            crate::ui::form::focus_first(ctx, form);
            return;
        }
        match (self.resume.take(), self.at) {
            (Some(Resume::Next), Some((id, Stop::Pick))) => {
                crate::ui::form::focus_next_of(ctx, form, id);
            }
            (Some(Resume::There), Some((id, Stop::Pick))) => {
                crate::ui::pick::focus_closed(ctx, id);
            }
            (Some(Resume::There | Resume::Next), Some((id, Stop::Line | Stop::Switch))) => {
                ctx.memory_mut(|m| m.request_focus(id));
            }
            (Some(Resume::There | Resume::Next), None) => {
                crate::ui::form::focus_first(ctx, form);
            }
            (None, _) => {
                let on = ctx.memory(egui::Memory::focused);
                let stop = crate::ui::form::stops(ctx, form)
                    .into_iter()
                    .find(|(id, _)| Some(*id) == on);
                if stop.is_some() {
                    self.at = stop;
                }
            }
        }
    }
}

enum Mode {
    List,
    Form(Box<FormState>),
    ConfirmDelete(MasterRef),
}

enum EscState {
    List,
    Confirm,
    Form { dirty: bool, armed: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModeTag {
    List,
    Form,
    Confirm,
}

enum KeyCmd {
    Open,
    Save,
    Create,
    Alter,
    Delete,
    Escape,
    Up,
    Down,
    PrevKind,
    NextKind,
    Yes,
    No,
}

/// A command waiting to be sent, with what its form showed.
struct Queued {
    /// The master being altered, as its form opened it.
    opened: Option<ledgerly_model::MasterSnapshot>,
    cmd: Command,
    /// What the form changes of a party's credit limit and MSME details.
    terms: Option<party_terms::TermsChange>,
}

/// The masters screen (card U6).
pub struct MastersScreen {
    /// The strings of the language the user chose, set each frame from the app context.
    tr: crate::i18n::Tr,
    kind: MasterKind,
    filter: String,
    selected: Option<MasterRef>,
    mode: Mode,
    notice: Option<Notice>,
    requests: Vec<MasterRequest>,
    /// Commands waiting to be sent, oldest first. One runs at a time.
    commands: std::collections::VecDeque<Queued>,
    /// The masters of the alterations in `requests`, as their forms opened them, in order.
    opened: std::collections::VecDeque<ledgerly_model::MasterSnapshot>,
    /// What the forms behind the creates and alterations in `requests` change of a party's credit
    /// limit and MSME details, in order (round s111).
    terms: std::collections::VecDeque<Option<party_terms::TermsChange>>,
    /// The read of what is stored of them for the ledger being altered.
    terms_read: Latest<(LedgerId, Result<ledgerly_api::PartyTerms, String>)>,
    /// The command the worker is running, if any. While it runs the screen takes no keys.
    posting: Option<Ticket<CommandReply>>,
    /// A ledger name to open the create form with, on the first frame that has books (the
    /// palette's `Create ledger "<name>"`).
    pending_create: Option<String>,
    /// What a supplier's bill prints of the ledger the form is opened for (round s112): its GSTIN,
    /// empty for a supplier that prints none.
    pending_supplier: Option<String>,
    /// A ledger whose alter form opens as soon as the books are there (the ledger drill's Alter
    /// ledger button).
    pending_alter: Option<LedgerId>,
    /// Scroll the list to the cursor on the next frame (after J, K, Up or Down).
    scroll_to_selected: bool,
    /// The ledger list's Balance column, from the engine.
    balances: balances::LedgerBalances,
    /// The copy of the books and the date the balances were last asked for, so a change to
    /// either asks again.
    balances_for: Option<(crate::shell::BooksPrint, Result<Date, String>)>,
    /// The item list's Stock and value columns and its total line, from the engine.
    stock: stock::ItemStockFigures,
    /// The copy of the books and the period the stock figures were last asked for.
    stock_for: Option<(crate::shell::BooksPrint, Result<Period, String>)>,
    /// The Open bills card of the altered bill-wise party, from the engine.
    bills: bills::PartyBills,
    /// The copy of the books, the party and the period its bills were last asked for.
    bills_for: Option<(crate::shell::BooksPrint, LedgerId, Result<Period, String>)>,
    /// The ledger form waiting under a group form that Alt+C opened for its Under field.
    parent: Option<Box<FormState>>,
    /// A master created from a field of the form under it (a ledger's Under, a stock item's
    /// Under or Unit) is on its way to the engine: when it is created, its id goes into that
    /// field.
    awaiting_group: bool,
    /// The form whose master was sent last, kept until the engine has answered: a refused master
    /// comes back to be put right, with everything typed in it.
    sent: Option<Box<FormState>>,
    /// This screen makes one master for a voucher under it ([`crate::screens::create_on_top`]):
    /// it draws the form alone, with no list to go back to.
    on_top: bool,
    /// What the engine created last, for that voucher.
    created: Option<CreatedId>,
    /// The price levels the price lists name, from the engine (round s25), offered by a party's
    /// "Pricing level applicable".
    levels: crate::screens::price_levels::PriceLevels,
}

impl Default for MastersScreen {
    fn default() -> Self {
        MastersScreen::new()
    }
}

impl MastersScreen {
    /// A screen showing the ledgers.
    #[must_use]
    pub fn new() -> Self {
        MastersScreen::with_kind(MasterKind::Ledger)
    }

    /// A screen showing `kind`.
    #[must_use]
    pub fn with_kind(kind: MasterKind) -> Self {
        MastersScreen {
            tr: crate::i18n::Tr::default(),
            kind,
            filter: String::new(),
            selected: None,
            mode: Mode::List,
            notice: None,
            requests: Vec::new(),
            commands: std::collections::VecDeque::new(),
            opened: std::collections::VecDeque::new(),
            terms: std::collections::VecDeque::new(),
            terms_read: Latest::default(),
            posting: None,
            pending_create: None,
            pending_supplier: None,
            pending_alter: None,
            scroll_to_selected: false,
            balances: balances::LedgerBalances::new(),
            balances_for: None,
            stock: stock::ItemStockFigures::new(),
            stock_for: None,
            bills: bills::PartyBills::new(),
            bills_for: None,
            parent: None,
            awaiting_group: false,
            sent: None,
            on_top: false,
            created: None,
            levels: crate::screens::price_levels::PriceLevels::new(),
        }
    }

    /// A ledger list that opens the create form with `name` filled in, as soon as the books are
    /// there (the palette's `Create ledger "<name>"`, `design/mock-v2/index.html:1129`). A form
    /// that cannot open says why, as Alt+C does.
    #[must_use]
    pub fn creating_ledger(name: impl Into<String>) -> Self {
        let mut screen = MastersScreen::with_kind(MasterKind::Ledger);
        screen.pending_create = Some(name.into());
        screen
    }

    /// A create form for one master of `kind` named `name`, drawn on top of a voucher.
    pub(crate) fn one_for_a_voucher(kind: MasterKind, name: &str) -> Self {
        let mut screen = MastersScreen::with_kind(kind);
        screen.pending_create = Some(name.to_owned());
        screen.on_top = true;
        screen
    }

    /// [`Self::one_for_a_voucher`] for the supplier of a bill, with the GSTIN it prints.
    pub(crate) fn one_supplier(name: &str, gstin: Option<&str>) -> Self {
        let mut screen = Self::one_for_a_voucher(MasterKind::Ledger, name);
        screen.pending_supplier = Some(gstin.unwrap_or_default().to_owned());
        screen
    }

    /// What the engine created since the last call.
    pub(crate) fn take_created(&mut self) -> Option<CreatedId> {
        self.created.take()
    }

    /// Whether the screen has nothing more to do for the voucher under it: no form is open and
    /// nothing is on its way to the engine.
    pub(crate) fn is_done(&self) -> bool {
        matches!(self.mode, Mode::List)
            && self.pending_create.is_none()
            && self.posting.is_none()
            && self.commands.is_empty()
            && self.requests.is_empty()
    }

    /// A ledger list that opens the alter form of `ledger` as soon as the books are there (the
    /// ledger drill's "Alter ledger", index.html:1620). A form that cannot open says why, as
    /// Ctrl+Enter does.
    #[must_use]
    pub fn altering_ledger(ledger: LedgerId) -> Self {
        let mut screen = MastersScreen::with_kind(MasterKind::Ledger);
        screen.pending_alter = Some(ledger);
        screen
    }

    /// Opens the alter form the screen was made for, if any, now that `books` are there.
    fn start_pending_alter(&mut self, books: &Books) {
        let Some(ledger) = self.pending_alter.take() else {
            return;
        };
        self.select(MasterRef {
            kind: MasterKind::Ledger,
            id: ledger.0,
        });
        drop(self.begin_alter(books));
    }

    /// Opens the create form the screen was made for, if any, now that `books` are there.
    fn start_pending_create(&mut self, books: &Books) {
        let Some(name) = self.pending_create.take() else {
            return;
        };
        if self.begin_create(books).is_err() {
            return;
        }
        let supplier = self.pending_supplier.take();
        if let Some(draft) = self.draft_mut() {
            draft.set_name(name);
            if let (MasterDraft::Ledger(ledger), Some(gstin)) = (draft, supplier) {
                ledger.fill_supplier(books, Some(gstin).filter(|g| !g.is_empty()));
            }
        }
        // The name came from the voucher's field: Esc on a form nothing was typed in closes it.
        if self.on_top
            && let Mode::Form(form) = &mut self.mode
        {
            form.initial = form.draft.clone();
        }
    }

    /// The kind being listed.
    #[must_use]
    pub fn kind(&self) -> MasterKind {
        self.kind
    }

    /// Switches the list to `kind`, clearing the cursor. Ignored while a form or a question is
    /// open.
    pub fn select_kind(&mut self, kind: MasterKind) {
        if matches!(self.mode, Mode::List) && self.kind != kind {
            self.kind = kind;
            self.selected = None;
            self.notice = None;
        }
    }

    /// The search text.
    #[must_use]
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Sets the search text. Ignored while a form or a question is open.
    pub fn set_filter(&mut self, text: &str) {
        if matches!(self.mode, Mode::List) {
            text.clone_into(&mut self.filter);
        }
    }

    /// The master under the cursor.
    #[must_use]
    pub fn selected(&self) -> Option<MasterRef> {
        self.selected
    }

    /// Puts the cursor on `target` (and shows its kind). Ignored while a form or a question is
    /// open.
    pub fn select(&mut self, target: MasterRef) {
        if matches!(self.mode, Mode::List) {
            self.kind = target.kind;
            self.selected = Some(target);
        }
    }

    /// The rows the list shows now.
    #[must_use]
    pub fn rows(&self, masters: &Masters) -> Vec<MasterRow> {
        list_rows(masters, self.kind, &self.filter)
    }

    /// Moves the cursor one row. With nothing selected, either direction lands on the first row.
    pub fn move_selection(&mut self, masters: &Masters, step: Step) {
        let rows = self.rows(masters);
        let current = self
            .selected
            .and_then(|s| rows.iter().position(|r| r.master == s));
        let next = match (current, step) {
            (None, _) => 0,
            (Some(i), Step::Up) => i.saturating_sub(1),
            (Some(i), Step::Down) => i.saturating_add(1).min(rows.len().saturating_sub(1)),
        };
        self.selected = rows.get(next).map(|r| r.master);
    }

    /// `true` while a create or alter form is open.
    #[must_use]
    pub fn is_form_open(&self) -> bool {
        matches!(self.mode, Mode::Form(_))
    }

    /// The open form.
    #[must_use]
    pub fn draft(&self) -> Option<&MasterDraft> {
        match &self.mode {
            Mode::Form(f) => Some(&f.draft),
            Mode::List | Mode::ConfirmDelete(_) => None,
        }
    }

    /// The open form, for editing.
    pub fn draft_mut(&mut self) -> Option<&mut MasterDraft> {
        match &mut self.mode {
            Mode::Form(f) => Some(&mut f.draft),
            Mode::List | Mode::ConfirmDelete(_) => None,
        }
    }

    /// Whether Save is blocked: the open ledger form's GSTIN is filled in and fails its check
    /// (index.html `masters.gstin-error` disables Save while the GSTIN is wrong).
    #[must_use]
    pub fn save_is_blocked(&self) -> bool {
        match self.draft() {
            Some(MasterDraft::Ledger(d)) => {
                d.party.as_ref().is_some_and(view::party_number_invalid)
            }
            Some(
                MasterDraft::Group(_)
                | MasterDraft::Unit(_)
                | MasterDraft::StockGroup(_)
                | MasterDraft::StockItem(_)
                | MasterDraft::Godown(_)
                | MasterDraft::CostCategory(_)
                | MasterDraft::CostCentre(_)
                | MasterDraft::VoucherType(_),
            )
            | None => false,
        }
    }

    /// Whether the open form is a new stock item, which the mock draws as its own page
    /// (index.html `masters.create-item`).
    fn is_new_stock_item(&self) -> bool {
        matches!(&self.mode, Mode::Form(f)
            if f.editing.is_none() && matches!(f.draft, MasterDraft::StockItem(_)))
    }

    /// The id of the master the open form alters; `None` for a create form or no form.
    #[must_use]
    pub fn editing(&self) -> Option<u64> {
        match &self.mode {
            Mode::Form(f) => f.editing,
            Mode::List | Mode::ConfirmDelete(_) => None,
        }
    }

    /// The master a delete question is about.
    #[must_use]
    pub fn pending_delete(&self) -> Option<MasterRef> {
        match &self.mode {
            Mode::ConfirmDelete(t) => Some(*t),
            Mode::List | Mode::Form(_) => None,
        }
    }

    /// The error message shown now, if any.
    #[must_use]
    pub fn error_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Error(s)) => Some(s),
            Some(Notice::Warn(_) | Notice::Info(_)) | None => None,
        }
    }

    /// The warning or information message shown now, if any.
    #[must_use]
    pub fn note_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Warn(s) | Notice::Info(s)) => Some(s),
            Some(Notice::Error(_)) | None => None,
        }
    }

    /// Takes the requests queued for the host, oldest first.
    pub fn take_requests(&mut self) -> Vec<MasterRequest> {
        self.terms.clear();
        std::mem::take(&mut self.requests)
    }

    /// The host could not run a request; shows why. The books are unchanged, so the user can try
    /// again.
    pub fn report_host_error(&mut self, message: &str) {
        self.notice = Some(Notice::Error(message.to_owned()));
    }

    fn record<T>(&mut self, result: Result<T, MasterError>) -> Result<T, MasterError> {
        if let Err(e) = &result {
            self.notice = Some(Notice::Error(e.text()));
        }
        result
    }

    /// The voucher type form's foot (mock states `masters.voucher-type-create`, `-manual` and
    /// `-alter`): what a new type copies, what Manual numbering asks, or what printing after
    /// saving does.
    fn voucher_type_foot(&self, d: &VoucherTypeDraft, altering: bool) -> String {
        if d.method == NumberingMethod::Manual {
            return self.tr.t("masters.voucher_type.foot_manual");
        }
        match (&d.stored, altering) {
            (Some(_), true) => self.tr.t("masters.voucher_type.foot"),
            (Some(parent), false) => self.tr.tf(
                "masters.voucher_type.foot_create",
                &[("type", &parent.name)],
            ),
            (None, _) => self.tr.t("masters.voucher_type.foot_choose"),
        }
    }

    fn require_list(&self) -> Result<(), MasterError> {
        if matches!(self.mode, Mode::List) {
            Ok(())
        } else {
            Err(MasterError::Busy)
        }
    }

    fn open_form(&mut self, draft: MasterDraft, editing: Option<u64>) {
        self.notice = None;
        self.mode = Mode::Form(Box::new(FormState {
            initial: draft.clone(),
            draft,
            editing,
            opened: None,
            armed: None,
            fresh: true,
            at: None,
            resume: None,
            accepting: None,
            refused: None,
        }));
    }

    /// Opens an empty form for the kind being listed.
    ///
    /// # Errors
    /// [`MasterError::Busy`] with a form open, [`MasterError::FeatureOff`] when the company has
    /// switched the kind's feature off, [`MasterError::Unsupported`] for voucher types and
    /// batches.
    pub fn begin_create(&mut self, books: &Books) -> Result<(), MasterError> {
        let result = self.begin_create_inner(books);
        self.record(result)
    }

    fn begin_create_inner(&mut self, books: &Books) -> Result<(), MasterError> {
        self.require_list()?;
        creation_allowed(self.kind, &books.company.features)?;
        match MasterDraft::blank(self.kind) {
            Outcome::Value(d) => {
                self.open_form(d, None);
                Ok(())
            }
            Outcome::Unsupported(u) => Err(u.into()),
        }
    }

    /// Opens the form for the master under the cursor.
    ///
    /// # Errors
    /// [`MasterError::Busy`], [`MasterError::NothingSelected`], [`MasterError::NotFound`] when the
    /// master has gone, [`MasterError::Unsupported`] for kinds and shapes this screen does not
    /// edit.
    pub fn begin_alter(&mut self, books: &Books) -> Result<(), MasterError> {
        let result = self.begin_alter_inner(books);
        self.record(result)
    }

    fn begin_alter_inner(&mut self, books: &Books) -> Result<(), MasterError> {
        self.require_list()?;
        let target = self.selected.ok_or(MasterError::NothingSelected)?;
        let snapshot = snapshot_of(&books.masters, target).ok_or(MasterError::NotFound {
            kind: target.kind.label(),
        })?;
        match MasterDraft::from_existing(&snapshot) {
            Outcome::Value(d) => {
                self.open_form(d, Some(target.id));
                if let Mode::Form(form) = &mut self.mode {
                    form.opened = Some(snapshot);
                    // What is kept beside a ledger is read once the form is open.
                    for draft in [&mut form.draft, &mut form.initial] {
                        if let MasterDraft::Ledger(d) = draft {
                            d.terms.stored = party_terms::Stored::Reading;
                        }
                    }
                }
                Ok(())
            }
            Outcome::Unsupported(u) => Err(u.into()),
        }
    }

    /// Checks the open form and queues a [`MasterRequest::Create`] or [`MasterRequest::Alter`].
    ///
    /// # Errors
    /// [`MasterError::NoForm`], or whatever [`MasterDraft::build`] finds wrong; the form stays
    /// open so the user can fix it.
    pub fn save(&mut self, books: &Books) -> Result<(), MasterError> {
        let result = self.save_inner(books);
        if result.is_err()
            && let Mode::Form(form) = &mut self.mode
        {
            form.refused = Some(form.draft.clone());
        }
        self.record(result)
    }

    fn save_inner(&mut self, books: &Books) -> Result<(), MasterError> {
        let Mode::Form(form) = &self.mode else {
            return Err(MasterError::NoForm);
        };
        let editing = form.editing;
        let snapshot = form.draft.build(books, editing)?;
        let opened = form.opened.clone();
        let terms = match &form.draft {
            MasterDraft::Ledger(d) => d.terms.change(books, d.group)?,
            MasterDraft::Group(_)
            | MasterDraft::Unit(_)
            | MasterDraft::StockGroup(_)
            | MasterDraft::StockItem(_)
            | MasterDraft::Godown(_)
            | MasterDraft::CostCategory(_)
            | MasterDraft::CostCentre(_)
            | MasterDraft::VoucherType(_) => None,
        };
        let name = snapshot_name(&snapshot).to_owned();
        let request = if editing.is_some() {
            self.opened.extend(opened);
            MasterRequest::Alter(snapshot)
        } else {
            MasterRequest::Create(snapshot)
        };
        self.requests.push(request);
        self.terms.push_back(terms);
        if let Mode::Form(form) = std::mem::replace(&mut self.mode, Mode::List) {
            self.sent = Some(form);
        }
        if let Some(mut parent) = self.parent.take() {
            parent.resume = Some(Resume::Next);
            // The group made from the ledger's Under field: back to the ledger, whose Under
            // takes the group's id when the engine has created it.
            self.mode = Mode::Form(parent);
            self.awaiting_group = true;
            self.notice = Some(Notice::Info(crate::i18n::tf(
                "masters.sent_under_ledger",
                &[("name", &name)],
            )));
            return Ok(());
        }
        if editing.is_none() {
            self.selected = None;
        }
        self.notice = Some(Notice::Info(crate::i18n::tf(
            "masters.sent_saved",
            &[("name", &name)],
        )));
        Ok(())
    }

    /// Asks whether to delete the master under the cursor, after checking nothing blocks it.
    ///
    /// # Errors
    /// [`MasterError::Busy`], [`MasterError::NothingSelected`], [`MasterError::Reserved`] for a
    /// reserved group or ledger (spec 5 invariant 5), [`MasterError::InUse`] when the books still
    /// refer to it, [`MasterError::Unsupported`] for voucher types and batches.
    pub fn request_delete(&mut self, books: &Books) -> Result<(), MasterError> {
        let result = self.request_delete_inner(books);
        self.record(result)
    }

    fn request_delete_inner(&mut self, books: &Books) -> Result<(), MasterError> {
        self.require_list()?;
        let target = self.selected.ok_or(MasterError::NothingSelected)?;
        check::delete_blockers(books, target)?;
        self.notice = None;
        self.mode = Mode::ConfirmDelete(target);
        Ok(())
    }

    /// The user answered yes: queues a [`MasterRequest::Delete`], after checking again.
    ///
    /// # Errors
    /// [`MasterError::NothingToConfirm`], or the reason the delete is no longer allowed.
    pub fn confirm_delete(&mut self, books: &Books) -> Result<(), MasterError> {
        let result = self.confirm_delete_inner(books);
        self.record(result)
    }

    fn confirm_delete_inner(&mut self, books: &Books) -> Result<(), MasterError> {
        let Mode::ConfirmDelete(target) = self.mode else {
            return Err(MasterError::NothingToConfirm);
        };
        self.mode = Mode::List;
        check::delete_blockers(books, target)?;
        self.requests.push(MasterRequest::Delete(target));
        self.selected = None;
        self.notice = Some(Notice::Info(self.tr.t("masters.notice.delete_sent")));
        Ok(())
    }

    /// Enter on the form's last field: the first time, asks whether to accept the master; Enter
    /// again saves it (Ctrl+A saves at once). A change to the draft in between takes the question
    /// back. The product this follows asks "Accept?" at the end of a master; see
    /// `design/PARITY-GAPS.md`, "UX review (s29)".
    fn accept_or_ask(&mut self, books: &Books) {
        let Mode::Form(f) = &mut self.mode else {
            return;
        };
        if f.accepting.as_ref() == Some(&f.draft) {
            f.accepting = None;
            drop(self.save(books));
        } else {
            f.accepting = Some(f.draft.clone());
            self.notice = Some(Notice::Info(self.tr.t("masters.notice.accept")));
        }
    }

    /// Esc: closes a question, leaves a form (asking once if it holds changes), clears the
    /// search, and finally leaves the screen.
    pub fn escape(&mut self) -> ScreenAction {
        let state = match &self.mode {
            Mode::List => EscState::List,
            Mode::ConfirmDelete(_) => EscState::Confirm,
            Mode::Form(f) => EscState::Form {
                dirty: f.draft != f.initial,
                armed: f.armed.as_ref() == Some(&f.draft),
            },
        };
        match state {
            EscState::List => {
                if self.filter.is_empty() {
                    return ScreenAction::Pop;
                }
                self.filter.clear();
            }
            EscState::Confirm => self.mode = Mode::List,
            EscState::Form { dirty, armed } => {
                if !dirty || armed {
                    self.mode = self.parent.take().map_or(Mode::List, |mut under| {
                        under.resume = Some(Resume::There);
                        Mode::Form(under)
                    });
                    self.notice = None;
                } else {
                    if let Mode::Form(f) = &mut self.mode {
                        f.armed = Some(f.draft.clone());
                        f.resume = Some(Resume::There);
                    }
                    self.notice = Some(Notice::Warn(self.tr.t("masters.notice.unsaved")));
                }
            }
        }
        ScreenAction::Stay
    }

    /// Alt+C in a form: opens a form for the master the field with the keyboard takes, keeping
    /// this one to come back to. "To create another master on the fly while creating masters and
    /// vouchers" (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read
    /// 2026-12-05). A ledger's only master field is Under, so Alt+C anywhere in it means Under
    /// (<https://help.tallysolutions.com/ledgers-in-tallyprime/>); a stock item has two, Under (a
    /// stock group) and Unit
    /// (<https://help.tallysolutions.com/tally-prime/inventory/manage-stock-item-tally/>). The
    /// other forms have no such field here.
    fn begin_under(&mut self, ctx: &egui::Context) {
        if self.parent.is_some() {
            return;
        }
        let Mode::Form(form) = &self.mode else {
            return;
        };
        let (kind, field) = match &form.draft {
            MasterDraft::Ledger(_) => (MasterKind::Group, form_ui::LEDGER_UNDER),
            MasterDraft::StockItem(_) if form_ui::on_pick(ctx, form_ui::ITEM_UNDER) => {
                (MasterKind::StockGroup, form_ui::ITEM_UNDER)
            }
            MasterDraft::StockItem(_) if form_ui::on_pick(ctx, form_ui::ITEM_UNIT) => {
                (MasterKind::Unit, form_ui::ITEM_UNIT)
            }
            MasterDraft::StockItem(_)
            | MasterDraft::Group(_)
            | MasterDraft::Unit(_)
            | MasterDraft::StockGroup(_)
            | MasterDraft::Godown(_)
            | MasterDraft::CostCategory(_)
            | MasterDraft::CostCentre(_)
            | MasterDraft::VoucherType(_) => return,
        };
        let mut blank = match MasterDraft::blank(kind) {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => {
                self.notice = Some(Notice::Error(MasterError::from(u).text()));
                return;
            }
        };
        if let Some(name) = form_ui::typed_in_pick(ctx, field) {
            blank.set_name(name);
        }
        let Mode::Form(under) = std::mem::replace(&mut self.mode, Mode::List) else {
            return;
        };
        self.parent = Some(under);
        self.open_form(blank, None);
        self.notice = Some(Notice::Info(self.tr.t("masters.notice.on_the_fly")));
    }

    /// The engine created a master. One made from a field of the form under it goes into that
    /// field.
    fn master_created(&mut self, created: Option<CreatedId>) {
        self.sent = None;
        let Some(created) = created else {
            return;
        };
        if !std::mem::take(&mut self.awaiting_group) {
            self.created = Some(created);
            return;
        }
        let Mode::Form(form) = &mut self.mode else {
            return;
        };
        match (&mut form.draft, created) {
            (MasterDraft::Ledger(d), CreatedId::Group(id)) => d.group = Some(id),
            (MasterDraft::StockItem(d), CreatedId::StockGroup(id)) => d.group = Some(id),
            (MasterDraft::StockItem(d), CreatedId::Unit(id)) => d.unit = Some(id),
            (
                MasterDraft::Ledger(_)
                | MasterDraft::StockItem(_)
                | MasterDraft::Group(_)
                | MasterDraft::Unit(_)
                | MasterDraft::StockGroup(_)
                | MasterDraft::Godown(_)
                | MasterDraft::CostCategory(_)
                | MasterDraft::CostCentre(_)
                | MasterDraft::VoucherType(_),
                CreatedId::Group(_)
                | CreatedId::Ledger(_)
                | CreatedId::Unit(_)
                | CreatedId::StockGroup(_)
                | CreatedId::StockItem(_)
                | CreatedId::Godown(_)
                | CreatedId::Batch(_)
                | CreatedId::CostCategory(_)
                | CreatedId::CostCentre(_)
                | CreatedId::Currency(_),
            ) => {}
        }
    }

    /// The engine refused the master sent last: its form comes back with what was typed in it.
    fn master_refused(&mut self) {
        let Some(mut form) = self.sent.take() else {
            return;
        };
        form.resume = Some(Resume::There);
        let under = std::mem::replace(&mut self.mode, Mode::Form(form));
        if std::mem::take(&mut self.awaiting_group)
            && let Mode::Form(under) = under
        {
            self.parent = Some(under);
        }
    }

    fn mode_tag(&self) -> ModeTag {
        match self.mode {
            Mode::List => ModeTag::List,
            Mode::Form(_) => ModeTag::Form,
            Mode::ConfirmDelete(_) => ModeTag::Confirm,
        }
    }

    fn handle_key(&mut self, ctx: &egui::Context, books: &Books, cmd: &KeyCmd) -> ScreenAction {
        // A failed command leaves its message in the notice; there is nothing more to do here.
        match cmd {
            KeyCmd::Open => return self.open_selected(books),
            KeyCmd::Save => drop(self.save(books)),
            KeyCmd::Create => {
                if matches!(self.mode, Mode::Form(_)) {
                    self.begin_under(ctx);
                } else {
                    drop(self.begin_create(books));
                }
            }
            KeyCmd::Alter => drop(self.begin_alter(books)),
            KeyCmd::Delete => drop(self.request_delete(books)),
            KeyCmd::Yes => drop(self.confirm_delete(books)),
            KeyCmd::No => self.mode = Mode::List,
            KeyCmd::Up => {
                self.move_selection(&books.masters, Step::Up);
                self.scroll_to_selected = true;
            }
            KeyCmd::Down => {
                self.move_selection(&books.masters, Step::Down);
                self.scroll_to_selected = true;
            }
            KeyCmd::PrevKind => {
                let to = view::step_shown(self.kind, false, &books.company.features);
                self.select_kind(to);
            }
            KeyCmd::NextKind => {
                let to = view::step_shown(self.kind, true, &books.company.features);
                self.select_kind(to);
            }
            KeyCmd::Escape => {
                if let Mode::Form(f) = &mut self.mode
                    && f.accepting.take().is_some()
                {
                    // Esc answers the accept question with No: back to the form, as it was.
                    f.resume = Some(Resume::There);
                    self.notice = None;
                    return ScreenAction::Stay;
                }
                return self.escape();
            }
        }
        ScreenAction::Stay
    }
}

/// Consumes the press of exactly `key` with exactly `modifiers` held, and reports whether there was
/// one. egui's `consume_key` also accepts extra Alt or Shift, so a plain-Y question would take
/// Shift+Y as a yes.
fn consume_exact(input: &mut egui::InputState, key: Key, modifiers: Modifiers) -> bool {
    crate::keymap::take_press(input, |pressed, held, _repeat| {
        pressed == key && held.matches_exact(modifiers)
    })
}

fn read_keys(ui: &Ui, tag: ModeTag, kind: MasterKind) -> Vec<KeyCmd> {
    let mut out = Vec::new();
    // J and K move only while no field has the keyboard, so they still type into the filter.
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    ui.ctx().input_mut(|i| match tag {
        ModeTag::Form => {
            let mut save = false;
            for (modifiers, key) in bindings::SAVE {
                // Consume every binding, so one key press never reaches a widget.
                save |= i.consume_key(modifiers, key);
            }
            if save {
                out.push(KeyCmd::Save);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(KeyCmd::Escape);
            }
            let (modifiers, key) = bindings::CREATE;
            if consume_exact(i, key, modifiers) {
                out.push(KeyCmd::Create);
            }
        }
        ModeTag::Confirm => {
            // Plain keys only: a Shift+Y or Alt+Y must not answer a permanent delete.
            if consume_exact(i, Key::Y, Modifiers::NONE) {
                out.push(KeyCmd::Yes);
            }
            if consume_exact(i, Key::N, Modifiers::NONE) {
                out.push(KeyCmd::No);
            }
            if consume_exact(i, Key::Escape, Modifiers::NONE) {
                out.push(KeyCmd::Escape);
            }
        }
        ModeTag::List => {
            let table = [
                (bindings::CREATE, KeyCmd::Create),
                (bindings::ALTER, KeyCmd::Alter),
                (bindings::DELETE, KeyCmd::Delete),
                (bindings::PREV_KIND, KeyCmd::PrevKind),
                (bindings::NEXT_KIND, KeyCmd::NextKind),
                ((Modifiers::NONE, Key::ArrowUp), KeyCmd::Up),
                ((Modifiers::NONE, Key::ArrowDown), KeyCmd::Down),
                ((Modifiers::NONE, Key::Escape), KeyCmd::Escape),
            ];
            for ((modifiers, key), cmd) in table {
                if i.consume_key(modifiers, key) {
                    out.push(cmd);
                }
            }
            if !typing {
                if consume_exact(i, Key::J, Modifiers::NONE) {
                    out.push(KeyCmd::Down);
                }
                if consume_exact(i, Key::K, Modifiers::NONE) {
                    out.push(KeyCmd::Up);
                }
            }
            // Enter opens a ledger's vouchers; the other kinds have nothing to open
            // (index.html:1797-1799).
            if kind == MasterKind::Ledger && consume_exact(i, Key::Enter, Modifiers::NONE) {
                out.push(KeyCmd::Open);
            }
        }
    });
    out
}

/// The subtitle under the page title (mock v2).
/// The gap under the tabs' rule (`.tabs{margin-bottom:14px}`, index.html:139).
const TABS_GAP: f32 = 14.0;
/// The widest the create form grows (`style="max-width:880px"`, index.html:1808).
const FORM_MAX_WIDTH: f32 = 880.0;
/// What a cell shows where a figure is not available yet.
const NOT_AVAILABLE: &str = "\u{2014}";
/// The header tooltip of a column whose figures the engine does not supply to this screen yet.
/// What the open bills card says before the engine's answer.
/// The ledger list's columns (index.html:1796), with the Balance heading's hover text and its
/// "engine" chip set from what the balances are now.
fn ledger_cols(balances: &balances::LedgerBalances, tr: &crate::i18n::Tr) -> [look::Col; 4] {
    let mut cols = ledger_base_cols(tr);
    if let Some(balance) = cols.last_mut() {
        balance.hint = balances.heading_hint().map(str::to_owned);
        balance.tag = balance
            .hint
            .is_none()
            .then_some(prov::label(ProvKind::Engine));
    }
    cols
}

/// The ledger list's columns before the balances are known. Widths are read off the mock's
/// capture at 1280 by 800; the ledger name takes what is left.
fn ledger_base_cols(tr: &crate::i18n::Tr) -> [look::Col; 4] {
    [
        look::Col {
            label: tr.t("masters.col.ledger"),
            width: None,
            numeric: false,
            hint: None,
            tag: None,
        },
        look::Col {
            label: tr.t("masters.col.group"),
            width: Some(276.0),
            numeric: false,
            hint: None,
            tag: None,
        },
        look::Col {
            label: "GSTIN".to_owned(),
            width: Some(200.0),
            numeric: false,
            hint: None,
            tag: None,
        },
        look::Col {
            label: tr.t("masters.col.balance"),
            width: Some(197.0),
            numeric: true,
            hint: Some(tr.t("masters.note.not_available")),
            tag: None,
        },
    ]
}

/// The least width of the ledger form that keeps its open bills beside it; under it, they go below
/// (round s111: on a 1024 window "SI/0412" was "SI/0..." and the days ran off the card).
const BESIDE_BILLS: f32 = 560.0;

/// The stock item list's columns (index.html:1798), with the Stock and value headings' hover
/// text and the value's "stock engine" chip set from what the figures are now.
fn item_cols(figures: &stock::ItemStockFigures, tr: &crate::i18n::Tr) -> [look::Col; 5] {
    let mut cols = item_base_cols(tr);
    let hint = figures.heading_hint();
    let [.., qty, value] = &mut cols;
    qty.hint = hint.map(str::to_owned);
    value.hint = hint.map(str::to_owned);
    value.tag = hint.is_none().then_some(STOCK_ENGINE_TAG);
    cols
}

/// The value heading's provenance chip (`prov('eng','stock engine')`, index.html:1798).
const STOCK_ENGINE_TAG: &str = "stock engine";

/// The stock item list's columns before the figures are known, widths read off the mock's
/// capture. The mock's value heading is "Value at average cost"; the engine values each item by
/// its own method (average cost, FIFO, last purchase or standard cost), so the heading is the
/// engine's own "Closing value" (design/PARITY-GAPS.md).
fn item_base_cols(tr: &crate::i18n::Tr) -> [look::Col; 5] {
    [
        look::Col {
            label: tr.t("masters.col.item"),
            width: Some(296.0),
            numeric: false,
            hint: None,
            tag: None,
        },
        look::Col {
            label: "HSN".to_owned(),
            width: Some(213.0),
            numeric: false,
            hint: None,
            tag: None,
        },
        look::Col {
            label: "GST".to_owned(),
            width: Some(72.0),
            numeric: true,
            hint: None,
            tag: None,
        },
        look::Col {
            label: tr.t("masters.col.stock"),
            width: Some(116.0),
            numeric: true,
            hint: None,
            tag: None,
        },
        look::Col {
            label: tr.t("masters.col.closing_value"),
            width: None,
            numeric: true,
            hint: None,
            tag: None,
        },
    ]
}

/// The columns of a kind the mock does not draw: its name and a short description.
fn plain_cols(tr: &crate::i18n::Tr) -> [look::Col; 2] {
    [
        look::Col {
            label: tr.t("masters.col.name"),
            width: None,
            numeric: false,
            hint: None,
            tag: None,
        },
        look::Col {
            label: tr.t("masters.col.details"),
            width: None,
            numeric: false,
            hint: None,
            tag: None,
        },
    ]
}

/// `kind`'s singular name with a capital, for the key bar ("Ledger", index.html:1831).
fn capitalised(label: &str) -> String {
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

impl MastersScreen {
    /// The primary tabs (Ledgers, Stock items). A kind behind "More master kinds" selects no tab.
    fn draw_tabs(&mut self, ui: &mut Ui, features: &Features) {
        let enabled = matches!(self.mode, Mode::List);
        let selected = view::primary_tab(self.kind).unwrap_or(view::PRIMARY_KINDS.len());
        let kinds = view::primary_kinds(features);
        let shown: Vec<String> = kinds
            .iter()
            .map(|k| k.plural_in(&crate::i18n::current()))
            .collect();
        let labels: Vec<&str> = shown.iter().map(String::as_str).collect();
        let mut chosen: Option<MasterKind> = None;
        ui.add_enabled_ui(enabled, |ui| {
            let response = tabs(ui, &labels, selected);
            chosen = response.clicked.and_then(|i| kinds.get(i).copied());
        });
        if let Some(kind) = chosen {
            self.select_kind(kind);
        }
    }

    /// The control for the eight kinds that live under Settings (decision 8). The mock has no
    /// such control; it sits in the page head beside Create so the list keeps the mock's place
    /// (design/PARITY-GAPS.md).
    fn draw_more_kinds(&mut self, ui: &mut Ui, features: &Features) {
        let enabled = matches!(self.mode, Mode::List);
        let shown = if view::primary_tab(self.kind).is_some() {
            self.tr.t("masters.more_kinds")
        } else {
            self.kind.plural_in(&self.tr)
        };
        let current = self.kind;
        let mut chosen: Option<MasterKind> = None;
        ui.add_enabled_ui(enabled, |ui| {
            // Drawn as the kit's secondary button.
            crate::ui::button::style_combo(ui);
            egui::ComboBox::from_id_salt("masters-more-kinds")
                .selected_text(shown.as_str())
                .show_ui(ui, |ui| {
                    for kind in view::more_kinds(features) {
                        if ui
                            .selectable_label(current == kind, kind.plural_in(&self.tr))
                            .clicked()
                        {
                            chosen = Some(kind);
                        }
                    }
                });
        });
        if let Some(kind) = chosen {
            self.select_kind(kind);
        }
    }

    /// The list for the kind being shown: the filter box, then the list in a card. The cursor is
    /// kept on a row the list shows, the first one when it is not (index.html:1797, `sel` on the
    /// first row). Returns what a double click asked for.
    fn draw_list(&mut self, ui: &mut Ui, books: &Books) -> Option<KeyCmd> {
        let hint = view::filter_hint_in(self.kind, &self.tr);
        look::filter_box(ui, &mut self.filter, &hint);
        ui.add_space(look::FILTER_GAP);
        let refs = self.visible_refs(&books.masters);
        if refs.is_empty() {
            self.draw_no_rows(ui, books);
            return None;
        }
        if !self.selected.is_some_and(|s| refs.contains(&s)) {
            self.selected = refs.first().copied();
        }
        let selected = self
            .selected
            .and_then(|s| refs.iter().position(|r| *r == s));
        let scroll = std::mem::take(&mut self.scroll_to_selected);
        let kind = self.kind;
        let events = match kind {
            MasterKind::Ledger => {
                if let Some(text) = self.balance_note() {
                    note(ui, NoteKind::Warn, &text);
                    ui.add_space(look::FILTER_GAP);
                }
                let rows = ledger_cells(
                    &view::ledger_rows(&books.masters, &self.filter),
                    &self.balances,
                );
                let cols = ledger_cols(&self.balances, &self.tr);
                look::list_card(ui, "ledgers", &cols, &rows, selected, scroll, None)
            }
            MasterKind::StockItem => {
                if let Some(text) = self.stock_note() {
                    note(ui, NoteKind::Warn, &text);
                    ui.add_space(look::FILTER_GAP);
                }
                let rows = item_cells(&view::item_rows(&books.masters, &self.filter), &self.stock);
                let cols = item_cols(&self.stock, &self.tr);
                let total = self.stock.total_text().map(|value| look::TotalLine {
                    label: self.tr.t("masters.total.closing_stock"),
                    value,
                    why: self.stock.total_why(),
                });
                look::list_card(ui, "items", &cols, &rows, selected, scroll, total.as_ref())
            }
            MasterKind::Group
            | MasterKind::VoucherType
            | MasterKind::Unit
            | MasterKind::StockGroup
            | MasterKind::Godown
            | MasterKind::Batch
            | MasterKind::CostCategory
            | MasterKind::CostCentre => {
                let rows = plain_cells(&list_rows(&books.masters, kind, &self.filter));
                look::list_card(
                    ui,
                    "plain",
                    &plain_cols(&self.tr),
                    &rows,
                    selected,
                    scroll,
                    None,
                )
            }
        };
        if let Some(i) = events.clicked.or(events.opened) {
            self.selected = refs.get(i).copied();
        }
        events.opened.map(|_| {
            if kind == MasterKind::Ledger {
                KeyCmd::Open
            } else {
                KeyCmd::Alter
            }
        })
    }

    /// The masters the list shows now, in its order.
    fn visible_refs(&self, masters: &Masters) -> Vec<MasterRef> {
        list_rows(masters, self.kind, &self.filter)
            .into_iter()
            .map(|r| r.master)
            .collect()
    }

    /// What a list with no rows shows: the empty state with its one action when the search is
    /// empty, or a line saying nothing matches.
    fn draw_no_rows(&mut self, ui: &mut Ui, books: &Books) {
        if self.filter.trim().is_empty() {
            let title = self.tr.tf(
                "masters.no_rows.title",
                &[("plural", &self.kind.plural_in(&self.tr).to_lowercase())],
            );
            let sentence = self.tr.tf(
                "masters.no_rows.sentence",
                &[("kind", &self.kind.label_in(&self.tr))],
            );
            let label = self.tr.tf(
                "masters.create_kind",
                &[("kind", &self.kind.label_in(&self.tr))],
            );
            // The mock's `.card > .empty`: the users glyph over the title, a plus on the button.
            let create = card(ui, |ui| {
                ui.set_width(ui.available_width());
                empty_state_with_icon(
                    ui,
                    Some(Icon::Users),
                    &title,
                    &sentence,
                    Some((Some(Icon::Plus), label.as_str(), "Alt+C")),
                )
            })
            .inner;
            if create {
                drop(self.begin_create(books));
            }
        } else {
            let plural = self.kind.plural_in(&self.tr).to_lowercase();
            ui.weak(self.tr.tf(
                "masters.no_match",
                &[("plural", &plural), ("filter", &self.filter)],
            ));
        }
    }

    /// The create or alter form as the mock's sheet (index.html:1802-1812): the fields in a grid
    /// of four columns, then a foot with a note and Cancel and Save. Altering a bill-wise ledger
    /// puts the open bills card beside it (index.html:1806).
    #[expect(
        clippy::too_many_lines,
        reason = "the sheet in drawing order: the shared form keys, the fields, the bills card and the foot"
    )]
    fn draw_form_panel(&mut self, ui: &mut Ui, books: &Books) {
        let gstin_foot = self.tr.t("masters.note.gstin_foot");
        let uin_foot = self.tr.t("masters.note.uin_foot");
        let unit_foot = self.tr.t("masters.note.unit_foot");
        let voucher_type_foot = if let Mode::Form(form) = &self.mode
            && let MasterDraft::VoucherType(d) = &form.draft
        {
            self.voucher_type_foot(d, form.editing.is_some())
        } else {
            String::new()
        };
        let godown_foot = self.tr.t("masters.godown.foot");
        let price_foot = self.tr.t("masters.note.standard_price_foot");
        let mut clicks = FormClicks::default();
        if let Mode::Form(form) = &mut self.mode {
            let editing = form.editing;
            let bills =
                editing.is_some() && matches!(&form.draft, MasterDraft::Ledger(d) if d.bill_wise);
            let foot = match &form.draft {
                MasterDraft::Ledger(d)
                    if d.party
                        .as_ref()
                        .is_some_and(|p| p.registration == RegistrationType::Uin) =>
                {
                    Some(uin_foot.as_str())
                }
                MasterDraft::Ledger(d) if d.party.is_some() => Some(gstin_foot.as_str()),
                MasterDraft::Ledger(_)
                | MasterDraft::Group(_)
                | MasterDraft::Unit(_)
                | MasterDraft::StockGroup(_)
                | MasterDraft::CostCategory(_)
                | MasterDraft::CostCentre(_) => None,
                MasterDraft::Godown(_) => {
                    let gst = !books.company.registrations.is_empty();
                    gst.then_some(godown_foot.as_str())
                }
                MasterDraft::VoucherType(_) => Some(voucher_type_foot.as_str()),
                MasterDraft::StockItem(d) if d.unit.is_none() => Some(unit_foot.as_str()),
                // The Standard Selling Price rows show when an item is altered.
                MasterDraft::StockItem(_) => editing.is_some().then_some(price_foot.as_str()),
            };
            // An altered ledger shows its closing balance as the engine gave it (index.html:1805).
            let balance = form_balance(form, &self.balances);
            let balance = balance.as_deref();
            let party_bills = &self.bills;
            let levels = self.levels.levels();
            // Closing stock is entered by hand only while the company does not value its items.
            godown_form::set_own_gstins(ui.ctx(), &books.company.registrations);
            form_ui::set_closing_allowed(ui.ctx(), !books.company.features.inventory);
            let blocked = matches!(&form.draft, MasterDraft::Ledger(d)
                if d.party.as_ref().is_some_and(view::party_number_invalid));
            let foot = Foot {
                text: foot,
                blocked,
            };
            form.keep_keyboard(ui.ctx());
            let draft = &mut form.draft;
            // A form with every section on is taller than the window, so it scrolls and Save
            // stays in reach.
            egui::ScrollArea::vertical()
                .id_salt("masters-form")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if bills {
                        // Beside a narrower form the bills lose their numbers and dates.
                        crate::screens::home::draw::split_from(
                            ui,
                            BESIDE_BILLS,
                            |ui| {
                                clicks = sheet(
                                    ui,
                                    &books.masters,
                                    draft,
                                    editing,
                                    foot,
                                    balance,
                                    levels,
                                );
                            },
                            |ui| open_bills_card(ui, party_bills),
                        );
                    } else {
                        let width = ui.available_width().min(FORM_MAX_WIDTH);
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(width);
                                clicks = sheet(
                                    ui,
                                    &books.masters,
                                    draft,
                                    editing,
                                    foot,
                                    balance,
                                    levels,
                                );
                            },
                        );
                    }
                });
        }
        // An error about what was typed goes once the form holds something else.
        if let Mode::Form(form) = &mut self.mode
            && form.refused.as_ref().is_some_and(|r| *r != form.draft)
        {
            form.refused = None;
            if matches!(self.notice, Some(Notice::Error(_))) {
                self.notice = None;
            }
        }
        if clicks.past_last {
            self.accept_or_ask(books);
        }
        if clicks.save {
            drop(self.save(books));
        }
        if clicks.cancel {
            drop(self.escape());
        }
    }

    /// The delete question, in a card, with Delete and Keep.
    fn draw_confirm(&mut self, ui: &mut Ui, books: &Books) {
        let Mode::ConfirmDelete(target) = self.mode else {
            return;
        };
        let name = snapshot_of(&books.masters, target).map_or_else(
            || self.tr.t("masters.this_master"),
            |s| snapshot_name(&s).to_owned(),
        );
        let (mut yes, mut no) = (false, false);
        card(ui, |ui| {
            note(
                ui,
                NoteKind::Warn,
                &self.tr.tf("masters.delete_question", &[("name", &name)]),
            );
            ui.add_space(SPACE_2);
            ui.horizontal(|ui| {
                yes = button(
                    ui,
                    &self.tr.t("masters.key.delete"),
                    Some("Y"),
                    ButtonKind::Danger,
                )
                .clicked();
                no = button(
                    ui,
                    &self.tr.t("masters.key.keep"),
                    Some("N"),
                    ButtonKind::Secondary,
                )
                .clicked();
            });
        });
        if yes {
            drop(self.confirm_delete(books));
        }
        if no {
            self.mode = Mode::List;
        }
    }

    /// The message from the last command, as a note.
    fn draw_notice(&self, ui: &mut Ui) {
        let shown = match &self.notice {
            Some(Notice::Error(s)) => Some((NoteKind::Bad, s)),
            Some(Notice::Warn(s)) => Some((NoteKind::Warn, s)),
            Some(Notice::Info(s)) => Some((NoteKind::Info, s)),
            None => None,
        };
        if let Some((kind_of, text)) = shown {
            note(ui, kind_of, text);
            ui.add_space(SPACE_3);
        }
    }

    /// The key bar hints for the mode now showing (index.html:1831). Enter is offered only on the
    /// ledgers, where it opens the ledger's vouchers; Alt+D and Alt+Left / Right are this
    /// screen's own keys and come before Esc.
    fn key_hints(&self, tr: &Tr) -> Vec<KeyHint> {
        match self.mode_tag() {
            ModeTag::List => {
                let mut keys = vec![KeyHint::new("J / K", tr.t("keys.move"))];
                if self.kind == MasterKind::Ledger {
                    keys.push(KeyHint::new("Enter", tr.t("masters.key.open")));
                }
                keys.extend([
                    KeyHint::new("Alt+C", tr.t("masters.key.create")),
                    KeyHint::new("Ctrl+Enter", tr.t("masters.key.alter")),
                    KeyHint::new("Alt+D", tr.t("masters.key.delete")),
                    KeyHint::new("Alt+Left / Right", tr.t("masters.key.change_kind")),
                    KeyHint::new("Esc", tr.t("chrome.back")),
                ]);
                keys
            }
            ModeTag::Form => vec![
                KeyHint::new("Enter", tr.t("masters.key.next_field")),
                KeyHint::new("Ctrl+A", tr.t("masters.key.save")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            ModeTag::Confirm => vec![
                KeyHint::new("Y", tr.t("masters.key.delete")),
                KeyHint::new("N", tr.t("masters.key.keep")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
        }
    }

    /// The page head of a form drawn with no tabs over it: a new stock item, or a master made for
    /// the voucher under the form.
    fn form_head(&self) -> (String, String) {
        if self.is_new_stock_item() && !self.on_top {
            return (
                self.tr.t("masters.new_stock_item"),
                self.tr.t("masters.new_item_subtitle"),
            );
        }
        let kind = self.draft().map_or(self.kind, MasterDraft::kind);
        let label = kind.label_in(&self.tr);
        (
            self.tr.tf("masters.create_kind", &[("kind", &label)]),
            self.tr.t("masters.on_the_fly_subtitle"),
        )
    }

    /// The ledger vouchers report of the ledger under the cursor (index.html:1797), or a notice
    /// saying why it cannot open.
    fn open_selected(&mut self, books: &Books) -> ScreenAction {
        let Some(target) = self.selected.filter(|s| s.kind == MasterKind::Ledger) else {
            self.notice = Some(Notice::Error(MasterError::NothingSelected.text()));
            return ScreenAction::Stay;
        };
        let kind = ledgerly_api::ReportKind::LedgerVouchers(ledgerly_core::LedgerId(target.id));
        match crate::shell::navigate::report_screen(kind, books) {
            Ok(screen) => ScreenAction::Push(Box::new(screen)),
            Err(e) => {
                self.notice = Some(Notice::Error(e.to_string()));
                ScreenAction::Stay
            }
        }
    }

    fn draw(&mut self, ui: &mut Ui, books: &Books) -> ScreenAction {
        self.start_pending_create(books);
        self.start_pending_alter(books);
        let features = &books.company.features;
        // A company without inventory is not offered the inventory masters: a screen asked for
        // one (a banner button, a palette entry) shows the ledgers instead.
        if !view::kind_shown(self.kind, features) {
            self.select_kind(MasterKind::Ledger);
        }
        let mut action = ScreenAction::Stay;
        let mut keys = read_keys(ui, self.mode_tag(), self.kind);
        let create_label = self.tr.tf(
            "masters.create_kind",
            &[("kind", &self.kind.label_in(&self.tr))],
        );
        let (title, subtitle) = (self.tr.t("masters.title"), self.tr.t("masters.subtitle"));
        let mut create = false;
        if self.on_top || self.is_new_stock_item() {
            let (title, subtitle) = self.form_head();
            page_head(ui, &title, Some(&subtitle), |_| {});
            ui.add_space(TABS_GAP);
            self.draw_notice(ui);
            self.draw_form_panel(ui, books);
            for cmd in &keys {
                let next = self.handle_key(ui.ctx(), books, cmd);
                if matches!(action, ScreenAction::Stay) {
                    action = next;
                }
            }
            if !keys.is_empty() {
                ui.ctx().request_repaint();
            }
            return action;
        }
        page_head(ui, &title, Some(&subtitle), |ui| {
            create = button_icon(
                ui,
                Some(Icon::Plus),
                &create_label,
                Some("Alt+C"),
                ButtonKind::Primary,
            )
            .clicked();
            self.draw_more_kinds(ui, features);
        });
        if create {
            drop(self.begin_create(books));
        }
        self.draw_tabs(ui, features);
        ui.add_space(TABS_GAP);
        self.draw_notice(ui);
        match self.mode_tag() {
            ModeTag::List => keys.extend(self.draw_list(ui, books)),
            ModeTag::Form => self.draw_form_panel(ui, books),
            ModeTag::Confirm => self.draw_confirm(ui, books),
        }
        for cmd in &keys {
            let next = self.handle_key(ui.ctx(), books, cmd);
            if matches!(action, ScreenAction::Stay) {
                action = next;
            }
        }
        if !keys.is_empty() {
            ui.ctx().request_repaint();
        }
        action
    }
}

/// What the form's buttons were asked for this frame.
#[derive(Default)]
struct FormClicks {
    save: bool,
    cancel: bool,
    /// Enter on the form's last field.
    past_last: bool,
}

/// The foot of the form sheet: its note, and whether Save is held back.
#[derive(Clone, Copy)]
struct Foot<'a> {
    /// The note, when there is one.
    text: Option<&'a str>,
    /// Whether the buttons are disabled.
    blocked: bool,
}

/// The form sheet: the fields, a rule, then the foot with `foot` (when given) and the buttons.
fn sheet(
    ui: &mut Ui,
    masters: &Masters,
    draft: &mut MasterDraft,
    editing: Option<u64>,
    foot: Foot<'_>,
    balance: Option<&str>,
    levels: &[String],
) -> FormClicks {
    let Foot {
        text: foot,
        blocked,
    } = foot;
    let t = tokens(ui);
    let k = crate::ui::kind(ui);
    let mut clicks = FormClicks::default();
    egui::Frame::new()
        .fill(t.surface)
        .stroke(egui::Stroke::new(crate::theme::border_width(k), t.border))
        .corner_radius(crate::theme::RADIUS_M)
        .shadow(crate::theme::shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::Frame::new()
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    clicks.past_last =
                        form_ui::draw_form(ui, masters, draft, editing, balance, levels)
                            == crate::ui::form::FormKey::PastLast;
                });
            let rule = ui.available_rect_before_wrap();
            ui.painter().hline(
                rule.x_range(),
                rule.top() + 0.5,
                egui::Stroke::new(crate::theme::border_width(k), t.border),
            );
            ui.add_space(1.0);
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;
                        let buttons_w = 340.0_f32.min(ui.available_width() / 2.0);
                        let note_w = (ui.available_width() - buttons_w - 16.0).max(0.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(note_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(note_w);
                                if let Some(text) = foot {
                                    ui.label(RichText::new(text).size(TEXT_META).color(t.text_2));
                                }
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            clicks.save = ui
                                .add_enabled_ui(!blocked, |ui| {
                                    button_icon(
                                        ui,
                                        Some(Icon::Save),
                                        &crate::i18n::t("masters.key.save"),
                                        Some("Ctrl+A"),
                                        ButtonKind::Primary,
                                    )
                                    .clicked()
                                })
                                .inner;
                            clicks.cancel = button(
                                ui,
                                &crate::i18n::t("masters.cancel"),
                                Some("Esc"),
                                ButtonKind::Secondary,
                            )
                            .clicked();
                        });
                    });
                });
        });
    clicks
}

/// The Balance field of an alter form of a ledger: its closing balance as the engine gave it
/// ([`balances::LedgerBalances::text`]). A create form has none.
fn form_balance(form: &FormState, balances: &balances::LedgerBalances) -> Option<String> {
    form.editing
        .filter(|_| matches!(&form.draft, MasterDraft::Ledger(_)))
        .map(|id| balances.text(LedgerId(id)))
}

/// The open bills card beside an altered bill-wise ledger (index.html:1806): each open line's
/// name, date, open amount and age, as the engine's outstanding report gives them
/// ([`bills::PartyBills`]).
pub(crate) fn open_bills_card(ui: &mut Ui, party: &bills::PartyBills) {
    card(ui, |ui| {
        let t = tokens(ui);
        let h2 = bold_font(ui, TEXT_H2);
        ui.label(
            RichText::new(crate::i18n::t("masters.bills.heading"))
                .font(h2)
                .color(t.text),
        );
        ui.add_space(SPACE_2);
        open_bills_body(ui, party);
    });
}

/// What the Open bills card holds under its heading: the engine's open lines, or why there are
/// none to show. Also drawn in the ledger drill's side card.
pub(crate) fn open_bills_body(ui: &mut Ui, party: &bills::PartyBills) {
    let t = tokens(ui);
    let quiet = |ui: &mut Ui, text: &str| {
        ui.label(RichText::new(text).size(TEXT_META).color(t.text_2));
    };
    match party.state() {
        bills::BillsState::NotAsked => {
            quiet(ui, &crate::i18n::t("masters.note.open_bills_loading"));
        }
        bills::BillsState::Unsupported(why) => quiet(
            ui,
            &crate::i18n::tf("masters.bills.unsupported", &[("why", &why.clone())]),
        ),
        bills::BillsState::Loaded(lines) if lines.is_empty() => {
            quiet(ui, &crate::i18n::t("masters.note.open_bills_none"));
        }
        bills::BillsState::Loaded(lines) => bills_table(ui, lines),
    }
}

/// The open lines in the `table.t` rules: name, date (secondary ink), amount, age badge.
fn bills_table(ui: &mut Ui, lines: &[bills::BillLine]) {
    use crate::ui::table::{self, CellPlace, RowState, T_ROW_HEIGHT};
    let t = tokens(ui);
    let font = egui::FontId::proportional(crate::theme::TEXT_BODY);
    ui.spacing_mut().item_spacing.y = 0.0;
    let width = ui.available_width();
    let texts: Vec<(String, String)> = lines
        .iter()
        .map(|line| {
            let date = line.date.map_or_else(String::new, crate::ui::format::date);
            let amount = line.pending.as_ref().map_or_else(
                |_| NOT_AVAILABLE.to_owned(),
                |a| crate::screens::report_view::amount_text(*a),
            );
            (date, amount)
        })
        .collect();
    // Each text column is as wide as its widest text, so nothing overlaps in a narrow card; the
    // badges take what is left. The badge ("37 days overdue") is never clipped: when the card is
    // narrow, the padding between the text columns gives way first.
    let widest = |each: &mut dyn Iterator<Item = &str>| {
        each.map(|text| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), t.text)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max)
    };
    let text_w = [
        widest(&mut lines.iter().map(|l| l.name.as_str())),
        widest(&mut texts.iter().map(|(d, _)| d.as_str())),
        widest(&mut texts.iter().map(|(_, a)| a.as_str())),
    ];
    let pad = column_pad(ui, lines, width, text_w.iter().sum());
    let name_w = text_w[0] + 2.0 * pad;
    let date_w = text_w[1] + 2.0 * pad;
    let amount_w = text_w[2] + 2.0 * pad;
    for (line, (date, amount)) in lines.iter().zip(&texts) {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(width, T_ROW_HEIGHT), egui::Sense::hover());
        table::paint_row(
            ui,
            rect,
            RowState {
                selected: false,
                hovered: false,
                sub: false,
            },
        );
        let col = |from: f32, to: f32| {
            egui::Rect::from_min_max(
                egui::pos2(rect.left() + from, rect.top()),
                egui::pos2(rect.left() + to, rect.bottom()),
            )
        };
        let left = CellPlace::Left(pad);
        let date_at = name_w;
        let amount_at = date_at + date_w;
        let badge_at = amount_at + amount_w;
        let cells = [
            (0.0, date_at, line.name.as_str(), t.text, left),
            (date_at, amount_at, date.as_str(), t.text_2, left),
            (
                amount_at,
                // Right-aligned text keeps the table's own padding, so the cell runs on into the
                // badge column by what the narrower padding took.
                badge_at + (table::CELL_PAD_X - pad),
                amount.as_str(),
                t.text,
                CellPlace::Right,
            ),
        ];
        for (from, to, text, color, place) in cells {
            table::paint_cell_text(ui, col(from, to), 1.0, text, font.clone(), color, place);
        }
        if let Some(badge) = bills::age_badge(&line.age) {
            age_badge(ui, col(badge_at, rect.width().max(badge_at)), &badge);
        }
    }
}

/// The padding on each side of the text columns of the Open bills card: the table's own, less
/// what the widest age badge needs when the card is narrow (never below 2 px).
fn column_pad(ui: &Ui, lines: &[bills::BillLine], width: f32, text_total: f32) -> f32 {
    let t = tokens(ui);
    let badge_font = crate::ui::bold_font(ui, crate::theme::TEXT_CAP);
    let badge_w = lines
        .iter()
        .filter_map(|l| bills::age_badge(&l.age).map(|(text, _)| text))
        .map(|text| {
            ui.painter()
                .layout_no_wrap(text, badge_font.clone(), t.text)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max)
        + BADGE_CHROME
        + 2.0 * crate::ui::table::CELL_PAD_X;
    ((width - badge_w - text_total) / 6.0).clamp(2.0, crate::ui::table::CELL_PAD_X)
}

/// The width of a badge besides its text: icon, gaps and padding (see `ui::badge`).
const BADGE_CHROME: f32 = 34.0;

/// Draws an open bill's age badge in `cell`.
fn age_badge(ui: &mut Ui, cell: egui::Rect, (text, warn): &(String, bool)) {
    let inner = egui::Rect::from_min_max(
        egui::pos2(cell.left() + crate::ui::table::CELL_PAD_X, cell.top()),
        egui::pos2(
            cell.right() - crate::ui::table::CELL_PAD_X,
            cell.bottom() - 1.0,
        ),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let kind = if *warn {
        BadgeKind::Warn
    } else {
        BadgeKind::Neutral
    };
    crate::ui::badge::badge(&mut child, kind, text);
}

/// The ledger list's cells: the name with its alias, the group and GSTIN in the secondary ink
/// (blank for none), and the balance as the engine gave it ([`balances::LedgerBalances::text`]).
fn ledger_cells(
    rows: &[view::LedgerRow],
    balances: &balances::LedgerBalances,
) -> Vec<Vec<look::Cell>> {
    rows.iter()
        .map(|r| {
            vec![
                look::Cell::Named {
                    name: r.name.clone(),
                    alias: r.alias.clone(),
                },
                look::Cell::Quiet(r.group.clone()),
                look::Cell::Quiet(r.gstin.clone()),
                if balances.is_loading() {
                    look::Cell::Waiting(crate::ui::skeleton::loading(&crate::i18n::t(
                        "masters.ledger_balances",
                    )))
                } else {
                    look::Cell::text_why(
                        balances.text(LedgerId(r.master.id)),
                        balances.why(LedgerId(r.master.id)).map(str::to_owned),
                    )
                },
            ]
        })
        .collect()
}

/// The stock item list's cells: the name, the HSN (or the missing-HSN badge), the GST rate, and
/// the closing quantity and value as the engine gave them ([`stock::ItemStockFigures`]).
fn item_cells(rows: &[view::ItemRow], figures: &stock::ItemStockFigures) -> Vec<Vec<look::Cell>> {
    rows.iter()
        .map(|r| {
            let hsn = if r.hsn.is_empty() {
                look::Cell::BadgeIcon(
                    BadgeKind::Bad,
                    Icon::Alert,
                    crate::i18n::t("masters.missing_hsn"),
                )
            } else {
                look::Cell::Text(r.hsn.clone())
            };
            let rate = if r.gst_rate.is_empty() {
                NOT_AVAILABLE.to_owned()
            } else {
                r.gst_rate.clone()
            };
            vec![
                look::Cell::Text(r.name.clone()),
                hsn,
                look::Cell::Text(rate),
                look::Cell::text_why(
                    figures.qty_text(StockItemId(r.master.id), &r.unit),
                    figures.qty_why(StockItemId(r.master.id)),
                ),
                look::Cell::text_why(
                    figures.value_text(StockItemId(r.master.id)),
                    figures.value_why(StockItemId(r.master.id)),
                ),
            ]
        })
        .collect()
}

/// The cells of a kind with no list of its own in the mock: the name and the description.
fn plain_cells(rows: &[MasterRow]) -> Vec<Vec<look::Cell>> {
    rows.iter()
        .map(|r| {
            vec![
                look::Cell::Text(r.name.clone()),
                look::Cell::Quiet(r.detail.clone()),
            ]
        })
        .collect()
}

impl Screen for MastersScreen {
    fn cursor_label(&self, ctx: &AppCtx) -> Option<String> {
        let Some(selected) = self.selected else {
            // No row to point at: name the kind shown, so a harness can tell an empty list of
            // this kind from another kind's.
            return (ctx.books.is_some() && matches!(self.mode, Mode::List))
                .then(|| self.kind.plural().to_owned());
        };
        let books = ctx.books.as_ref()?;
        let snapshot = snapshot_of(&books.masters, selected)?;
        Some(snapshot_name(&snapshot).to_owned())
    }

    fn title(&self, tr: &Tr) -> String {
        // The breadcrumb reads "Masters" on every kind (index.html:1794).
        tr.t("masters.title")
    }

    fn key_bar_name(&self, _tr: &Tr) -> String {
        // The form's key bar is named after what it makes, "Ledger" (index.html:1831).
        match self.mode_tag() {
            ModeTag::Form => self.draft().map_or_else(
                || self.tr.t("masters.title"),
                |d| capitalised(&d.kind().label_in(&self.tr)),
            ),
            ModeTag::List | ModeTag::Confirm => self.tr.t("masters.title"),
        }
    }

    fn page_title(&self, tr: &Tr) -> String {
        if self.is_new_stock_item() {
            tr.t("masters.new_stock_item")
        } else {
            tr.t("masters.title")
        }
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.t("masters.subtitle"))
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        self.key_hints(tr)
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        if self.posting.is_some() {
            self.wait_for_post(ui);
            return ScreenAction::Stay;
        }
        let action = if let Some(books) = ctx.books.as_ref() {
            self.follow_balances(books);
            self.balances.tick(ctx.api.as_ref());
            self.follow_stock(books);
            self.stock.tick(ctx.api.as_ref());
            self.follow_bills(books);
            self.bills.tick(ctx.api.as_ref());
            if let Some(worker) = ctx.api.as_ref()
                && self.follow_terms(worker)
            {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
            if self.levels.tick(books, ctx.api.as_ref()) {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
            let loading =
                self.balances.is_loading() || self.stock.is_loading() || self.bills.is_loading();
            if loading && ctx.api.is_some() {
                crate::ui::skeleton::poll_repaint(ui.ctx());
            }
            self.draw(ui, books)
        } else {
            crate::ui::skeleton::waiting_for_books_list(
                ui,
                ctx.api.is_some(),
                &self.title(&self.tr),
                &no_books_text(ctx, &self.tr),
                &[
                    crate::ui::skeleton::Col::text(3.0, 0.55),
                    crate::ui::skeleton::Col::text(2.0, 0.6),
                    crate::ui::skeleton::Col::figure(1.0, 0.7),
                ],
            );
            ScreenAction::Stay
        };
        // Without a worker the requests stay with the screen for the host to take.
        if let Some(worker) = ctx.api.as_ref() {
            self.queue_requests();
            self.send_next(worker);
        }
        action
    }
}

impl MastersScreen {
    /// Asks for the balances again when `books` is a copy, or the date is one, they were not
    /// asked for: on the first frame, after anything is saved, and when the books arrive with a
    /// later last voucher date. They are as of the last voucher date, the date the balance sheet
    /// opens on (`navigate::default_period`).
    fn follow_balances(&mut self, books: &Books) {
        let print = crate::shell::books_print(books);
        let as_of = crate::shell::navigate::default_period(books)
            .map(ledgerly_core::Period::to)
            .map_err(|e| e.to_string());
        let key = (print, as_of);
        if self.balances_for.as_ref() == Some(&key) {
            return;
        }
        match &key.1 {
            Ok(date) => self.balances.request(*date),
            Err(why) => self
                .balances
                .set(balances::BalanceState::Unsupported(why.clone())),
        }
        self.balances_for = Some(key);
    }

    /// Asks for the stock figures again when `books` is a copy, or the period is one, they were
    /// not asked for, as [`MastersScreen::follow_balances`] does. The period is the one the stock
    /// summary opens with (`navigate::default_period`): the financial year to its last voucher.
    fn follow_stock(&mut self, books: &Books) {
        let print = crate::shell::books_print(books);
        let period = crate::shell::navigate::default_period(books).map_err(|e| e.to_string());
        let key = (print, period);
        if self.stock_for.as_ref() == Some(&key) {
            return;
        }
        match &key.1 {
            Ok(period) => self.stock.request(*period),
            Err(why) => self.stock.set(stock::StockState::Unsupported(why.clone())),
        }
        self.stock_for = Some(key);
    }

    /// The Balance field of the open alter form of a ledger (index.html:1805), or `None` when no
    /// ledger is being altered.
    #[must_use]
    pub fn form_balance_text(&self) -> Option<String> {
        match &self.mode {
            Mode::Form(form) => form_balance(form, &self.balances),
            Mode::List | Mode::ConfirmDelete(_) => None,
        }
    }

    /// The bill-wise party the open form alters, if any: the one whose Open bills card shows.
    fn bills_party(&self) -> Option<LedgerId> {
        match &self.mode {
            Mode::Form(form) => form
                .editing
                .filter(|_| matches!(&form.draft, MasterDraft::Ledger(d) if d.bill_wise))
                .map(LedgerId),
            Mode::List | Mode::ConfirmDelete(_) => None,
        }
    }

    /// Asks for the open bills when a bill-wise party's alter form is open and its bills were not
    /// asked for with this copy of the books and this period. They are as of the last voucher
    /// date, as the balances are.
    fn follow_bills(&mut self, books: &Books) {
        let Some(party) = self.bills_party() else {
            return;
        };
        let print = crate::shell::books_print(books);
        let period = crate::shell::navigate::default_period(books).map_err(|e| e.to_string());
        let key = (print, party, period);
        if self.bills_for.as_ref() == Some(&key) {
            return;
        }
        match &key.2 {
            Ok(period) => self.bills.request(party, *period),
            Err(why) => self.bills.set(bills::BillsState::Unsupported(why.clone())),
        }
        self.bills_for = Some(key);
    }

    /// Reads the stored credit limit and MSME details of the ledger being altered, and puts them in
    /// its form. `true` while they are on their way.
    fn follow_terms(&mut self, worker: &ApiWorker) -> bool {
        use party_terms::{Stored, TermsDraft};
        let read = self.terms_read.poll();
        let mut waiting = None;
        // The form may be under one that Alt+C opened for its group.
        let shown = match &mut self.mode {
            Mode::Form(form) => Some(form),
            Mode::List | Mode::ConfirmDelete(_) => None,
        };
        for form in shown.into_iter().chain(self.parent.as_mut()) {
            let Some(id) = form.editing.map(LedgerId) else {
                continue;
            };
            let MasterDraft::Ledger(d) = &form.draft else {
                continue;
            };
            if d.terms.stored != Stored::Reading {
                continue;
            }
            let terms = match &read {
                Some(Done::Ready((ledger, Ok(terms)))) if *ledger == id => {
                    TermsDraft::of(terms.clone())
                }
                Some(Done::Ready((ledger, Err(why)))) if *ledger == id => TermsDraft {
                    stored: Stored::Unread(why.clone()),
                    ..TermsDraft::default()
                },
                Some(Done::Lost) => TermsDraft {
                    stored: Stored::Unread(self.tr.t("currencies.worker_stopped")),
                    ..TermsDraft::default()
                },
                Some(Done::Ready(_)) | None => {
                    waiting = Some(id);
                    continue;
                }
            };
            for draft in [&mut form.draft, &mut form.initial] {
                if let MasterDraft::Ledger(d) = draft {
                    d.terms = terms.clone();
                }
            }
        }
        let Some(id) = waiting else {
            return false;
        };
        if !self.terms_read.is_pending() {
            self.terms_read
                .start(worker, move |api| (id, party_terms::read(api, id)));
        }
        true
    }

    /// The Open bills card's bills, as the screen holds them.
    #[must_use]
    pub fn bills(&self) -> &bills::PartyBills {
        &self.bills
    }

    /// The Open bills card's bills, to set them as an answer from the worker would.
    pub fn bills_mut(&mut self) -> &mut bills::PartyBills {
        &mut self.bills
    }

    /// The item list's stock figures, as the screen holds them.
    #[must_use]
    pub fn stock(&self) -> &stock::ItemStockFigures {
        &self.stock
    }

    /// The item list's stock figures, to set them as an answer from the worker would.
    pub fn stock_mut(&mut self) -> &mut stock::ItemStockFigures {
        &mut self.stock
    }

    /// The note drawn above the item list when the engine could not give the stock figures,
    /// with the engine's own reason (rule A1).
    #[must_use]
    pub fn stock_note(&self) -> Option<String> {
        self.stock
            .notice()
            .map(|why| crate::i18n::tf("masters.stock_note", &[("why", why)]))
    }

    /// Whether the engine has given the price levels (round s25).
    #[must_use]
    pub fn price_levels_loaded(&self) -> bool {
        self.levels.is_loaded()
    }

    /// The price levels, for a test to set as the engine would.
    pub fn price_levels_mut(&mut self) -> &mut crate::screens::price_levels::PriceLevels {
        &mut self.levels
    }

    /// What a party's "Pricing level applicable" offers: the levels the price lists name, then
    /// Not Applicable (no level).
    #[must_use]
    pub fn price_level_offer(&self) -> Vec<String> {
        form_ui::level_offer(self.levels.levels())
    }

    /// The ledger list's balances, as the screen holds them.
    #[must_use]
    pub fn balances(&self) -> &balances::LedgerBalances {
        &self.balances
    }

    /// The ledger list's balances, to set them as an answer from the worker would.
    pub fn balances_mut(&mut self) -> &mut balances::LedgerBalances {
        &mut self.balances
    }

    /// The note drawn above the ledger list when the engine could not give the balances, with
    /// the engine's own reason (rule A1).
    #[must_use]
    pub fn balance_note(&self) -> Option<String> {
        self.balances
            .notice()
            .map(|why| crate::i18n::tf("masters.balance_note", &[("why", why)]))
    }
}

/// What the screen says when it has no books to draw from.
fn no_books_text(ctx: &AppCtx, tr: &crate::i18n::Tr) -> String {
    if ctx.api.is_some() {
        tr.t("masters.no_books.open")
    } else {
        tr.t("masters.no_books.none")
    }
}

impl MastersScreen {
    /// Turns the requests a confirmed form or delete queued into commands. A request with no
    /// command in this build is refused with its reason.
    fn queue_requests(&mut self) {
        for request in std::mem::take(&mut self.requests) {
            let (opened, terms) = match &request {
                MasterRequest::Alter(_) => {
                    (self.opened.pop_front(), self.terms.pop_front().flatten())
                }
                MasterRequest::Create(_) => (None, self.terms.pop_front().flatten()),
                MasterRequest::Delete(_) => (None, None),
            };
            match command_for(request) {
                Ok(cmd) => self.commands.push_back(Queued { opened, cmd, terms }),
                Err(reason) => self.notice = Some(Notice::Error(reason)),
            }
        }
    }

    /// Sends the oldest queued command to the worker, when none is running.
    fn send_next(&mut self, worker: &ApiWorker) {
        if self.posting.is_some() {
            return;
        }
        if let Some(Queued { opened, cmd, terms }) = self.commands.pop_front() {
            self.posting = Some(match (opened, terms) {
                (opened, Some((shown, terms))) => {
                    submit::send_party_ledger(worker, opened.zip(shown), cmd, terms)
                }
                (Some(opened), None) => submit::send_master_alteration(worker, opened, cmd),
                (None, None) => submit::send(worker, cmd),
            });
            self.notice = Some(Notice::Info(crate::i18n::t("voucher.saving")));
        }
    }

    /// Polls the command in progress and shows "Saving..." until the worker answers.
    fn wait_for_post(&mut self, ui: &mut Ui) {
        let Some(ticket) = self.posting.as_mut() else {
            return;
        };
        if let Some(reply) = submit::settle(ticket) {
            self.posting = None;
            self.finish_post(reply);
            if !self.commands.is_empty() {
                ui.ctx().request_repaint();
            }
        } else {
            ui.label(crate::i18n::t("voucher.saving"));
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
    }

    /// Shows the engine's answer for the command that ran.
    fn finish_post(&mut self, reply: CommandReply) {
        if !matches!(reply, CommandReply::Booked(_)) {
            self.master_refused();
        }
        self.notice = Some(match reply {
            CommandReply::Booked(result) => {
                self.master_created(result.created);
                Notice::Info(crate::i18n::t("masters.saved"))
            }
            CommandReply::Unsupported(u) => Notice::Warn(crate::i18n::tf(
                "masters.not_supported",
                &[("what", &u.what), ("reason", &u.reason)],
            )),
            CommandReply::Failed(reason) => {
                Notice::Error(crate::i18n::tf("voucher.not_saved", &[("reason", &reason)]))
            }
        });
    }
}

/// The name of the group a ledger is under, as the screens show it. A ledger with no group is the
/// predefined Profit & Loss A/c, which TallyPrime keeps under Primary
/// (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>,
/// read 2026-11-27). `None` when the ledger names a group the books do not hold.
#[must_use]
pub fn ledger_group_name(
    masters: &ledgerly_model::Masters,
    ledger: &ledgerly_model::Ledger,
) -> Option<String> {
    match ledger.group {
        None => Some(crate::i18n::t("masters.under_primary")),
        Some(id) => masters.groups.get(&id).map(|g| g.name.clone()),
    }
}
