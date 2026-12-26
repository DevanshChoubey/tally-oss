//! The entry screen's state: the draft, the focus and the editing keys' effects.

use std::collections::{BTreeMap, VecDeque};

use ledgerly_core::{
    Date, FinancialYear, GroupId, LedgerId, Outcome, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{Books, Masters, Voucher};
use thiserror::Error;

use crate::keymap::{self, Keymap};
use crate::screens::item_invoice::extras::Extras;
use crate::shell::submit::CommandReply;
use crate::worker::Ticket;

use super::alter::DraftSource;
use super::amount::eval_amount;
use super::date::{format_entry_date, parse_entry_date};
use super::draft::{Balance, BillDraft, DraftRow, LedgerRef, VoucherDraft, mode_label};
use super::kind::EntryKind;
use super::search::{PickerItem, is_cash_or_bank, search_ledgers_preferring, search_ledgers_where};

/// How many recently used ledgers are remembered.
const RECENTS_LIMIT: usize = 20;

/// Which field has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The date.
    Date,
    /// The Voucher no. box of a Manual or Automatic (Manual Override) type (round s38).
    Number,
    /// The ledger of line `0` (0-based).
    Ledger(usize),
    /// The amount of line `0` (0-based).
    Amount(usize),
    /// The mode of a single-entry voucher (NEFT, UPI, ...), after a bank account.
    Mode,
    /// The Inst No. of a single-entry voucher's bank account, after the mode (round s32).
    InstNo,
    /// The Inst date of a single-entry voucher's bank account, after the Inst No. (round s32).
    InstDate,
    /// The transaction type in the bank details of line `0` (0-based), on a bank account.
    BankMode(usize),
    /// The Inst No. in the bank details of line `0` (0-based).
    BankInstNo(usize),
    /// The Inst date in the bank details of line `0` (0-based).
    BankInstDate(usize),
    /// The amount settled against open bill `0` (0-based) in the bill-wise details.
    Bill(usize),
    /// The Cost category box of the open line's cost centres (round s34, mock
    /// `payment.cost-category-pick`): the category of the part the cursor was last on.
    CostCategory,
    /// The cost centre of part `0` (0-based) in the cost centres of the open line.
    CostCentre(usize),
    /// The amount of part `0` (0-based) in the cost centres of the open line.
    CostAmount(usize),
    /// The type of reference `0` (0-based) typed under the open bills.
    RefKind(usize),
    /// The name of reference `0` (0-based) typed under the open bills.
    RefName(usize),
    /// The due date or credit days of reference `0` (0-based): New Ref and Advance (round s32).
    RefDue(usize),
    /// The amount of reference `0` (0-based) typed under the open bills.
    RefAmount(usize),
    /// The narration.
    Narration,
}

/// A ledger the user asked to create with Alt+C, for the host to create through the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateLedgerRequest {
    /// The new ledger's name.
    pub name: String,
    /// The group to create it under.
    pub group: GroupId,
}

/// Why a screen could not be opened.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OpenError {
    /// The voucher type is not in the masters.
    #[error("voucher type {0:?} does not exist")]
    UnknownVoucherType(VoucherTypeId),
    /// The voucher type is switched off.
    #[error("voucher type '{0}' is not active; switch it on in its master first")]
    Inactive(String),
    /// The voucher to alter is not in the books.
    #[error("voucher {0:?} is not in the books")]
    UnknownVoucher(VoucherId),
}

/// A saved voucher open for alteration (round s32): the voucher as stored, the draft it opened
/// as, and whether the engine has taken the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Alteration {
    /// The voucher as the books hold it.
    pub(super) stored: Voucher,
    /// The draft as it opened: Esc leaves without asking while the draft is still this.
    pub(super) opened: VoucherDraft,
    /// The engine took the change; the screen closes on its next frame.
    pub(super) saved: bool,
    /// The save asks about a changed reconciled bank line: the bank date it holds.
    pub(super) asking: Option<ledgerly_core::Date>,
    /// The answer given, Remove or Retain, with the draft it was given for: it holds only while
    /// the draft is still that one, and a refused save forgets it.
    pub(super) bank_choice: Option<(super::BankDateChoice, VoucherDraft)>,
}

impl Alteration {
    /// The answer that holds for `draft`.
    pub(super) fn choice_for(&self, draft: &VoucherDraft) -> Option<super::BankDateChoice> {
        self.bank_choice
            .as_ref()
            .filter(|(_, given)| given == draft)
            .map(|(choice, _)| *choice)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Notice {
    Error(String),
    Info(String),
}

/// The create-ledger form Alt+C opens: the name and the group typed so far.
pub(crate) struct CreateForm {
    /// The new ledger's name.
    pub(crate) name: String,
}

/// The two notes of a contra with no account and no amount (index.html:2150).
pub(super) const CONTRA_EMPTY: &str =
    "Pick the cash or bank account first.\nAn amount of zero cannot be posted.";

/// The accounting voucher entry screen (card U4).
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent screen modes (focus pending, discard question, save question, create form); a state enum would not model them"
)]
pub struct VoucherEntryScreen {
    /// The voucher type's name as the books hold it.
    pub(super) type_name: String,
    /// How the type numbers its vouchers (round s38): Manual and Automatic (Manual Override)
    /// have a Voucher no. box, Multi-user Auto heads the voucher with `N<Auto>`.
    pub(super) numbering: ledgerly_model::NumberingMethod,
    /// The language of the screen's words, set from the context on each frame.
    pub(super) tr: crate::i18n::Tr,
    /// The keymap the screen reads its keys from (the classic preset until the shell passes its own).
    pub(super) keymap: Keymap,
    pub(super) fy: FinancialYear,
    pub(super) books_begin: Date,
    pub(super) draft: VoucherDraft,
    pub(super) balances: BTreeMap<LedgerId, SignedAmount>,
    pub(super) recents: Vec<LedgerId>,
    pub(super) focus: Field,
    pub(super) focus_pending: bool,
    pub(super) pick_index: usize,
    /// What is typed in the Cost category box, `None` while it shows the category of the part
    /// (round s34).
    pub(super) cost_category_text: Option<String>,
    /// The part of the open line the Cost category box chooses for: the one the cursor was last
    /// on (round s34).
    pub(super) cost_category_part: usize,
    /// Whether the open cost centres ask the Cost category first: the company has more than one
    /// (round s34).
    pub(super) cost_category_asked: bool,
    pub(super) create: Option<CreateForm>,
    /// The form itself, drawn on top of the voucher while `create` is set.
    pub(super) on_top: Option<Box<crate::screens::create_on_top::CreateOnTop>>,
    pub(super) confirm_discard: bool,
    /// Enter on the narration asked "Save?"; a second Enter saves, Esc keeps editing (UX review
    /// F-09, DESIGN.md section 4).
    pub(super) accepting: bool,
    /// The voucher key that asked "discard?": on yes that voucher opens here (UX review F-15).
    pub(super) switch_to: Option<crate::keymap::Action>,
    pub(super) notice: Option<Notice>,
    pub(super) outbox: Option<Voucher>,
    pub(super) master_requests: Vec<CreateLedgerRequest>,
    /// The post the worker is running for this screen, if any. While it runs the screen shows
    /// "Saving..." and takes no keys, so a second save cannot start.
    pub(super) posting: Option<Ticket<CommandReply>>,
    /// Ledgers asked for with Alt+C that are waiting for the worker, oldest first.
    pub(super) create_queue: VecDeque<CreateLedgerRequest>,
    /// The ledger create the worker is running: the name asked for, and the ticket.
    pub(super) creating: Option<(String, Ticket<CommandReply>)>,
    /// Where parts of the screen were drawn in the last frame, for layout tests.
    pub(super) shown: super::draw::Shown,
    /// The number the voucher will get and the account's balance after it, from the engine.
    pub(super) extras: Extras,
    /// The line whose bill-wise details are open, and whether they were filled in already.
    pub(super) panel: Option<BillPanel>,
    /// The cost centre classes a line can be split by (round s111).
    pub(super) cost_classes: super::cost_class::CostClasses,
    /// The line whose cost centres are open.
    pub(super) cost_panel: Option<usize>,
    /// The line whose bank details are open (round s32).
    pub(super) bank_panel: Option<usize>,
    /// Whether the account is a bank account, so Enter on it goes to the mode.
    pub(super) mode_stop: bool,
    /// Ctrl+P: the voucher saved last and its print preview.
    pub(super) entry_print: crate::screens::entry_print::EntryPrint,
    /// Alt+T: the engine's TDS working for the draft.
    pub(super) tds_card: super::tds_card::TdsCard,
    /// Whether a sum the party paid back of an advance counts towards the year's limits, as this
    /// voucher's TDS card was answered.
    pub(super) paid_back: Option<ledgerly_api::tds::rules::PaidBack>,
    /// The warning on a receipt of such a sum.
    pub(super) repaid_note: super::repaid::RepaidNote,
    /// Alt+J on a journal: the reverse-charge tax in the books (mock `journal.rcm-adjust`).
    pub(super) stat_card: super::stat_card::StatCard,
    /// Ctrl+F on a payment: the reverse-charge tax raised, paid and due (mock `payment.rcm-liability`).
    pub(super) pay_card: super::pay_card::PayCard,
    /// Alt+J on a receipt: the GST details of its advance (mock `receipt.advance-details`).
    pub(super) advance_card: super::advance_card::AdvanceCard,
    /// Alt+J on a payment: the nature of payment and GST answer for tax on its advance (mock
    /// `payment.advance-tds`).
    pub(super) advance_tds_card: super::advance_tds_card::AdvanceTdsCard,
    /// The mark Fill the lines put on the journal: the extra field's name and value, added to the
    /// voucher the draft builds.
    pub(super) stat_mark: Option<(super::kind::EntryKind, String, String)>,
    /// The lines filled from a card are the tax of the GSTIN chosen, so it is not changed under
    /// them (round s111).
    pub(super) mark_gstin: bool,
    /// The second mark of an input credit journal, its reason (round s93).
    pub(super) stat_extra: Option<(super::kind::EntryKind, String, String)>,
    /// The class for forex gain/loss adjustments, when the journal's type has one.
    pub(super) forex_class: super::forex_class::ForexClass,
    /// Keys typed while the keyboard moves to the next field (UX review F-23).
    pub(super) type_ahead: crate::ui::form::TypeAhead,
    /// The field that had the keyboard when the last frame drew it.
    pub(super) keyboard_on: Option<Field>,
    /// The saved voucher being altered, when the screen alters one (round s32).
    pub(super) alteration: Option<Box<Alteration>>,
    /// The saved voucher this one is inserted before, when the screen was opened with Alt+I from
    /// a list (round s102).
    pub(super) insertion: Option<Box<super::insert::Insertion>>,
}

/// The bill-wise details that are open: the line they belong to and whether the open bills have
/// been offered as a default yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BillPanel {
    /// The line (0-based).
    pub(super) row: usize,
    /// Whether the first open bill was given the line's amount (once the engine answered).
    pub(super) offered: bool,
}
impl VoucherEntryScreen {
    /// Opens an entry screen for voucher type `type_id`, dated `today` (in financial year `fy`).
    ///
    /// Returns `Unsupported` for voucher kinds this screen does not enter.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher type is missing or inactive.
    pub fn open(
        books: &Books,
        type_id: VoucherTypeId,
        fy: FinancialYear,
        today: Date,
    ) -> Result<Outcome<Self>, OpenError> {
        let voucher_type = books
            .masters
            .voucher_types
            .get(&type_id)
            .ok_or(OpenError::UnknownVoucherType(type_id))?;
        if !voucher_type.active {
            return Err(OpenError::Inactive(voucher_type.name.clone()));
        }
        let kind = match EntryKind::from_base(voucher_type.base) {
            Outcome::Value(kind) => kind,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // A number that must be typed is asked first; a prefilled one is one Shift+Enter back
        // from the first line (round s38, our own order: the page gives none).
        let numbering = voucher_type.numbering.method;
        let focus = if numbering == ledgerly_model::NumberingMethod::Manual {
            Field::Number
        } else {
            Field::Ledger(0)
        };
        Ok(Outcome::Value(VoucherEntryScreen {
            type_name: voucher_type.name.clone(),
            numbering,
            tr: crate::i18n::Tr::default(),
            keymap: keymap::classic(),
            fy,
            books_begin: books.company.books_begin,
            draft: VoucherDraft {
                registration: crate::screens::gstin_choice::GstinChoice::of(&books.company),
                ..VoucherDraft::new(type_id, kind, format_entry_date(today))
            },
            balances: BTreeMap::new(),
            recents: Vec::new(),
            focus,
            focus_pending: true,
            type_ahead: crate::ui::form::TypeAhead::default(),
            keyboard_on: None,
            pick_index: 0,
            cost_category_text: None,
            cost_category_part: 0,
            cost_category_asked: false,
            create: None,
            on_top: None,
            confirm_discard: false,
            accepting: false,
            switch_to: None,
            notice: None,
            outbox: None,
            master_requests: Vec::new(),
            posting: None,
            create_queue: VecDeque::new(),
            creating: None,
            shown: super::draw::Shown::default(),
            extras: Extras::default(),
            panel: None,
            cost_classes: super::cost_class::CostClasses::default(),
            cost_panel: None,
            bank_panel: None,
            mode_stop: false,
            entry_print: crate::screens::entry_print::EntryPrint::default(),
            tds_card: super::tds_card::TdsCard::default(),
            paid_back: None,
            repaid_note: super::repaid::RepaidNote::default(),
            stat_card: super::stat_card::StatCard::default(),
            pay_card: super::pay_card::PayCard::default(),
            advance_card: super::advance_card::AdvanceCard::default(),
            advance_tds_card: super::advance_tds_card::AdvanceTdsCard::default(),
            stat_mark: None,
            mark_gstin: false,
            stat_extra: None,
            forex_class: super::forex_class::ForexClass::default(),
            alteration: None,
            insertion: None,
        }))
    }

    /// Opens saved voucher `id` for alteration (round s32; `alter.rs`): the draft holds its date,
    /// narration and lines, and saving sends `AlterVoucher` for the same id.
    ///
    /// `Unsupported` when the entry screen does not enter the voucher's kind, or cannot hold the
    /// voucher without losing something ([`super::alterable`] says why); the caller shows the
    /// voucher for display instead.
    ///
    /// # Errors
    /// [`OpenError`] when the voucher or its type is missing, or the type is inactive.
    pub fn alter(
        books: &Books,
        id: VoucherId,
        fy: FinancialYear,
    ) -> Result<Outcome<Self>, OpenError> {
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(OpenError::UnknownVoucher(id))?;
        Self::alter_from(books, stored, fy, stored, DraftSource::Stored)
    }

    /// [`Self::alter`] for a voucher that carries TDS or TCS (round s33, mock `journal.alter-tds`):
    /// `typed` is the voucher as it was typed, from
    /// [`ledgerly_api::Api::tax_at_source_alteration`], without the duty lines saving added. The
    /// draft holds `typed`; saving works the tax out again
    /// ([`ledgerly_api::Api::apply_tax_at_source_altered`]), and the TDS card opens on it.
    ///
    /// # Errors
    /// As [`Self::alter`].
    pub fn alter_as_typed(
        books: &Books,
        id: VoucherId,
        fy: FinancialYear,
        typed: &Voucher,
    ) -> Result<Outcome<Self>, OpenError> {
        let stored = books
            .vouchers
            .get(&id)
            .ok_or(OpenError::UnknownVoucher(id))?;
        if typed.id != stored.id || typed.type_id != stored.type_id {
            return Ok(Outcome::unsupported(
                "altering this voucher on the entry screen",
                "the voucher as typed is not the stored voucher",
            ));
        }
        Self::alter_from(books, stored, fy, typed, DraftSource::Engine)
    }

    /// The alteration of `stored`, its draft made from `typed`, which is from `source`.
    fn alter_from(
        books: &Books,
        stored: &Voucher,
        fy: FinancialYear,
        typed: &Voucher,
        source: DraftSource,
    ) -> Result<Outcome<Self>, OpenError> {
        let mut screen = match Self::open(books, stored.type_id, fy, stored.date)? {
            Outcome::Value(screen) => screen,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let draft = match super::alterable(typed, screen.draft.kind, books, source) {
            Outcome::Value(draft) => draft,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        screen.draft = draft.clone();
        screen.extras.altering = Some(stored.id);
        screen.alteration = Some(Box::new(Alteration {
            stored: stored.clone(),
            opened: draft,
            saved: false,
            asking: None,
            bank_choice: None,
        }));
        screen.advance_card.load(stored);
        screen.advance_tds_card.load(stored);
        screen.paid_back =
            ledgerly_api::tds::voucher::stored_paid_back(stored).and_then(Result::ok);
        // The tax saving added is worked out again on the draft: the card shows it.
        if typed != stored {
            screen.tds_card.toggle();
        }
        // Foreign amounts are typed back as text (round s33): the untouched draft must give the
        // stored voucher back exactly, or the voucher opens for display, saying why.
        if !stored.rare.forex.is_empty() {
            const WHAT: &str = "altering this voucher on the entry screen";
            if typed != stored {
                return Ok(Outcome::unsupported(
                    WHAT,
                    "the voucher has both TDS or TCS and amounts in a foreign currency; altering that is not built yet",
                ));
            }
            match screen.build(&books.masters) {
                Ok(Outcome::Value(v)) if &v == stored => {}
                Ok(Outcome::Value(_)) => {
                    return Ok(Outcome::unsupported(
                        WHAT,
                        "its amounts in a foreign currency, typed back, do not give the voucher as saved (a currency's symbol or a bill's amount differs); saving it here would change figures nobody touched",
                    ));
                }
                Ok(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
                Err(e) => {
                    return Ok(Outcome::unsupported(
                        WHAT,
                        format!("its amounts in a foreign currency cannot be typed back: {e}"),
                    ));
                }
            }
        }
        Ok(Outcome::Value(screen))
    }

    /// The saved voucher this screen alters, if it alters one.
    #[must_use]
    pub fn altering(&self) -> Option<&Voucher> {
        self.alteration.as_ref().map(|a| &a.stored)
    }

    /// The bank date a save asks about: the alteration changed the amount or instrument number
    /// of a reconciled bank line (or dropped it), and no answer was given yet.
    pub(super) fn reconciled_question(&self, masters: &Masters) -> Option<ledgerly_core::Date> {
        let a = self.alteration.as_ref()?;
        if a.choice_for(&self.draft).is_some() {
            return None;
        }
        let Ok(Outcome::Value(v)) = self.draft.build_voucher(masters, self.fy, self.books_begin)
        else {
            return None;
        };
        super::alter::reconciled_change(&a.stored, &super::merged(&a.stored, v))
    }

    /// The voucher the draft makes: for an alteration, the stored voucher with the draft's date,
    /// narration and lines ([`super::merged`]).
    ///
    /// # Errors
    /// The errors of [`VoucherDraft::build_voucher`].
    pub(super) fn build(
        &self,
        masters: &Masters,
    ) -> Result<Outcome<Voucher>, super::draft::DraftError> {
        self.build_with(masters, None)
    }

    /// The voucher the Save button asks the engine about. While the save still has the
    /// reconciled-voucher question to ask, it is the voucher answered Remove: Remove is always one
    /// of the answers, so Save stays open and a mouse user reaches the question as Ctrl+A does
    /// (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06).
    ///
    /// # Errors
    /// The errors of [`VoucherDraft::build_voucher`].
    pub(super) fn build_for_gate(
        &self,
        masters: &Masters,
    ) -> Result<Outcome<Voucher>, super::draft::DraftError> {
        let asking = self.reconciled_question(masters).is_some();
        self.build_with(masters, asking.then_some(super::BankDateChoice::Remove))
    }

    /// [`Self::build`] with `answer` in place of the answer given to the question, if any.
    fn build_with(
        &self,
        masters: &Masters,
        answer: Option<super::BankDateChoice>,
    ) -> Result<Outcome<Voucher>, super::draft::DraftError> {
        let built = self
            .draft
            .build_voucher(masters, self.fy, self.books_begin)?;
        let out = match (built, &self.alteration) {
            (Outcome::Value(v), Some(a)) => {
                let choice = answer.or_else(|| a.choice_for(&self.draft));
                let merged = super::alter::with_bank_choice(
                    &a.stored,
                    super::merged(&a.stored, v),
                    choice.unwrap_or(super::BankDateChoice::Retain),
                );
                let removed = choice == Some(super::BankDateChoice::Remove);
                match super::alter::dropped_bank_date(&a.stored, &merged).filter(|_| !removed) {
                    Some(date) => Outcome::unsupported(
                        self.tr.t("voucher.alter.reconciled_what"),
                        self.tr.tf(
                            "voucher.alter.reconciled",
                            &[("date", &crate::ui::format::date(date))],
                        ),
                    ),
                    None => Outcome::Value(merged),
                }
            }
            (built, _) => built,
        };
        // The mark belongs to the kind of voucher it was filled for: the type may have been
        // switched after Fill the lines.
        let marks = [self.stat_mark.as_ref(), self.stat_extra.as_ref()];
        let advance = self.advance_marks();
        let advance_tds = self.advance_tds_mark();
        Ok(match out {
            Outcome::Value(mut v) => {
                // An altered receipt starts from the stored one: details the card no longer holds
                // whole are taken off, so an old pick never stays behind a half-typed new one.
                if self.draft.kind == super::kind::EntryKind::Receipt {
                    for key in ledgerly_api::ADVANCE_KEYS {
                        v.rare.extra.remove(key);
                    }
                }
                for (key, value) in advance {
                    v.rare.extra.insert(key, value);
                }
                // The same for an altered payment's answers about tax on its advance.
                if self.draft.kind == super::kind::EntryKind::Payment {
                    v.rare
                        .extra
                        .remove(ledgerly_api::tds::voucher::ADVANCE_TDS_KEY);
                }
                if let Some((key, value)) = advance_tds {
                    v.rare.extra.insert(key, value);
                }
                super::repaid::mark(&mut v, self.paid_back);
                for (_, key, value) in marks
                    .into_iter()
                    .flatten()
                    .filter(|(kind, _, _)| *kind == self.draft.kind)
                {
                    v.rare.extra.insert(key.clone(), value.clone());
                }
                Outcome::Value(v)
            }
            other @ Outcome::Unsupported(_) => other,
        })
    }

    /// The pages the print preview shows, when it is open.
    #[must_use]
    pub fn print_preview(&self) -> Option<&ledgerly_api::PrintedDocument> {
        self.entry_print.preview()
    }

    /// Replaces the save dialog the print preview opens.
    pub fn set_print_picker(&mut self, picker: crate::screens::print_job::SavePicker) {
        self.entry_print.set_picker(picker);
    }

    /// The voucher being entered.
    #[must_use]
    pub fn draft(&self) -> &VoucherDraft {
        &self.draft
    }

    /// The voucher being entered, for the host to prefill (for example from an AI proposal).
    pub fn draft_mut(&mut self) -> &mut VoucherDraft {
        &mut self.draft
    }

    /// The field that has the keyboard.
    #[must_use]
    pub fn focus(&self) -> Field {
        self.focus
    }

    /// Where the field captioned `name` was drawn in the last frame.
    #[must_use]
    pub fn field_rect(&self, name: &str) -> Option<egui::Rect> {
        self.shown
            .fields
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, r)| *r)
    }

    /// The line table's headings and where each was drawn in the last frame, left to right.
    #[must_use]
    pub fn heading_rects(&self) -> Vec<(&'static str, egui::Rect)> {
        self.shown.heads.clone()
    }

    /// Where the open type-ahead list was drawn in the last frame; `None` when none was open.
    #[must_use]
    pub fn picker_rect(&self) -> Option<egui::Rect> {
        self.shown.picker
    }

    /// Whether the contra was just refused for having no account and no amount, which the screen
    /// draws with both lines listed and what each needs (index.html `SCREENS.contra`,
    /// validation-error).
    #[must_use]
    pub(super) fn contra_refused(&self) -> bool {
        self.draft.kind == EntryKind::Contra && self.error_text() == Some(CONTRA_EMPTY)
    }

    /// The current error message, if any.
    #[must_use]
    pub fn error_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Error(s)) => Some(s),
            Some(Notice::Info(_)) | None => None,
        }
    }

    /// The current information message, if any.
    #[must_use]
    pub fn info_text(&self) -> Option<&str> {
        match &self.notice {
            Some(Notice::Info(s)) => Some(s),
            Some(Notice::Error(_)) | None => None,
        }
    }

    /// Ledger balances to show in the type-ahead, from the engine through the API.
    pub fn set_balances(&mut self, balances: BTreeMap<LedgerId, SignedAmount>) {
        self.balances = balances;
    }

    /// Recently used ledgers, most recent first.
    pub fn set_recents(&mut self, recents: Vec<LedgerId>) {
        self.recents = recents;
    }

    pub(super) fn go(&mut self, field: Field) {
        match field {
            Field::CostCentre(k) | Field::CostAmount(k) => self.cost_category_part = k,
            Field::CostCategory
            | Field::Date
            | Field::Number
            | Field::Ledger(_)
            | Field::Amount(_)
            | Field::Mode
            | Field::InstNo
            | Field::InstDate
            | Field::BankMode(_)
            | Field::BankInstNo(_)
            | Field::BankInstDate(_)
            | Field::Bill(_)
            | Field::RefKind(_)
            | Field::RefName(_)
            | Field::RefDue(_)
            | Field::RefAmount(_)
            | Field::Narration => {}
        }
        if field != Field::CostCategory {
            self.cost_category_text = None;
        }
        self.focus = field;
        self.focus_pending = true;
        self.pick_index = 0;
    }

    /// Shows `message` as the error; the keyboard stays in the field that has it (a refusal
    /// never moves focus, UX review F-02), so that field asks for the keyboard again.
    /// Ctrl+H on a payment or receipt (round s34, mock `payment.double-entry`): the payment page
    /// says Ctrl+H changes the default single entry mode to double entry mode
    /// (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06). Into
    /// double entry mode, the account line keeps its place and takes the total of the other lines
    /// as its typed amount (empty when one of them does not read). Back to single entry mode only
    /// when the account line is the one line on the paying side; its amount is then the total
    /// again and is not typed. A draft altering a saved voucher keeps its mode.
    pub(super) fn switch_entry_mode(&mut self) {
        if !self.draft.kind.is_single_entry() || self.alteration.is_some() {
            return;
        }
        // The account's side: a payment credits it, a receipt debits it.
        let paying = self.draft.kind.first_side();
        if self.draft.double_entry {
            let fits = self.draft.rows.first().is_some_and(|r| r.side == paying)
                && self
                    .draft
                    .rows
                    .iter()
                    .skip(1)
                    .filter(|r| !r.is_blank())
                    .all(|r| r.side != paying);
            if !fits {
                self.fail(crate::i18n::t("voucher.entry_mode.cannot_single"));
                return;
            }
            // The account's typed amount must be the other lines' total, which single entry mode
            // works out; otherwise going back would drop a figure the user typed.
            let typed = self
                .draft
                .rows
                .first()
                .map_or("", |r| r.amount_text.trim())
                .to_owned();
            if !typed.is_empty() {
                let mut total = Some(ledgerly_core::Paise::ZERO);
                for r in self.draft.rows.iter().skip(1) {
                    if r.amount_text.trim().is_empty() {
                        continue;
                    }
                    total = match (total, eval_amount(&r.amount_text)) {
                        (Some(t), Ok(a)) => t.checked_add(a).ok(),
                        (None | Some(_), Err(_)) | (None, Ok(_)) => None,
                    };
                }
                if total.is_none() || eval_amount(&typed).ok() != total {
                    self.fail(crate::i18n::t("voucher.entry_mode.not_total"));
                    return;
                }
            }
            if let Some(first) = self.draft.rows.first_mut() {
                first.amount_text.clear();
                // The account's bank details go back to the head.
                let bank = std::mem::take(&mut first.bank);
                self.draft.mode_text = bank.mode;
                self.draft.inst_no_text = bank.inst_no;
                self.draft.inst_date_text = bank.inst_date;
            }
            self.draft.double_entry = false;
            return;
        }
        let mut total = Some(ledgerly_core::Paise::ZERO);
        for r in self.draft.rows.iter().skip(1) {
            if r.amount_text.trim().is_empty() {
                continue;
            }
            total = match (total, eval_amount(&r.amount_text)) {
                (Some(t), Ok(a)) => t.checked_add(a).ok(),
                (None | Some(_), Err(_)) | (None, Ok(_)) => None,
            };
        }
        if let Some(first) = self.draft.rows.first_mut() {
            // The account's bank details, typed in the head in single entry mode, go with its line,
            // which asks them in its own popup in double entry mode.
            first.bank = super::BankText {
                mode: std::mem::take(&mut self.draft.mode_text),
                inst_no: std::mem::take(&mut self.draft.inst_no_text),
                inst_date: std::mem::take(&mut self.draft.inst_date_text),
            };
            first.amount_text = total
                .filter(|t| !t.is_zero())
                .map_or_else(String::new, |t| {
                    let abs = t.get().unsigned_abs();
                    let sign = if t.is_negative() { "-" } else { "" };
                    format!("{sign}{}.{:02}", abs / 100, abs % 100)
                });
        }
        self.draft.double_entry = true;
    }

    pub(super) fn fail(&mut self, message: impl Into<String>) {
        self.notice = Some(Notice::Error(message.into()));
        self.focus_pending = true;
    }

    /// The field that follows the ledger of line `i`: the amount, or for the single-entry account
    /// (line 0) the first particulars ledger, since the account has no amount of its own.
    pub(super) fn after_ledger(&self, i: usize) -> Field {
        if self.draft.is_single_entry() && i == 0 {
            Field::Ledger(1)
        } else {
            Field::Amount(i)
        }
    }

    /// As [`Self::after_ledger`], but a single-entry account that is a bank account is followed by
    /// its mode, and the answer is remembered for Shift+Enter.
    fn after_ledger_in(&mut self, masters: &Masters, i: usize) -> Field {
        if self.draft.is_single_entry() && i == 0 {
            self.mode_stop = match self.draft.rows.first().and_then(|r| r.ledger.as_ref()) {
                Some(LedgerRef::Chosen(id)) => {
                    masters.ledgers.get(id).is_some_and(|l| l.bank.is_some())
                }
                Some(LedgerRef::Pending(_)) | None => false,
            };
            if self.mode_stop {
                return Field::Mode;
            }
        }
        self.after_ledger(i)
    }

    pub(super) fn remember(&mut self, id: LedgerId) {
        self.recents.retain(|r| *r != id);
        self.recents.insert(0, id);
        self.recents.truncate(RECENTS_LIMIT);
    }

    /// The type-ahead list for the ledger field that has the keyboard (empty when another field
    /// has it, or its ledger is already picked).
    #[must_use]
    pub fn picker_items(&self, masters: &Masters) -> Vec<PickerItem> {
        let Field::Ledger(i) = self.focus else {
            return Vec::new();
        };
        match self.draft.rows.get(i) {
            Some(row) if row.ledger.is_none() => {
                if self.is_account_line(i) {
                    search_ledgers_where(
                        masters,
                        &row.ledger_text,
                        &self.recents,
                        &self.balances,
                        |l| is_cash_or_bank(masters, l),
                    )
                } else {
                    // Particulars and journal lines: cash and bank ledgers are not listed until
                    // typed for ("Cash or Bank ledger does not appear for selection by default
                    // under List of Ledger Accounts",
                    // <https://help.tallysolutions.com/tally-prime/accounting/payments-and-receipts-tally/>;
                    // for a journal, "click Show More",
                    // <https://help.tallysolutions.com/tally-prime/accounting-and-inventory/accounting-faq/>;
                    // both read 2026-12-01).
                    search_ledgers_preferring(
                        masters,
                        &row.ledger_text,
                        &self.recents,
                        &self.balances,
                        |l| !is_cash_or_bank(masters, l),
                    )
                }
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// Whether line `i` (0-based) takes only a cash or bank ledger: the Account of a single-entry
    /// payment or receipt, and every line of a contra ([`super::search::is_cash_or_bank`]).
    fn is_account_line(&self, i: usize) -> bool {
        match self.draft.kind {
            EntryKind::Contra => true,
            EntryKind::Payment | EntryKind::Receipt => i == 0,
            EntryKind::Journal | EntryKind::Memorandum | EntryKind::ReversingJournal => false,
        }
    }

    /// The highlighted line of the type-ahead list (0-based).
    #[must_use]
    pub fn pick_index(&self) -> usize {
        self.pick_index
    }

    /// Moves the highlight in the type-ahead list by `delta`, staying inside it.
    pub fn move_pick(&mut self, masters: &Masters, delta: isize) {
        let len = self.picker_items(masters).len();
        self.shift_pick(len, delta);
    }

    /// Moves the highlight by `delta` in a list of `len` items, staying inside it.
    pub(super) fn shift_pick(&mut self, len: usize, delta: isize) {
        let next = self.pick_index.saturating_add_signed(delta);
        self.pick_index = next.min(len.saturating_sub(1));
    }

    /// Types `text` into the ledger field of line `row` (0-based); a ledger already picked there
    /// is dropped, as the user is searching again.
    pub fn set_ledger_text(&mut self, row: usize, text: &str) {
        if let Some(r) = self.draft.rows.get_mut(row) {
            text.clone_into(&mut r.ledger_text);
            r.drop_ledger();
            self.pick_index = 0;
        }
    }

    /// Types `text` into the amount field of line `row` (0-based).
    pub fn set_amount_text(&mut self, row: usize, text: &str) {
        if let Some(r) = self.draft.rows.get_mut(row) {
            text.clone_into(&mut r.amount_text);
        }
    }

    /// Picks the mode from the chooser; the draft keeps the instrument's label.
    pub fn choose_mode(&mut self, kind: ledgerly_model::InstrumentKind) {
        mode_label(kind).clone_into(&mut self.draft.mode_text);
    }

    /// Enter: accepts the field that has the keyboard and moves on.
    pub fn submit(&mut self, masters: &Masters) {
        self.notice = None;
        match self.focus {
            Field::Date => self.submit_date(),
            Field::Number => self.go(Field::Ledger(0)),
            Field::Ledger(i) => self.submit_ledger(masters, i),
            Field::Amount(i) => self.submit_amount(masters, i),
            Field::Mode => self.submit_mode(masters),
            Field::InstNo => self.submit_inst_no(),
            Field::InstDate => self.submit_inst_date(),
            Field::BankMode(k) => self.submit_bank_mode(masters, k),
            Field::BankInstNo(k) => self.submit_bank_inst_no(k),
            Field::BankInstDate(k) => self.submit_bank_inst_date(masters, k),
            Field::Bill(k) => self.submit_bill(k),
            Field::CostCategory => self.submit_cost_category(masters),
            Field::CostCentre(k) => self.submit_cost_centre(masters, k),
            Field::CostAmount(k) => self.submit_cost_amount(k),
            Field::RefKind(k) => self.submit_ref_kind(k),
            Field::RefName(k) => self.submit_ref_name(k),
            Field::RefDue(k) => self.submit_ref_due(k),
            Field::RefAmount(k) => self.submit_ref_amount(k),
            Field::Narration => self.save(masters),
        }
    }

    /// Shift+Enter: back to the previous field.
    pub fn step_back(&mut self) {
        let previous = match self.focus {
            Field::Ledger(0) if self.shows_number_box() => Field::Number,
            Field::Date | Field::Number | Field::Ledger(0) => Field::Date,
            Field::Ledger(1) if self.draft.is_single_entry() && self.mode_stop => Field::InstDate,
            Field::Ledger(1) if self.draft.is_single_entry() => Field::Ledger(0),
            Field::Mode => Field::Ledger(0),
            Field::InstNo => Field::Mode,
            Field::InstDate => Field::InstNo,
            Field::BankMode(k) => Field::Amount(k),
            Field::BankInstNo(k) => Field::BankMode(k),
            Field::BankInstDate(k) => Field::BankInstNo(k),
            Field::Bill(0) => self
                .panel
                .map_or(Field::Ledger(0), |p| Field::Amount(p.row)),
            Field::Bill(k) => self.previous_bill(k).map_or_else(
                || {
                    self.panel
                        .map_or(Field::Ledger(0), |p| Field::Amount(p.row))
                },
                Field::Bill,
            ),
            Field::RefKind(_) | Field::RefName(_) | Field::RefDue(_) | Field::RefAmount(_) => {
                self.ref_step_back(self.focus)
            }
            // With more than one cost category, back from a centre is its part's category.
            Field::CostCentre(k) if self.cost_category_asked => {
                self.cost_category_part = k;
                Field::CostCategory
            }
            Field::CostCategory if self.cost_category_part > 0 => {
                Field::CostAmount(self.cost_category_part.saturating_sub(1))
            }
            Field::CostCentre(0) | Field::CostCategory => {
                self.cost_panel.map_or(Field::Ledger(0), Field::Amount)
            }
            Field::CostCentre(k) => Field::CostAmount(k.saturating_sub(1)),
            Field::CostAmount(k) => Field::CostCentre(k),
            Field::Ledger(i) => Field::Amount(i.saturating_sub(1)),
            Field::Amount(i) => Field::Ledger(i),
            Field::Narration => Field::Amount(self.draft.rows.len().saturating_sub(1)),
        };
        self.go(previous);
    }

    /// Whether the head has a Voucher no. box: a new voucher of a Manual or Automatic (Manual
    /// Override) type (round s38; help.tallysolutions.com/use-voucher-numbering-methods/, read
    /// 2026-12-07). A voucher being altered keeps its number.
    #[must_use]
    pub fn shows_number_box(&self) -> bool {
        use ledgerly_model::NumberingMethod as M;
        let typed = match self.numbering {
            M::Manual | M::AutomaticManualOverride => true,
            M::Automatic | M::MultiUserAuto | M::None => false,
        };
        typed && self.alteration.is_none()
    }

    /// The line under the Voucher no. box of a new voucher of an Automatic (Manual Override)
    /// type, naming the prefilled number; `None` for any other voucher.
    #[must_use]
    pub fn number_hint(&self) -> Option<String> {
        // Mock `journal.manual-override` (round s39): the line under the Voucher no. box of an
        // Automatic (Manual Override) type, from use-voucher-numbering-methods (read
        // 2026-12-07): a typed number is kept, and the next is prefilled after it.
        if self.alteration.is_some()
            || self.numbering != ledgerly_model::NumberingMethod::AutomaticManualOverride
        {
            return None;
        }
        let prefill = self.draft.number_prefill.as_deref()?;
        Some(crate::i18n::tf(
            "entry.number_hint",
            &[("number", prefill), ("type", &self.type_name)],
        ))
    }

    /// The number the page heading shows: the next number, written `N<Auto>` for a Multi-user
    /// Auto type ("the voucher number appears as `1<Auto>`", same page), the box's number for a
    /// type that has one; none when altering, whose title names the number.
    #[must_use]
    pub fn number_heading(&self) -> Option<String> {
        use ledgerly_model::NumberingMethod as M;
        // An alteration's title already names its number ("Payment alteration PY/0305"), as
        // the stock screens' do, so the heading draws no second one (round s51).
        if self.alteration.is_some() {
            return None;
        }
        match self.numbering {
            M::MultiUserAuto => self.extras.number.as_ref().map(|n| format!("{n}<Auto>")),
            M::Manual | M::AutomaticManualOverride => {
                let typed = self.draft.number_text.trim();
                (!typed.is_empty()).then(|| typed.to_owned())
            }
            M::Automatic | M::None => self.extras.number.clone(),
        }
    }

    /// Puts the next number in the box of an Automatic (Manual Override) type, unless the user
    /// has typed over the number last put there ("The next voucher number that appears
    /// prefilled", same page).
    pub(super) fn prefill_number(&mut self) {
        if self.numbering != ledgerly_model::NumberingMethod::AutomaticManualOverride
            || self.alteration.is_some()
        {
            return;
        }
        let Some(next) = self.extras.number.clone() else {
            return;
        };
        let untouched = self.draft.number_text.is_empty()
            || self.draft.number_prefill.as_deref() == Some(self.draft.number_text.as_str());
        if untouched && self.draft.number_prefill.as_deref() != Some(next.as_str()) {
            self.draft.number_text.clone_from(&next);
            self.draft.number_prefill = Some(next);
        }
    }

    pub(super) fn submit_date(&mut self) {
        match parse_entry_date(&self.draft.date_text, self.fy) {
            Ok(date) => {
                self.draft.date_text = format_entry_date(date);
                let next = if self.shows_number_box() {
                    Field::Number
                } else {
                    Field::Ledger(0)
                };
                self.go(next);
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    pub(super) fn submit_ledger(&mut self, masters: &Masters, i: usize) {
        let Some(row) = self.draft.rows.get(i) else {
            return;
        };
        if row.ledger.is_some() {
            {
                let next = self.after_ledger_in(masters, i);
                self.go(next);
            }
            return;
        }
        if row.ledger_text.trim().is_empty() {
            self.end_of_list(i);
            return;
        }
        match self.picker_items(masters).get(self.pick_index).cloned() {
            Some(PickerItem::Ledger(hit)) => {
                if let Some(r) = self.draft.rows.get_mut(i) {
                    r.take_ledger(LedgerRef::Chosen(hit.id));
                    r.ledger_text = hit.name;
                }
                self.remember(hit.id);
                let next = self.after_ledger_in(masters, i);
                self.go(next);
            }
            Some(PickerItem::Create { name }) => {
                self.create = Some(CreateForm { name });
            }
            None => self.fail(self.tr.t("voucher.no_ledger_match")),
        }
    }

    /// Enter on an empty ledger field: ends the list when the lines balance.
    pub(super) fn end_of_list(&mut self, i: usize) {
        if self.draft.is_single_entry() {
            return self.end_of_single_list(i);
        }
        let row_empty = self
            .draft
            .rows
            .get(i)
            .is_some_and(|r| r.amount_text.trim().is_empty());
        match self.draft.balance() {
            Ok(Balance::Balanced) if i > 0 && row_empty => {
                self.draft.rows.truncate(i);
                self.go(Field::Narration);
            }
            Ok(Balance::Balanced | Balance::Needs { .. }) => {
                self.fail(self.tr.t("voucher.pick_ledger"));
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Enter on an empty ledger field of a single-entry voucher: the list ends after at least one
    /// particulars line. The account is never a list end; it must be picked first.
    pub(super) fn end_of_single_list(&mut self, i: usize) {
        if i == 0 {
            return self.fail(self.tr.t("voucher.pick_cash_bank_first"));
        }
        let row_empty = self
            .draft
            .rows
            .get(i)
            .is_some_and(|r| r.amount_text.trim().is_empty());
        if !row_empty {
            return self.fail(self.tr.t("voucher.pick_ledger"));
        }
        if i == 1 {
            return self.fail(self.tr.t("voucher.pick_paid_first"));
        }
        self.draft.rows.truncate(i);
        self.go(Field::Narration);
    }

    pub(super) fn submit_amount(&mut self, masters: &Masters, i: usize) {
        let amount = match self.draft.line_amount(i) {
            Ok(Some(amount)) => amount,
            Ok(None) => return self.fail(self.tr.t("voucher.type_amount")),
            Err(e) => return self.fail(e.to_string()),
        };
        if amount.is_zero() {
            return self.fail(self.tr.t("voucher.zero_amount"));
        }
        // An amount in a foreign currency keeps its typed text: the voucher needs the amount in
        // the currency and its rate, not only the rupee value.
        if let Some(r) = self.draft.rows.get_mut(i)
            && super::forex::parse_forex(&r.amount_text).is_none()
        {
            r.amount_text = amount.to_rupees().to_string();
        }
        if self.line_takes_cost(masters, i) {
            // The ledger takes cost centres: they open before the bills and the next line.
            return self.open_cost(masters, i);
        }
        self.after_cost(masters, i);
    }

    /// What follows an accepted amount and its cost centres: the bank details of a line on a bank
    /// account (round s32), then [`Self::after_bank`].
    pub(super) fn after_cost(&mut self, masters: &Masters, i: usize) {
        if self.line_takes_bank(masters, i) {
            return self.open_bank(i);
        }
        self.after_bank(masters, i);
    }

    /// What follows an accepted amount, its cost centres and its bank details: the bill-wise
    /// details of a ledger that tracks bills, or the next line.
    pub(super) fn after_bank(&mut self, masters: &Masters, i: usize) {
        let account_line = i == 0 && self.draft.is_single_entry();
        if !account_line && self.line_tracks_bills(masters, i) {
            // The ledger tracks bills: its bill-wise details open before the next line.
            if let Some(r) = self.draft.rows.get_mut(i) {
                r.bills_done = false;
            }
            self.panel = Some(BillPanel {
                row: i,
                offered: false,
            });
            return self.go(Field::Bill(0));
        }
        self.after_amount(i);
    }

    /// What follows an accepted amount: the next line, or the narration.
    fn after_amount(&mut self, i: usize) {
        let next = i.saturating_add(1);
        if self.draft.is_single_entry() {
            // Single entry: each amount is followed by the next particulars line, which is always
            // there to be filled or finished with an empty Enter.
            if next >= self.draft.rows.len() {
                self.draft.push_particular();
            }
            return self.go(Field::Ledger(next));
        }
        if next < self.draft.rows.len() {
            return self.go(Field::Ledger(next));
        }
        match self.draft.balance() {
            Ok(Balance::Balanced) => self.go(Field::Narration),
            Ok(Balance::Needs { .. }) => match self.draft.push_prefilled_row() {
                Ok(()) => self.go(Field::Ledger(next)),
                Err(e) => self.fail(e.to_string()),
            },
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Whether the ledger of line `i` tracks bills.
    pub(super) fn line_tracks_bills(&self, masters: &Masters, i: usize) -> bool {
        match self.draft.rows.get(i).and_then(|r| r.ledger.as_ref()) {
            Some(LedgerRef::Chosen(id)) => masters
                .ledgers
                .get(id)
                .is_some_and(|l| l.bill_wise.is_some()),
            Some(LedgerRef::Pending(_)) | None => false,
        }
    }

    /// The open bills offered in the bill-wise details that are open, once the engine answered.
    #[must_use]
    pub fn open_bills(&self) -> Option<&[ledgerly_api::OpenBill]> {
        let panel = self.panel?;
        let row = self.draft.rows.get(panel.row)?;
        let LedgerRef::Chosen(ledger) = row.ledger.as_ref()? else {
            return None;
        };
        let date = parse_entry_date(&self.draft.date_text, self.fy).ok()?;
        self.extras.open_bills_for(*ledger, date)
    }

    /// Asks `api` for the open bills the bill-wise details list, as the worker does: `None` while
    /// no bill-wise details are open.
    pub fn read_open_bills(
        &self,
        api: &ledgerly_api::Api,
    ) -> Option<Result<Outcome<Vec<ledgerly_api::OpenBill>>, String>> {
        let (ledger, date) = self.open_bills_request()?;
        Some(crate::screens::item_invoice::extras::fetch_open_bills(
            api,
            ledger,
            date,
            self.extras.altering,
        ))
    }

    /// Hands in the open bills of `ledger` on the voucher's date, as the engine would answer.
    pub fn set_open_bills(&mut self, ledger: LedgerId, bills: Vec<ledgerly_api::OpenBill>) {
        if let Ok(date) = parse_entry_date(&self.draft.date_text, self.fy) {
            self.extras.set_open_bills(ledger, date, bills);
            self.offer_bills();
        }
    }

    /// Gives the first open bill the line's amount (or the bill's whole open amount when that is
    /// less), once, when the engine's list has arrived and nothing was typed. A default the user
    /// can overtype: the figures are the line's and the bill's own, nothing is added.
    pub(super) fn offer_bills(&mut self) {
        let Some(panel) = self.panel else {
            return;
        };
        if panel.offered {
            return;
        }
        let Some(open) = self.open_bills().map(<[_]>::to_vec) else {
            return;
        };
        let amount = self.draft.line_amount(panel.row).ok().flatten();
        let side = self.draft.rows.get(panel.row).map(|r| r.side);
        let Some(row) = self.draft.rows.get_mut(panel.row) else {
            return;
        };
        let first = side.and_then(|side| open.iter().find(|b| b.open.side != side));
        if row.bills.is_empty()
            && let (Some(first), Some(amount)) = (first, amount)
        {
            let part = first.open.amount.min(amount);
            row.bills.push(BillDraft {
                name: first.name.clone(),
                amount_text: part.to_rupees().to_string(),
            });
        }
        self.panel = Some(BillPanel {
            offered: true,
            ..panel
        });
        // The keyboard waits on the first bill while the list is read; once it is here, it goes
        // to the first bill the line can settle, or to the other references when there is none.
        if self.focus == Field::Bill(0) && !self.settles(0) {
            match self.next_bill(0) {
                Some(k) => self.go(Field::Bill(k)),
                None => self.go_ref(0),
            }
        }
    }

    /// Whether open bill `k` can be settled by the open line: an Against reference must be on
    /// the side opposite the bill (`ledgerly_engine::bills::validate_bill_refs`), so a bill on
    /// the line's own side takes no amount here.
    pub(super) fn settles(&self, k: usize) -> bool {
        let side = self
            .panel
            .and_then(|p| self.draft.rows.get(p.row))
            .map(|r| r.side);
        match (self.open_bills().and_then(|o| o.get(k)), side) {
            (Some(bill), Some(side)) => bill.open.side != side,
            (Some(_) | None, None) | (None, Some(_)) => false,
        }
    }

    /// The first bill after `k` the open line can settle.
    fn next_bill(&self, k: usize) -> Option<usize> {
        let count = self.open_bills().map_or(0, <[_]>::len);
        (k.saturating_add(1)..count).find(|j| self.settles(*j))
    }

    /// The last bill before `k` the open line can settle.
    fn previous_bill(&self, k: usize) -> Option<usize> {
        (0..k).rev().find(|j| self.settles(*j))
    }

    /// What the open line's typed bills and references add up to, when everything typed reads.
    fn typed_total(&self) -> Option<ledgerly_core::Paise> {
        let row = self.draft.rows.get(self.panel?.row)?;
        let mut sum = ledgerly_core::Paise::ZERO;
        let texts = row
            .bills
            .iter()
            .map(|b| b.amount_text.as_str())
            .chain(row.refs.iter().map(|r| r.amount_text.as_str()));
        for text in texts.filter(|t| !t.trim().is_empty()) {
            sum = sum.checked_add(eval_amount(text).ok()?).ok()?;
        }
        Some(sum)
    }

    /// Enter on an open bill's amount: the next bill the line can settle; after the last, the
    /// details are accepted when the bills add up to the line, and otherwise the keyboard goes on
    /// to the other references.
    pub(super) fn submit_bill(&mut self, k: usize) {
        if let Some(next) = self.next_bill(k) {
            return self.go(Field::Bill(next));
        }
        let line = self
            .panel
            .and_then(|p| self.draft.line_amount(p.row).ok().flatten());
        if line.is_some() && self.typed_total() == line {
            return self.accept_bills();
        }
        self.go_ref(0);
    }

    /// What is said when the bills of line `i` come to `settled` and the line to `amount`.
    fn bills_differ(
        &self,
        i: usize,
        settled: ledgerly_core::Paise,
        amount: ledgerly_core::Paise,
    ) -> String {
        let text = crate::i18n::tf(
            "s111.refs.sum",
            &[
                ("part", &crate::ui::format::amount(settled)),
                ("whole", &crate::ui::format::amount(amount)),
            ],
        );
        let typed = self.draft.rows.get(i).map(|r| r.amount_text.trim());
        let Some(line) = typed.filter(|t| super::forex::is_foreign_amount(t)) else {
            return text;
        };
        // Bills rounded one by one may come to a paisa more or less than the line (s111).
        let line = line.split('=').next().unwrap_or(line).trim();
        let hint = crate::i18n::tf(
            "s111.refs.rounding",
            &[
                ("line", line),
                ("amount", &crate::ui::format::amount(settled)),
            ],
        );
        format!("{text} {hint}")
    }

    /// Accepts the bill-wise details of the open line: what is settled must add up to the line's
    /// amount, or nothing is typed and the whole amount is On Account.
    pub(super) fn accept_bills(&mut self) {
        let Some(panel) = self.panel else {
            return;
        };
        let i = panel.row;
        let amount = match self.draft.line_amount(i) {
            Ok(Some(amount)) => amount,
            Ok(None) => return self.fail(self.tr.t("voucher.type_amount")),
            Err(e) => return self.fail(e.to_string()),
        };
        let mut settled = ledgerly_core::Paise::ZERO;
        let typed: Vec<BillDraft> = self.draft.rows.get(i).map_or_else(Vec::new, |r| {
            r.bills
                .iter()
                .filter(|b| !b.amount_text.trim().is_empty())
                .cloned()
                .collect()
        });
        for bill in &typed {
            let part = match eval_amount(&bill.amount_text) {
                Ok(part) => part,
                Err(e) => return self.fail(format!("{}: {e}", bill.name)),
            };
            if part.is_zero() {
                return self.fail(crate::i18n::tf(
                    "s111.refs.zero_bill",
                    &[("name", &bill.name)],
                ));
            }
            settled = match settled.checked_add(part) {
                Ok(sum) => sum,
                Err(e) => return self.fail(e.to_string()),
            };
        }
        let refs: Vec<super::refs::RefDraft> = self
            .draft
            .rows
            .get(i)
            .map_or_else(Vec::new, |r| super::refs::typed_refs(r).cloned().collect());
        let side = self
            .draft
            .rows
            .get(i)
            .map_or(ledgerly_core::DrCr::Dr, |r| r.side);
        for r in &refs {
            let allocation = match super::refs::ref_allocation(r, side, i.saturating_add(1)) {
                Ok(allocation) => allocation,
                Err(e) => return self.fail(e.to_string()),
            };
            settled = match settled.checked_add(allocation.amount.amount) {
                Ok(sum) => sum,
                Err(e) => return self.fail(e.to_string()),
            };
        }
        if !(typed.is_empty() && refs.is_empty()) && settled != amount {
            let text = self.bills_differ(i, settled, amount);
            return self.fail(text);
        }
        if let Some(row) = self.draft.rows.get_mut(i) {
            row.bills = typed;
            row.refs = refs;
            row.bills_done = true;
        }
        self.panel = None;
        self.after_amount(i);
    }

    /// Esc in the bill-wise details: back to the amount, with the details not accepted.
    pub fn close_bills(&mut self) {
        if let Some(panel) = self.panel.take() {
            self.go(Field::Amount(panel.row));
        }
    }

    /// Switches line `row` between Dr and Cr.
    pub fn toggle_side(&mut self, row: usize) {
        if let Some(r) = self.draft.rows.get_mut(row) {
            r.side = r.side.opposite();
        }
    }

    /// Deletes the line that has the keyboard (the only line is emptied instead). Bound to the
    /// keymap's `delete-line` action.
    pub fn delete_line(&mut self) {
        let (Field::Ledger(i) | Field::Amount(i)) = self.focus else {
            return;
        };
        if self.draft.is_single_entry() {
            return self.delete_single_line(i);
        }
        if self.draft.rows.len() <= 1 {
            self.draft.rows = vec![DraftRow::empty(self.draft.kind.first_side())];
            return self.go(Field::Ledger(0));
        }
        if i < self.draft.rows.len() {
            self.draft.rows.remove(i);
        }
        self.go(Field::Ledger(
            i.min(self.draft.rows.len().saturating_sub(1)),
        ));
    }

    /// Deletes a particulars line of a single-entry voucher. The account (line 0) stays, and one
    /// particulars line is always left to fill.
    pub(super) fn delete_single_line(&mut self, i: usize) {
        if i == 0 {
            return self.fail(self.tr.t("voucher.cash_bank_once"));
        }
        if i < self.draft.rows.len() {
            self.draft.rows.remove(i);
        }
        if self.draft.rows.len() < 2 {
            self.draft.push_particular();
        }
        let last = self.draft.rows.len().saturating_sub(1);
        self.go(Field::Ledger(i.min(last)));
    }
}
