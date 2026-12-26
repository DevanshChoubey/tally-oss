//! Purchase from a bill photo with the assistant (round s21, plan round D; mock states
//! `purchase-bill.choose`, `.reading`, `.ledger-lines`, `.rejected`, `.error` and `.accepted`).
//!
//! The person types the path of a PNG bill photo. The file is read on the worker: a file that is
//! not a PNG is refused with what failed, before anything reaches the assistant. The bytes go
//! through the engine's one gate (`Api::read_bill_photo`); the provider returns the bill's text
//! lines and the bill reader drafts a purchase, which is stored and waits in the review queue. The
//! card shows the printed figures as read, each labelled "from bill", with a box on the image for
//! every value read. The taxable value names no purchase ledger, so the person chooses one; the
//! engine checks the draft after every choice and its verdict is the check line. The engine total
//! is the party line of the engine's voucher and is shown only when the engine made one; the
//! screen computes no figure. Ctrl+A accepts through the engine, Alt+D rejects; both are logged.

use std::sync::Arc;

use egui::{
    Align2, Color32, ColorImage, FontId, Frame, Key, Margin, Modifiers, Rect, RichText, Stroke,
    StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui, vec2,
};
use ledgerly_api::{
    Accepted, AiDecision, AiGate, Api, BillCheck, BillRead, CloudBillChoice, CloudBillConsent,
    DraftCheck, DraftEdits, DraftField, EarlierRead, Proposal, ProviderPlace, RejectedField,
    SourceRef, VoucherDraft, needs_review, printed_head,
};
use ledgerly_core::{CancelToken, Date, DrCr, EventSeq, LedgerId, Outcome, Paise, VoucherId};

use crate::i18n::{lit, t};
use crate::keymap::Action;
use crate::screen::KeyHint;
use crate::screens::ai_gate;
use crate::screens::create_on_top::{CreateOnTop, OnTop};
use crate::screens::purchase_bill_answers::{self as answers, Bill, Lists, Pick, Texts};
use crate::screens::purchase_bill_cloud as cloud;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_H2, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::conf::{Confidence, conf};
use crate::ui::icon::{Icon, icon, icon_sized};
use crate::ui::note::{NoteKind, note};
use crate::ui::prop::{Prop, PropAction, PropState};
use crate::ui::prov::{ProvKind, prov};
use crate::ui::skeleton::{form, lines, loading};
use crate::ui::{bold_font, format, kind, para_text, tokens};
use crate::worker::ApiWorker;
use crate::{AppCtx, ScreenAction};

/// The image column's width inside its padding (400 points less 2 x 18, as the screen without
/// the assistant).
const IMAGE_WIDTH: f32 = 364.0;
/// The image column's least height inside its padding.
const IMAGE_HEIGHT: f32 = 484.0;
/// The gap between the columns.
const COLUMN_GAP: f32 = 16.0;
/// Under this width of the page the photo is drawn smaller.
const NARROW: f32 = 860.0;
/// The photo's width in a narrow window.
const NARROW_IMAGE_WIDTH: f32 = 150.0;
/// The files the dialog lists.
const KINDS: [&str; 4] = ["png", "jpg", "jpeg", "pdf"];
/// The eight bytes every PNG file starts with.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// One draft line as the card shows it: the printed amount and the ledger, or the choice to make.
#[derive(Debug, Clone)]
struct BillLine {
    /// Dr or Cr.
    side: DrCr,
    /// The ledger's name, when the reader matched one or the person chose one.
    ledger: Option<String>,
    /// The words the line was read from.
    read: String,
    /// The amount as printed on the bill.
    amount: Paise,
    /// Whether the reader left the line's ledger open, so the person chooses it.
    open: bool,
    /// A tax head whose ledger the engine finds.
    head: bool,
}

/// What the engine said of the draft with the person's choices.
#[derive(Debug, Clone)]
struct Checked {
    /// The draft lines with the chosen ledgers.
    lines: Vec<BillLine>,
    /// The party line of the engine's voucher, when the engine made one.
    engine_total: Option<Paise>,
    /// `Ok(())`, or why the engine does not make the voucher.
    verdict: Result<(), String>,
    /// The draft field it is blocked on.
    blocked_on: Option<String>,
    /// All the engine said of the bill.
    bill: BillCheck,
    /// The masters the lists choose from, as of this check.
    lists: Lists,
    /// The voucher's date and the lock date in force.
    dates: (Option<Date>, Option<Date>),
}

/// A read bill as the screen shows it.
#[derive(Debug, Clone)]
struct BillView {
    /// The stored draft.
    id: EventSeq,
    /// The draft as read, kept to check it again with the person's choices.
    draft: Box<VoucherDraft>,
    /// What was found on the bill and not used, and why.
    rejected: Vec<RejectedField>,
    /// Where the provider runs.
    place: ProviderPlace,
    /// The reader's lowest confidence, per mille.
    confidence: u16,
    /// What the person gave, chose and confirmed.
    edits: DraftEdits,
    /// The fields of the draft as read that need review (read by the OCR reader).
    review: Vec<DraftField>,
    /// The engine's word on the draft with `edits`.
    checked: Checked,
}

impl BillView {
    /// The bill as the questions of the card see it.
    fn bill(&self, open: bool) -> Bill<'_> {
        Bill {
            id: self.id.0,
            draft: &self.draft,
            edits: &self.edits,
            lists: &self.checked.lists,
            check: &self.checked.bill,
            blocked: match &self.checked.verdict {
                Ok(()) => None,
                Err(_) => Some(self.checked.blocked_on.as_deref().unwrap_or_default()),
            },
            open,
        }
    }
}

/// The photo, decoded on the worker, and the boxes of the values read from it.
#[derive(Debug, Clone)]
struct Photo {
    /// The file name, as the AI log keeps it.
    file: String,
    /// The decoded image.
    image: Arc<ColorImage>,
    /// The value, a label and a box `[x, y, w, h]` in image pixels for each value read.
    boxes: Vec<(DraftField, String, [u32; 4])>,
}

/// What a read gave the screen.
#[derive(Debug)]
enum ReadDone {
    /// A stored draft and the engine's check of it.
    Drafted(Box<Photo>, Box<BillView>),
    /// The gate refused.
    Refused(AiGate),
    /// The provider or the reader could not read the photo.
    Failed(String, String),
    /// The file is not one this build reads; nothing reached the assistant.
    FileError(String, String),
    /// The person cancelled before the provider ran.
    Cancelled,
    /// The very same file was read before.
    ReadBefore(Box<Photo>, EarlierRead),
    /// The provider is the user's cloud provider: the photo waits for the person's answer.
    NeedsConsent(Box<Photo>, Box<CloudBillConsent>),
}

/// The worker's answers.
#[derive(Debug)]
enum Reply {
    /// The gate for bill reading.
    Gate(Result<AiGate, String>),
    /// The read of a file.
    Read(Result<ReadDone, String>),
    /// The engine's check after the person chose a ledger.
    Checked(Result<Checked, String>),
    /// The accept: the posted voucher's number, or why nothing was posted.
    Accepted(Result<Result<String, String>, String>),
    /// The reject was recorded.
    Rejected(Result<(), String>),
    /// The refusal to send was recorded.
    Declined(Result<(), String>),
    /// What became of a draft that was taken into the purchase form.
    Decided(Result<Option<AiDecision>, String>),
}

/// Where the screen is.
#[derive(Debug, Clone)]
enum Phase {
    /// Waiting for a file path.
    Choose,
    /// The file is with the assistant.
    Reading(String),
    /// A draft waits for the person.
    Draft(Box<Photo>, Box<BillView>),
    /// Accepted; the engine posted the voucher with this number.
    Posted(Box<Photo>, Box<BillView>, String),
    /// Rejected; nothing was posted.
    Rejected(Box<Photo>),
    /// The file could not be read (the name, and what failed).
    Failed(String, String),
    /// The cloud confirmation is open for the photo, with the thing chosen to send.
    Consent(Box<Photo>, Box<CloudBillConsent>, Option<CloudBillChoice>),
    /// The photo is with the cloud provider, which names this model.
    CloudReading(Box<Photo>, String),
    /// The person refused to send the photo; nothing was sent.
    Declined(Box<Photo>),
    /// The very same file was read before; nothing was read now.
    ReadBefore(Box<Photo>, EarlierRead),
    /// The draft is open in the purchase form on top of this screen.
    InForm(Box<Photo>, Box<BillView>),
}

/// The assistant half of the Purchase from bill photo screen.
#[derive(Debug)]
pub(crate) struct AiBill {
    /// The gate, once read.
    gate: Option<Result<AiGate, String>>,
    /// The path being typed.
    path: String,
    /// Where the screen is.
    phase: Phase,
    /// A line for the person about the last action.
    notice: Option<String>,
    /// The one call in flight.
    latest: Latest<Reply>,
    /// The token of the read in flight; Esc cancels it.
    cancel: Option<CancelToken>,
    /// Whether the person cancelled the read in flight.
    cancelled: bool,
    /// Whether an answer waits for the engine's check.
    recheck: bool,
    /// The boxes being typed in on the card.
    texts: Texts,
    /// The value whose Confirm button has the keyboard or the pointer: its box stands out.
    hot: Option<DraftField>,
    /// A draft came up or a value was confirmed: the next Confirm button takes the keyboard.
    arrived: bool,
    /// Whether that button has the keyboard.
    confirm_has_keys: bool,
    /// The form that creates the supplier or an item, on top of the screen, and the row it is for.
    creating: Option<(Option<usize>, CreateOnTop)>,
    /// The photo's width in this window.
    photo_width: f32,
    /// Whether the path field took focus once it could be typed in.
    focused_once: bool,
    /// The photo's texture, once uploaded.
    texture: Option<Texture>,
}

/// The photo's texture (egui's handle has no `Debug`).
#[derive(Clone)]
struct Texture(TextureHandle);

impl std::fmt::Debug for Texture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Texture").field(&self.0.id()).finish()
    }
}

impl Default for AiBill {
    fn default() -> Self {
        Self {
            gate: None,
            path: String::new(),
            phase: Phase::Choose,
            notice: None,
            latest: Latest::default(),
            cancel: None,
            cancelled: false,
            recheck: false,
            texts: Texts::default(),
            hot: None,
            arrived: false,
            confirm_has_keys: false,
            creating: None,
            photo_width: IMAGE_WIDTH,
            focused_once: false,
            texture: None,
        }
    }
}

/// What the screen asked the stack for.
enum Ask {
    /// Nothing.
    Nothing,
    /// Open the purchase form.
    Purchase,
    /// Open AI and privacy.
    Settings,
    /// Read another bill.
    Another,
    /// Read the typed path.
    Read,
    /// Read the same file again, though it was read before.
    ReadAgain,
    /// Choose a file in the system's dialog.
    ChooseFile,
    /// Show the draft an earlier read of the file stored.
    OpenEarlier(EventSeq),
    /// Open this voucher.
    Voucher(VoucherId),
}

impl AiBill {
    /// Whether the gate has been read.
    pub(crate) fn loaded(&self) -> bool {
        self.gate.is_some()
    }

    /// The key bar's name for where the screen is (its hint with no key).
    pub(crate) fn key_bar_name(&self) -> String {
        self.keys()
            .into_iter()
            .find(|hint| hint.keys.is_empty())
            .map_or_default(|hint| hint.label)
    }

    /// The key bar for where the screen is (mock `SCREENS['purchase-bill'].keys`). Esc is the
    /// shell's, except while reading, where it cancels.
    pub(crate) fn keys(&self) -> Vec<KeyHint> {
        if let Some((_, form)) = &self.creating {
            return form.keys(&crate::i18n::current());
        }
        match &self.phase {
            Phase::Choose | Phase::Failed(..) => vec![
                KeyHint::new("", lit("Read a bill")),
                KeyHint::new("Ctrl+O", t("s112.choose_file")),
                KeyHint::new("Enter", lit("Read")),
                KeyHint::new("F9", lit("Type the bill instead")),
            ],
            Phase::Reading(_) | Phase::CloudReading(..) => vec![
                KeyHint::new("", lit("Reading bill")),
                KeyHint::new("Esc", lit("Cancel")),
            ],
            Phase::Consent(..) => vec![
                KeyHint::new("", lit("Send to cloud")),
                KeyHint::new("Up/Down", lit("Choose")),
                KeyHint::new("Enter", lit("Send")),
                KeyHint::new("Esc", lit("Do not send")),
            ],
            Phase::Declined(_) => vec![
                KeyHint::new("", lit("Not sent")),
                KeyHint::new("Ctrl+Alt+O", lit("Read another")),
                KeyHint::new("F9", lit("Type the bill instead")),
            ],
            Phase::ReadBefore(..) => vec![
                KeyHint::new("", t("s112.before.bar")),
                KeyHint::new("Enter", t("s112.before.open_short")),
                KeyHint::new("Ctrl+Alt+O", lit("Choose another file")),
            ],
            Phase::Draft(..) | Phase::InForm(..) => vec![
                KeyHint::new("", lit("Draft purchase")),
                KeyHint::new("Ctrl+A", lit("Accept and post")),
                KeyHint::new("Enter", t("s112.open_form")),
                KeyHint::new("Alt+C", t("s112.create")),
                KeyHint::new("Alt+D", lit("Reject draft")),
            ],
            Phase::Rejected(_) => vec![
                KeyHint::new("", lit("Rejected")),
                KeyHint::new("Ctrl+Alt+O", lit("Read another")),
                KeyHint::new("F9", lit("Type the bill instead")),
            ],
            Phase::Posted(..) => vec![
                KeyHint::new("", lit("Posted")),
                KeyHint::new("Ctrl+Alt+O", lit("Read another")),
            ],
        }
    }

    /// Chooses `ledger` for the draft's line `line`, as the line's ledger list does; the engine
    /// checks the draft again on the next frame.
    pub(crate) fn choose_ledger(&mut self, line: usize, ledger: LedgerId) {
        self.answer(Pick::Ledger(line, ledger));
    }

    /// Confirms a value read from the bill (the Confirm button beside it); the engine checks the
    /// draft again.
    pub(crate) fn confirm_field(&mut self, field: DraftField) {
        if let Phase::Draft(_, view) = &self.phase
            && view.review.contains(&field)
            && !view.edits.confirmed.contains(&field)
        {
            self.answer(Pick::Confirm(field));
        }
    }

    /// Gives the draft one more answer of the person's.
    pub(crate) fn answer(&mut self, pick: Pick) {
        if let Phase::Draft(_, view) = &mut self.phase {
            // The supplier's line is the supplier's ledger, whichever list it was chosen in.
            let pick = match pick {
                Pick::Ledger(line, ledger)
                    if view
                        .draft
                        .lines
                        .get(line)
                        .is_some_and(|l| l.side == DrCr::Cr) =>
                {
                    Pick::Supplier(ledger)
                }
                other => other,
            };
            let confirmed = matches!(pick, Pick::Confirm(_));
            if pick.apply(&mut view.edits) {
                self.recheck = true;
                self.arrived |= confirmed;
            }
        }
    }

    fn start_gate(&mut self, worker: &ApiWorker) {
        self.latest.start(worker, |api: &mut Api| {
            Reply::Gate(
                api.ai_gate(ledgerly_api::AiFeature::BillReading)
                    .map_err(|e| e.to_string()),
            )
        });
    }

    fn start_read(&mut self, worker: &ApiWorker, again: bool) {
        let path = crate::ui::shown_path::typed_path(self.path.trim());
        if path.as_os_str().is_empty() {
            return;
        }
        let file = file_name(&path);
        let cancel = CancelToken::new();
        self.cancel = Some(cancel.clone());
        self.cancelled = false;
        self.phase = Phase::Reading(file);
        self.notice = None;
        self.texture = None;
        self.latest.start(worker, move |api: &mut Api| {
            Reply::Read(read(api, &path, &cancel, again).map_err(|e| e.to_string()))
        });
    }

    /// Sends the photo the confirmation is open for, as `choice`.
    fn start_send(&mut self, worker: &ApiWorker) {
        let Phase::Consent(photo, consent, Some(choice)) = &self.phase else {
            return;
        };
        let (photo, consent, choice) = (photo.clone(), consent.clone(), *choice);
        let cancel = CancelToken::new();
        self.cancel = Some(cancel.clone());
        self.cancelled = false;
        self.notice = None;
        self.phase = Phase::CloudReading(photo.clone(), consent.model.clone());
        self.latest.start(worker, move |api: &mut Api| {
            Reply::Read(send(api, *photo, &consent, choice, &cancel).map_err(|e| e.to_string()))
        });
    }

    /// Records that the person refused to send the photo.
    fn start_decline(&mut self, worker: &ApiWorker) {
        let Phase::Consent(photo, consent, _) = &self.phase else {
            return;
        };
        let consent = consent.clone();
        self.phase = Phase::Declined(photo.clone());
        self.latest.start(worker, move |api: &mut Api| {
            Reply::Declined(api.decline_cloud_bill(&consent).map_err(|e| e.to_string()))
        });
    }

    fn start_check(&mut self, worker: &ApiWorker) {
        let Phase::Draft(_, view) = &self.phase else {
            return;
        };
        let draft = view.draft.clone();
        let edits = view.edits.clone();
        self.recheck = false;
        self.latest.start(worker, move |api: &mut Api| {
            Reply::Checked(check(api, &draft, &edits).map_err(|e| e.to_string()))
        });
    }

    fn start_accept(&mut self, worker: &ApiWorker, view: &BillView) {
        let id = view.id;
        let edits = view.edits.clone();
        self.latest.start_asking(worker, move |api: &mut Api| {
            Reply::Accepted(
                api.accept_ai_draft(id, &edits)
                    .map(|out| match out {
                        Outcome::Value(Accepted::Posted(v)) => {
                            crate::shell::submit::note_changed();
                            Ok(v.number
                                .map_or_else(crate::ui::format::no_number, String::from))
                        }
                        Outcome::Value(Accepted::Blocked { reason, .. }) => Err(reason),
                        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
                    })
                    .map_err(|e| {
                        if matches!(e, ledgerly_api::ApiError::BooksChanged(_)) {
                            // The newest books were read: the screens read them too.
                            crate::shell::submit::note_changed();
                        }
                        e.to_string()
                    }),
            )
        });
    }

    fn start_reject(&mut self, worker: &ApiWorker, id: EventSeq) {
        self.latest.start(worker, move |api: &mut Api| {
            Reply::Rejected(api.reject_ai_draft(id, None).map_err(|e| e.to_string()))
        });
    }

    fn tick(&mut self) {
        let reply = match self.latest.poll() {
            None => return,
            Some(Done::Lost) => {
                self.notice = Some(lit("The company file stopped responding; reopen it."));
                self.phase = Phase::Choose;
                return;
            }
            Some(Done::Ready(reply)) => reply,
        };
        match reply {
            Reply::Gate(gate) => self.gate = Some(gate),
            Reply::Read(done) => self.read_done(done),
            Reply::Checked(result) => {
                if let Phase::Draft(_, view) = &mut self.phase {
                    match result {
                        Ok(checked) => view.checked = checked,
                        Err(reason) => self.notice = Some(reason),
                    }
                }
            }
            Reply::Accepted(result) => {
                if let Phase::Draft(photo, view) = &self.phase {
                    match result {
                        Ok(Ok(number)) => {
                            self.phase = Phase::Posted(photo.clone(), view.clone(), number);
                        }
                        Ok(Err(reason)) | Err(reason) => self.notice = Some(reason),
                    }
                }
            }
            Reply::Rejected(result) => {
                if let Phase::Draft(photo, _) = &self.phase {
                    match result {
                        Ok(()) => self.phase = Phase::Rejected(photo.clone()),
                        Err(reason) => self.notice = Some(reason),
                    }
                }
            }
            Reply::Declined(result) => {
                if let Err(reason) = result {
                    self.notice = Some(reason);
                }
            }
            Reply::Decided(result) => self.back_from_form(result),
        }
    }

    fn read_done(&mut self, done: Result<ReadDone, String>) {
        self.cancel = None;
        if self.cancelled {
            // Esc was pressed while the read ran: the screen is back at the file field.
            self.cancelled = false;
            self.notice = Some(match done {
                Ok(ReadDone::Drafted(..)) => lit(
                    "The read finished before it could stop; the draft waits in the review queue.",
                ),
                Ok(
                    ReadDone::Refused(_)
                    | ReadDone::Failed(..)
                    | ReadDone::FileError(..)
                    | ReadDone::Cancelled
                    | ReadDone::ReadBefore(..)
                    | ReadDone::NeedsConsent(..),
                )
                | Err(_) => lit("Reading cancelled. Nothing was kept."),
            });
            return;
        }
        match done {
            Ok(ReadDone::Drafted(photo, view)) => {
                self.texts = Texts::of(&view.edits);
                self.phase = Phase::Draft(photo, view);
                self.arrived = true;
            }
            Ok(ReadDone::NeedsConsent(photo, consent)) => {
                let choice = consent.default;
                self.phase = Phase::Consent(photo, consent, choice);
            }
            Ok(ReadDone::Refused(gate)) => {
                self.gate = Some(Ok(gate));
                self.phase = Phase::Choose;
            }
            Ok(ReadDone::Failed(file, reason) | ReadDone::FileError(file, reason)) => {
                self.phase = Phase::Failed(file, reason);
            }
            Ok(ReadDone::ReadBefore(photo, earlier)) => {
                self.phase = Phase::ReadBefore(photo, earlier);
            }
            Ok(ReadDone::Cancelled) => {
                self.notice = Some(lit("Reading cancelled. Nothing was kept."));
                self.phase = Phase::Choose;
            }
            Err(reason) => {
                self.notice = Some(reason);
                self.phase = Phase::Choose;
            }
        }
    }

    /// Draws the screen with the assistant and returns what it asked the stack for.
    pub(crate) fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tick();
        if let Some(worker) = ctx.api.as_ref()
            && !self.latest.is_pending()
        {
            if self.gate.is_none() {
                self.start_gate(worker);
            } else if self.recheck {
                self.start_check(worker);
            } else if let Phase::InForm(_, view) = &self.phase {
                // This screen is drawn again, so the form over it was closed.
                let id = view.id;
                self.latest.start(worker, move |api: &mut Api| {
                    Reply::Decided(api.ai_draft_decision(id).map_err(|e| e.to_string()))
                });
            }
        }
        if self.create_ui(ui, ctx) {
            return ScreenAction::Stay;
        }
        let consent_answer = self.consent(ui);
        let mut asked = self.screen_keys(ui);
        let keyed = self.confirm_keys(ui);
        if std::mem::take(&mut self.arrived) {
            answers::focus_next_confirm(ui.ctx());
        }

        crate::ui::page_head::page_head(
            ui,
            &lit(super::purchase_bill::PAGE_TITLE),
            Some(&lit(super::purchase_bill::SUBTITLE)),
            |_| {},
        );
        let mut action = None;
        let mut chose = None;
        let keys_free = !ui.ctx().memory(|m| m.focused().is_some());
        // Two cells of fixed widths, as the plain-words screen lays out its card: the card's
        // head chips would otherwise widen it past the window. In a narrow window the photo
        // gives way to the card.
        self.photo_width = if ui.available_width() < NARROW {
            NARROW_IMAGE_WIDTH
        } else {
            IMAGE_WIDTH
        };
        egui_extras::StripBuilder::new(ui)
            .size(egui_extras::Size::exact(self.photo_width + 36.0))
            .size(egui_extras::Size::exact(COLUMN_GAP))
            .size(egui_extras::Size::remainder())
            .horizontal(|mut strip| {
                strip.cell(|ui| self.image_column(ui));
                strip.empty();
                strip.cell(|ui| {
                    // A bill with rows is longer than the window.
                    egui::ScrollArea::vertical()
                        .id_salt("bill-card")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let (a, act, c) = self.right(ui, &ctx.tr, keys_free);
                            if !matches!(a, Ask::Nothing) {
                                asked = a;
                            }
                            action = act;
                            chose = c;
                        });
                });
            });
        answers::drop_confirm_focus(ui.ctx());
        let hot = answers::take_hot(ui.ctx());
        self.confirm_has_keys = hot.is_some_and(|(_, keys)| keys);
        self.hot = hot.map(|(field, _)| field);
        let action = action.or(keyed);
        match chose {
            Some(Pick::NewSupplier) => self.create_supplier(),
            Some(Pick::NewItem(row)) => self.create_item(row),
            Some(Pick::OpenVoucher(id)) => asked = Ask::Voucher(id),
            Some(pick) => self.answer(pick),
            None => {}
        }
        if let Some(PropAction::Edit) = action {
            return self.open_form(ctx);
        }
        if let Some(action) = action {
            self.act(action, ctx);
        }
        if let Some(worker) = ctx.api.as_ref()
            && !self.latest.is_pending()
        {
            match consent_answer {
                cloud::Answer::Send => self.start_send(worker),
                cloud::Answer::Decline => self.start_decline(worker),
                cloud::Answer::None => {}
            }
        }
        match asked {
            Ask::Nothing => ScreenAction::Stay,
            Ask::ChooseFile => {
                let filters: &[(&str, &[&str])] = &[("PNG, JPEG, PDF", &KINDS)];
                if let Some(path) = crate::ui::dialogs::open_file(&t("s112.choose_title"), filters)
                {
                    self.path = path.display().to_string();
                    self.read_now(ctx, false);
                }
                ScreenAction::Stay
            }
            Ask::Read => {
                self.read_now(ctx, false);
                ScreenAction::Stay
            }
            Ask::ReadAgain => {
                self.read_now(ctx, true);
                ScreenAction::Stay
            }
            Ask::OpenEarlier(id) => {
                self.start_reopen(ctx, id);
                ScreenAction::Stay
            }
            Ask::Voucher(id) => {
                let key = format!("voucher:{}", id.0);
                let target = crate::palette::PaletteTarget::Voucher(key);
                let screen = crate::shell::navigate::open_target(&target, ctx)
                    .map(ScreenAction::Push)
                    .map_err(|e| e.to_string());
                opened(&mut self.notice, screen)
            }
            Ask::Another => {
                self.phase = Phase::Choose;
                self.path.clear();
                self.texture = None;
                self.focused_once = false;
                self.notice = None;
                ScreenAction::Stay
            }
            Ask::Purchase => opened(
                &mut self.notice,
                ai_gate::open_voucher(Action::NewPurchase, ctx),
            ),
            Ask::Settings => opened(&mut self.notice, ai_gate::open_settings(ctx)),
        }
    }

    /// Reads the file at the path, when nothing else is under way.
    fn read_now(&mut self, ctx: &AppCtx, again: bool) {
        if let Some(worker) = ctx.api.as_ref()
            && !self.latest.is_pending()
        {
            self.start_read(worker, again);
        }
    }

    /// Shows the stored draft `id`, whose file is the one just chosen.
    fn start_reopen(&mut self, ctx: &AppCtx, id: EventSeq) {
        let Phase::ReadBefore(photo, _) = &self.phase else {
            return;
        };
        let photo = photo.clone();
        if let Some(worker) = ctx.api.as_ref()
            && !self.latest.is_pending()
        {
            self.latest.start(worker, move |api: &mut Api| {
                Reply::Read(reopen(api, *photo, id).map_err(|e| e.to_string()))
            });
        }
    }

    /// The purchase form filled from the draft, on top of this screen.
    fn open_form(&mut self, ctx: &AppCtx) -> ScreenAction {
        let (Phase::Draft(photo, view), Some(books)) = (&self.phase, ctx.books.as_ref()) else {
            return ScreenAction::Stay;
        };
        let form = crate::screens::item_invoice::ItemInvoiceScreen::from_bill(
            books,
            crate::shell::navigate::today(),
            (view.id, &photo.file),
            &view.draft,
            &view.edits,
        );
        match form {
            Ok(form) => {
                self.phase = Phase::InForm(photo.clone(), view.clone());
                ScreenAction::Push(Box::new(form))
            }
            Err(why) => {
                self.notice = Some(why);
                ScreenAction::Stay
            }
        }
    }

    /// The form was closed: the draft became a voucher there, or still waits here.
    fn back_from_form(&mut self, decision: Result<Option<AiDecision>, String>) {
        let Phase::InForm(photo, view) = &self.phase else {
            return;
        };
        let (photo, view) = (photo.clone(), view.clone());
        self.phase = match decision {
            Ok(Some(AiDecision::Accepted(number))) => {
                let number = number.unwrap_or_else(crate::ui::format::no_number);
                Phase::Posted(photo, view, number)
            }
            Ok(Some(AiDecision::Rejected(_))) => Phase::Rejected(photo),
            Ok(Some(AiDecision::Waiting | AiDecision::NoDecision) | None) => {
                self.recheck = true;
                Phase::Draft(photo, view)
            }
            Err(why) => {
                self.notice = Some(why);
                Phase::Draft(photo, view)
            }
        };
    }

    /// Opens the ledger form with what the bill prints of the supplier.
    fn create_supplier(&mut self) {
        if let Phase::Draft(_, view) = &self.phase {
            let name = view.draft.party_name.as_ref().map_or("", |n| &n.value);
            let gstin = view.draft.supplier_gstin.as_ref().map(|g| g.value.as_str());
            self.creating = Some((None, CreateOnTop::supplier(name.trim(), gstin)));
        }
    }

    /// Opens the stock item form with the name of row `row`.
    fn create_item(&mut self, row: usize) {
        if let Phase::Draft(_, view) = &self.phase
            && let Some(item) = view.draft.items.get(row)
        {
            self.creating = Some((Some(row), CreateOnTop::item(item.name.value.trim())));
        }
    }

    /// Draws the create form while one is open, and puts what it creates in the draft. `true` while
    /// it takes the screen.
    fn create_ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> bool {
        let Some((row, form)) = &mut self.creating else {
            return false;
        };
        let row = *row;
        let answer = form.show(ui, ctx);
        if matches!(answer, OnTop::Open) {
            return true;
        }
        self.creating = None;
        match (answer, row) {
            (OnTop::Ledger(id, _), _) => self.answer(Pick::Supplier(id)),
            (OnTop::Item(id, _), Some(row)) => self.answer(Pick::Item(row, id)),
            (OnTop::Closed(Some(why)), _) => self.notice = Some(why),
            (OnTop::Open | OnTop::Item(..) | OnTop::Godown(..) | OnTop::Closed(None), _) => {}
        }
        ui.ctx().request_repaint();
        true
    }

    /// Ctrl+A and Alt+D while a Confirm button has the keyboard: the card takes its keys only when
    /// nothing has. Enter stays the button's.
    fn confirm_keys(&mut self, ui: &Ui) -> Option<PropAction> {
        let Phase::Draft(_, view) = &self.phase else {
            return None;
        };
        if !self.confirm_has_keys || self.recheck {
            return None;
        }
        let ready = view.checked.verdict.is_ok();
        ui.input_mut(|i| {
            [PropAction::Accept, PropAction::Reject]
                .into_iter()
                .find(|action| {
                    let (modifiers, key) = action.key_press();
                    i.consume_key(modifiers, key)
                })
        })
        .filter(|action| *action != PropAction::Accept || ready)
    }

    /// The cloud confirmation's keys and dialog, while it is open.
    fn consent(&mut self, ui: &Ui) -> cloud::Answer {
        let Phase::Consent(_, consent, choice) = &mut self.phase else {
            return cloud::Answer::None;
        };
        let keyed = cloud::consent_keys(ui, consent, choice);
        let clicked = cloud::consent_dialog(ui, consent, choice);
        match keyed {
            cloud::Answer::None => clicked,
            cloud::Answer::Send | cloud::Answer::Decline => keyed,
        }
    }

    /// F9, Ctrl+Alt+O and Esc while reading; Esc cancels the read here. The cloud confirmation
    /// takes every key of its own.
    fn screen_keys(&mut self, ui: &Ui) -> Ask {
        if matches!(self.phase, Phase::Consent(..)) {
            return Ask::Nothing;
        }
        let reading = matches!(self.phase, Phase::Reading(_) | Phase::CloudReading(..));
        let choosing = matches!(self.phase, Phase::Choose | Phase::Failed(..));
        let drafting = matches!(self.phase, Phase::Draft(..));
        let (f9, another, esc, choose, create, dropped) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::F9),
                i.consume_key(Modifiers::COMMAND | Modifiers::ALT, Key::O),
                reading && i.consume_key(Modifiers::NONE, Key::Escape),
                choosing && i.consume_key(Modifiers::COMMAND, Key::O),
                drafting && i.consume_key(Modifiers::ALT, Key::C),
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect::<Vec<_>>(),
            )
        });
        if create {
            self.create_missing();
        }
        if !reading && let Some(asked) = self.drop_file(&dropped) {
            return asked;
        }
        if choose {
            return Ask::ChooseFile;
        }
        if let Phase::ReadBefore(_, earlier) = &self.phase
            && ui.ctx().memory(|m| m.focused().is_none())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
        {
            return earlier_ask(earlier);
        }
        if esc {
            if let Some(token) = &self.cancel {
                token.cancel();
            }
            self.cancelled = true;
            self.phase = Phase::Choose;
            self.notice = Some(lit("Reading cancelled. Nothing was kept."));
        }
        match (f9, another) {
            (true, _) if !matches!(self.phase, Phase::Draft(..)) => Ask::Purchase,
            (_, true) if !reading => Ask::Another,
            _ => Ask::Nothing,
        }
    }

    /// Alt+C: the supplier when it has no ledger, else the first row with no item.
    fn create_missing(&mut self) {
        let Phase::Draft(_, view) = &self.phase else {
            return;
        };
        let bill = view.bill(true);
        if bill.party().is_none() {
            self.create_supplier();
        } else if let Some(row) = bill.row_without_item().filter(|_| bill.by_items()) {
            self.create_item(row);
        }
    }

    /// A file dropped on the window is read like a chosen one. One bill at a time, and not over a
    /// draft that waits for its answer.
    fn drop_file(&mut self, dropped: &[std::path::PathBuf]) -> Option<Ask> {
        let first = dropped.first()?;
        if dropped.len() > 1 {
            self.notice = Some(t("s112.drop_one"));
            return Some(Ask::Nothing);
        }
        if matches!(self.phase, Phase::Draft(..) | Phase::InForm(..)) {
            self.notice = Some(t("s112.drop_later"));
            return Some(Ask::Nothing);
        }
        self.path = first.display().to_string();
        self.texture = None;
        Some(Ask::Read)
    }

    fn act(&mut self, action: PropAction, ctx: &AppCtx) {
        let Phase::Draft(_, view) = &self.phase else {
            return;
        };
        let view = view.clone();
        let Some(worker) = ctx.api.as_ref() else {
            return;
        };
        if self.latest.is_pending() || self.recheck {
            return;
        }
        match action {
            PropAction::Accept => self.start_accept(worker, &view),
            PropAction::Reject => self.start_reject(worker, view.id),
            // `ui` opens the form itself: it is a screen on top of this one.
            PropAction::Edit => {}
        }
    }

    /// The image column: the photo with a box on each value read, or the empty state.
    fn image_column(&mut self, ui: &mut Ui) {
        let t = tokens(ui);
        let photo = match &self.phase {
            Phase::Draft(photo, _)
            | Phase::InForm(photo, _)
            | Phase::ReadBefore(photo, _)
            | Phase::Posted(photo, ..)
            | Phase::Rejected(photo)
            | Phase::Consent(photo, ..)
            | Phase::CloudReading(photo, _)
            | Phase::Declined(photo) => Some(photo.clone()),
            Phase::Choose | Phase::Reading(_) | Phase::Failed(..) => None,
        };
        Frame::new()
            .fill(t.sunken)
            .corner_radius(RADIUS_M)
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(self.photo_width);
                ui.set_min_height(IMAGE_HEIGHT);
                if let Some(photo) = photo {
                    self.draw_photo(ui, &photo);
                } else {
                    empty_photo(ui, &self.phase);
                }
            });
    }

    /// The photo scaled to the column, with the boxes over it.
    fn draw_photo(&mut self, ui: &mut Ui, photo: &Photo) {
        let t = tokens(ui);
        let texture = self
            .texture
            .get_or_insert_with(|| {
                Texture(ui.ctx().load_texture(
                    format!("bill-{}", photo.file),
                    ColorImage::clone(&photo.image),
                    TextureOptions::LINEAR,
                ))
            })
            .0
            .clone();
        let [w, h] = photo.image.size;
        if w == 0 || h == 0 {
            return;
        }
        let scale = self.photo_width / pixels(w);
        let size = vec2(self.photo_width, pixels(h) * scale);
        let response = ui.add(egui::Image::new((texture.id(), size)));
        let origin = response.rect.min;
        let painter = ui.painter_at(response.rect.expand(4.0));
        for (field, label, [x, y, bw, bh]) in &photo.boxes {
            // The box of the value being confirmed stands out.
            let hot = self.hot == Some(*field);
            let rect = Rect::from_min_size(
                origin + vec2(box_pixels(*x) * scale, box_pixels(*y) * scale),
                vec2(box_pixels(*bw) * scale, box_pixels(*bh) * scale),
            )
            .expand(3.0);
            painter.rect(
                rect,
                2.0,
                t.ai_soft.gamma_multiply(if hot { 0.45 } else { 0.12 }),
                Stroke::new(if hot { 3.0 } else { 1.5 }, t.ai),
                StrokeKind::Outside,
            );
            // A small photo has no room for the names.
            if self.photo_width >= IMAGE_WIDTH {
                painter.text(
                    rect.right_center() + vec2(4.0, 0.0),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(10.0),
                    t.ai_ink,
                );
            }
        }
    }

    /// The right column for where the screen is. Returns what it asked for, the proposal action
    /// and a ledger chosen for a line.
    fn right(
        &mut self,
        ui: &mut Ui,
        tr: &crate::i18n::Tr,
        keys_free: bool,
    ) -> (Ask, Option<PropAction>, Option<Pick>) {
        let mut asked = Ask::Nothing;
        let mut action = None;
        let mut chose = None;
        if let Some(line) = self.notice.clone() {
            note(ui, NoteKind::Warn, &line);
            ui.add_space(8.0);
        }
        let gate = self.gate.clone();
        let phase = self.phase.clone();
        match (&gate, &phase) {
            (None, _) => {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    lines(ui, &bill_loading(), &[0.72, 0.46, 0.6]);
                });
            }
            (Some(Err(reason)), _) => {
                note(ui, NoteKind::Warn, reason);
            }
            (Some(Ok(AiGate::Ready(_))), Phase::Choose) => {
                asked = self.choose_card(ui);
            }
            (Some(Ok(_)), Phase::Reading(_)) => {
                reading_card(ui);
            }
            (Some(Ok(_)), Phase::Failed(file, reason)) => {
                asked = failed_note(ui, file, reason);
            }
            (Some(Ok(_)), Phase::InForm(..)) => {}
            (Some(Ok(_)), Phase::ReadBefore(_, earlier)) => asked = before_note(ui, earlier),
            (Some(Ok(_)), Phase::Draft(photo, view)) => {
                let note = answers::same_bill_note(ui, &view.bill(true), tr);
                (action, chose) = bill_card(
                    ui,
                    photo,
                    view,
                    PropState::Open,
                    keys_free && !self.recheck,
                    &mut self.texts,
                    tr,
                );
                chose = note.or(chose.take());
            }
            (Some(Ok(_)), Phase::Posted(photo, view, number)) => {
                let _ = bill_card(ui, photo, view, PropState::Done, false, &mut self.texts, tr);
                ui.add_space(8.0);
                note(
                    ui,
                    NoteKind::Ok,
                    &format!("{} {number} {}", lit("Purchase"), lit("posted.")),
                );
            }
            (Some(Ok(_)), Phase::Rejected(_)) => {
                asked = rejected_note(ui);
            }
            (Some(Ok(_)), Phase::Consent(photo, ..)) => cloud::waiting_card(ui, &photo.file),
            (Some(Ok(_)), Phase::CloudReading(_, model)) => cloud::cloud_reading_card(ui, model),
            (Some(Ok(_)), Phase::Declined(_)) => match cloud::declined_note(ui) {
                (true, _) => asked = Ask::Another,
                (false, true) => asked = Ask::Purchase,
                (false, false) => {}
            },
            (Some(Ok(refused)), Phase::Choose) => {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if refusal_note(ui, refused, tr) {
                        asked = Ask::Settings;
                    }
                    ui.add_space(12.0);
                    if button(
                        ui,
                        &lit("Type the bill instead"),
                        Some("F9"),
                        ButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        asked = Ask::Purchase;
                    }
                });
            }
        }
        (asked, action, chose)
    }

    /// The card that asks for a file (mock `purchase-bill.choose`).
    fn choose_card(&mut self, ui: &mut Ui) -> Ask {
        let mut asked = Ask::Nothing;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            let colors = tokens(ui);
            ui.label(
                RichText::new(lit("Read a bill"))
                    .font(bold_font(ui, TEXT_H2))
                    .color(colors.text),
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(para_text(&t("s112.choose_text"), TEXT_BODY, colors.text_2))
                    .wrap(),
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(para_text(&t("s112.not_kept"), TEXT_META, colors.text_2)).wrap(),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new(lit("File"))
                    .size(TEXT_META)
                    .color(colors.text_3),
            );
            let response = ui.add(
                TextEdit::singleline(&mut self.path)
                    .id_salt("bill-photo-path")
                    .hint_text("~/Bills/IMG_2041.png")
                    .desired_width(f32::INFINITY),
            );
            if !self.focused_once {
                response.request_focus();
                self.focused_once = true;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                asked = Ask::Read;
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if button(
                    ui,
                    &t("s112.choose_file"),
                    Some("Ctrl+O"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    asked = Ask::ChooseFile;
                }
                if button(ui, &lit("Read"), Some("Enter"), ButtonKind::Primary).clicked() {
                    asked = Ask::Read;
                }
                if button(
                    ui,
                    &lit("Type the bill instead"),
                    Some("F9"),
                    ButtonKind::Secondary,
                )
                .clicked()
                {
                    asked = Ask::Purchase;
                }
            });
        });
        asked
    }
}

/// The accessible name of this screen's skeletons: "Loading Purchase bill" (s28).
fn bill_loading() -> String {
    loading(&lit(crate::screens::purchase_bill::TITLE))
}

/// The loading card (mock `purchase-bill.reading`).
fn reading_card(ui: &mut Ui) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        let t = tokens(ui);
        ui.horizontal(|ui| {
            icon(ui, Icon::Cpu, t.text_2);
            ui.label(
                RichText::new(lit("Reading on this computer"))
                    .font(bold_font(ui, TEXT_BODY))
                    .color(t.text_2),
            );
        });
        ui.add_space(8.0);
        form(ui, &bill_loading(), 8, 2);
        ui.add_space(10.0);
        ui.label(
            RichText::new(lit(
                "Esc cancels. The image never leaves this computer in the local tier.",
            ))
            .size(TEXT_META)
            .color(t.text_3),
        );
    });
}

/// The note for a file that could not be read (mock `purchase-bill.error`). Returns what its
/// buttons asked for.
fn failed_note(ui: &mut Ui, file: &str, reason: &str) -> Ask {
    let mut asked = Ask::Nothing;
    note(
        ui,
        NoteKind::Bad,
        &format!(
            "{} {file}: {reason}\n{}",
            lit("Could not read"),
            lit("Nothing was stored except the file name in the AI log, when the assistant ran.")
        ),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if button(
            ui,
            &lit("Choose another file"),
            Some("Ctrl+Alt+O"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            asked = Ask::Another;
        }
        if button(
            ui,
            &lit("Type the bill instead"),
            Some("F9"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            asked = Ask::Purchase;
        }
    });
    asked
}

/// What opens the draft or the voucher an earlier read became.
fn earlier_ask(earlier: &EarlierRead) -> Ask {
    earlier
        .voucher
        .as_ref()
        .map_or(Ask::OpenEarlier(earlier.draft), |v| Ask::Voucher(v.voucher))
}

/// The note for a file that was read before (mock `purchase-bill.read-before`).
fn before_note(ui: &mut Ui, earlier: &EarlierRead) -> Ask {
    let mut asked = Ask::Nothing;
    let read = crate::i18n::tf(
        "s112.before.read",
        &[
            ("file", &earlier.label),
            ("date", &format::date(earlier.at.date())),
        ],
    );
    let place = match &earlier.voucher {
        Some(v) => crate::i18n::tf("s112.before.voucher", &[("voucher", &v.name)]),
        None => t("s112.before.waits"),
    };
    note(
        ui,
        NoteKind::Warn,
        &format!("{}\n{read} {place}", t("s112.before.title")),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let open = match &earlier.voucher {
            Some(v) => crate::i18n::tf("s112.open_voucher", &[("voucher", &v.name)]),
            None => t("s112.before.open"),
        };
        if button(ui, &open, Some("Enter"), ButtonKind::Primary).clicked() {
            asked = earlier_ask(earlier);
        }
        if button(ui, &t("s112.before.again"), None, ButtonKind::Secondary).clicked() {
            asked = Ask::ReadAgain;
        }
        if button(
            ui,
            &lit("Choose another file"),
            Some("Ctrl+Alt+O"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            asked = Ask::Another;
        }
    });
    asked
}

/// The note after a rejection (mock `purchase-bill.rejected`).
fn rejected_note(ui: &mut Ui) -> Ask {
    let mut asked = Ask::Nothing;
    note(
        ui,
        NoteKind::Info,
        &format!(
            "{}\n{}",
            lit("Draft rejected. Nothing was posted."),
            lit("The rejection is in the AI activity log.")
        ),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if button(
            ui,
            &lit("Read another"),
            Some("Ctrl+Alt+O"),
            ButtonKind::Primary,
        )
        .clicked()
        {
            asked = Ask::Another;
        }
        if button(
            ui,
            &lit("Type the bill instead"),
            Some("F9"),
            ButtonKind::Secondary,
        )
        .clicked()
        {
            asked = Ask::Purchase;
        }
    });
    asked
}

/// The note for a refused gate. Returns whether its AI and privacy button was clicked.
fn refusal_note(ui: &mut Ui, gate: &AiGate, tr: &crate::i18n::Tr) -> bool {
    let line = match gate {
        AiGate::NotChosen => {
            return ai_gate::gate_note_in(
                ui,
                ai_gate::Feature::BillReading,
                &ai_gate::Gate::Unset,
                tr,
            );
        }
        AiGate::Off => {
            return ai_gate::gate_note_in(
                ui,
                ai_gate::Feature::BillReading,
                &ai_gate::Gate::Off,
                tr,
            );
        }
        // The shared sentence for this computer's tier: no reader is installed (the screens of
        // `ai_gate` say the same for every feature).
        AiGate::NotInstalled(_) => {
            return ai_gate::gate_note_in(
                ui,
                ai_gate::Feature::BillReading,
                &ai_gate::Gate::Local,
                tr,
            );
        }
        AiGate::FeatureOff => lit("Bill reading is switched off in AI and privacy."),
        AiGate::NotConfigured(reason) => {
            format!(
                "{} {}.",
                lit("The cloud provider is not set up:"),
                crate::i18n::unstopped(reason)
            )
        }
        AiGate::Ready(_) => return false,
    };
    note(ui, NoteKind::Warn, &line);
    ui.add_space(6.0);
    button(ui, &lit("AI and privacy"), None, ButtonKind::Secondary).clicked()
}

/// Keeps the reason when a screen does not open.
fn opened(notice: &mut Option<String>, result: Result<ScreenAction, String>) -> ScreenAction {
    match result {
        Ok(action) => action,
        Err(why) => {
            *notice = Some(why);
            ScreenAction::Stay
        }
    }
}

/// The source chip's word for where the provider runs.
fn place_word(place: ProviderPlace) -> String {
    match place {
        ProviderPlace::ThisComputer => lit("Local model"),
        ProviderPlace::Cloud => lit("Your cloud provider"),
        ProviderPlace::Test => lit("Test provider"),
    }
}

/// The confidence band (the review queue's rule).
fn band(permille: u16) -> Confidence {
    if permille >= 850 {
        Confidence::High
    } else if permille >= ledgerly_api::AI_CONFIDENCE_THRESHOLD_PERMILLE {
        Confidence::Medium
    } else {
        Confidence::Low
    }
}

/// The proposal card (mock `purchase-bill.ledger-lines`). Returns the action and a ledger the
/// person chose for an open line.
fn bill_card(
    ui: &mut Ui,
    photo: &Photo,
    view: &BillView,
    state: PropState,
    keys: bool,
    texts: &mut Texts,
    tr: &crate::i18n::Tr,
) -> (Option<PropAction>, Option<Pick>) {
    let blocked = view.checked.verdict.as_ref().err().map(String::as_str);
    let why = if blocked.is_some() {
        lit("Fix the red items first.")
    } else {
        t("s112.until_accept")
    };
    let (accept, edit, reject) = (lit("Accept"), t("s112.open_form"), lit("Reject"));
    let mut chose = None;
    let action = Prop::new(&why)
        .state(state)
        .accept(blocked.is_none(), blocked)
        .labels(&accept, &edit, &reject)
        .handles_keys(keys)
        .show(
            ui,
            |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let head = match state {
                        PropState::Open => lit("Draft purchase voucher"),
                        PropState::Done => lit("Accepted"),
                        PropState::Rejected => lit("Rejected"),
                    };
                    ui.label(RichText::new(head).strong());
                    if state == PropState::Open {
                        ui.label(
                            RichText::new(lit("suggested by the bill reader")).size(TEXT_META),
                        );
                    }
                    // The sources on their own row: in one row with the kind they widen the
                    // card past its cell.
                    ui.end_row();
                    ui.label(
                        RichText::new(format!("{}, {}", photo.file, lit("page 1"))).size(TEXT_META),
                    );
                    ui.label(RichText::new(place_word(view.place)).size(TEXT_META));
                    if state == PropState::Open {
                        let _ = conf(ui, band(view.confidence), tr);
                    }
                });
            },
            |ui| chose = bill_body(ui, photo, view, state == PropState::Open, texts, tr),
            |ui| bill_checks(ui, view, tr),
        );
    (action, chose)
}

/// The values read from the bill head, each with where it came from.
fn bill_fields(ui: &mut Ui, photo: &Photo, view: &BillView, open: bool) -> Option<Pick> {
    let c = tokens(ui);
    let draft = &view.draft;
    let mut picked = None;
    let unread = lit("Not read");
    let date = draft
        .date
        .as_ref()
        .map_or_else(|| unread.clone(), |d| format::date(d.value));
    let text = |t: Option<&String>| t.cloned().unwrap_or_else(|| unread.clone());
    let doc = ProvKind::FromBill;
    let fields = [
        (
            "Supplier",
            Some((ProvKind::Ai, DraftField::PartyName)),
            text(draft.party_name.as_ref().map(|p| &p.value)),
        ),
        (
            "Supplier bill no.",
            Some((doc, DraftField::InvoiceNumber)),
            text(draft.invoice_number.as_ref().map(|p| &p.value)),
        ),
        ("Bill date", Some((doc, DraftField::Date)), date),
        ("File", None, photo.file.clone()),
        (
            "Supplier GSTIN",
            // A value not read has no source to show.
            draft
                .supplier_gstin
                .as_ref()
                .map(|_| (doc, DraftField::SupplierGstin)),
            text(draft.supplier_gstin.as_ref().map(|g| &g.value)),
        ),
    ];
    let (columns, width) = answers::columns(ui);
    egui::Grid::new(("bill-fields", view.id.0))
        .num_columns(columns)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            for (n, (label, kind, value)) in fields.into_iter().enumerate() {
                if n > 0 && n.is_multiple_of(columns) {
                    ui.end_row();
                }
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(lit(label)).size(TEXT_META).color(c.text_3));
                        if let Some((kind, f)) = kind {
                            picked = review_tag(ui, view, f, kind, open).or(picked.take());
                        }
                    });
                    ui.label(RichText::new(value).size(TEXT_BODY).color(c.text));
                });
            }
        });
    picked
}

/// The tag beside a value read from the bill: its usual provenance, or, for a value that needs
/// review, "needs review" and a Confirm button until the person confirms it, then "you
/// confirmed". Returns the confirmation when the button was pressed.
fn review_tag(
    ui: &mut Ui,
    view: &BillView,
    field: DraftField,
    usual: ProvKind,
    open: bool,
) -> Option<Pick> {
    if !view.review.contains(&field) {
        let _ = prov(ui, usual);
        return None;
    }
    if view.edits.confirmed.contains(&field) {
        let _ = prov(ui, ProvKind::YouConfirmed);
        return None;
    }
    let _ = prov(ui, ProvKind::NeedsReview);
    if !open {
        return None;
    }
    answers::confirm_button(ui, field, &crate::i18n::current())
}

/// The draft lines; an open line has a ledger list the person chooses from.
fn bill_lines(ui: &mut Ui, view: &BillView, open: bool) -> Option<Pick> {
    let c = tokens(ui);
    let by_items = view.bill(open).by_items();
    let mut chose = None;
    egui::Grid::new(("bill-lines", view.id.0))
        .num_columns(3)
        .spacing([16.0, 6.0])
        .min_col_width(40.0)
        .show(ui, |ui| {
            for head in ["Dr / Cr", "Ledger", "Amount"] {
                ui.label(RichText::new(lit(head)).size(TEXT_META).color(c.text_3));
            }
            ui.end_row();
            for (n, line) in view.checked.lines.iter().enumerate() {
                ui.label(match line.side {
                    DrCr::Dr => "Dr",
                    DrCr::Cr => "Cr",
                });
                ui.vertical(|ui| {
                    if line.open && open && !by_items {
                        chose = ledger_chooser(ui, view, n, line).or(chose.take());
                    } else {
                        ui.horizontal(|ui| {
                            match &line.ledger {
                                Some(name) => ui.label(name),
                                None if line.head => ui.label(&line.read),
                                None if line.side == DrCr::Cr => ui
                                    .label(RichText::new(t("s112.supplier_above")).color(c.text_2)),
                                None if by_items => {
                                    ui.label(RichText::new(t("s112.rows_above")).color(c.text_2))
                                }
                                None => ui.label(
                                    RichText::new(format!(
                                        "{} {}",
                                        lit("No ledger named"),
                                        line.read
                                    ))
                                    .color(c.bad),
                                ),
                            };
                            if !line.open && view.review.contains(&DraftField::LineLedger(n)) {
                                chose = review_tag(
                                    ui,
                                    view,
                                    DraftField::LineLedger(n),
                                    ProvKind::FromBill,
                                    open,
                                )
                                .or(chose.take());
                            }
                        });
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(format::amount(line.amount));
                    chose = review_tag(
                        ui,
                        view,
                        DraftField::LineAmount(n),
                        ProvKind::FromBill,
                        open,
                    )
                    .or(chose.take());
                });
                ui.end_row();
            }
        });
    chose
}

/// The ledger list of an open line, with the words it was read from. Returns the ledger chosen.
fn ledger_chooser(ui: &mut Ui, view: &BillView, n: usize, line: &BillLine) -> Option<Pick> {
    let c = tokens(ui);
    let shown = line
        .ledger
        .clone()
        .unwrap_or_else(|| lit("Choose a ledger"));
    let id = egui::Id::unique(("bill-line", view.id.0, n));
    let accounts = &view.checked.lists.accounts;
    let chose = answers::choose(ui, (id, &line.read), &shown, 220.0, accounts)
        .map(|ledger| Pick::Ledger(n, ledger));
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "{} \"{}\": {}",
                lit("Read"),
                line.read,
                lit("the bill names no ledger for it")
            ))
            .size(TEXT_META)
            .color(c.text_3),
        )
        .wrap(),
    );
    chose
}

/// The card's fields, lines and totals. Returns a ledger chosen for an open line.
fn bill_body(
    ui: &mut Ui,
    photo: &Photo,
    view: &BillView,
    open: bool,
    texts: &mut Texts,
    tr: &crate::i18n::Tr,
) -> Option<Pick> {
    let c = tokens(ui);
    let bill = view.bill(open);
    let mut chose = bill_fields(ui, photo, view, open);
    ui.add_space(10.0);
    chose = answers::questions(ui, &bill, texts, tr).or(chose.take());
    chose = answers::item_rows(ui, &bill, &view.review, tr).or(chose.take());
    ui.add_space(10.0);
    chose = bill_lines(ui, view, open).or(chose.take());
    answers::figures(ui, &bill, tr);
    ui.add_space(10.0);
    ui.add(
        egui::Label::new(para_text(
            &if view.review.is_empty() {
                t("s112.masters_note")
            } else {
                lit("The OCR reader gives no confidence, so nothing it read is kept until you confirm it against the photo. Tab to a Confirm button; Space confirms.")
            },
            TEXT_META,
            c.text_2,
        ))
        .wrap(),
    );
    // The table above has the same totals once the engine made its own.
    if view.checked.bill.figures.is_empty() {
        ui.add_space(6.0);
        chose = totals_box(ui, view, open).or(chose.take());
    }
    // In a company with GST the supplier and the tax ledgers are asked for above.
    let missing = view.draft.create_ledgers.iter();
    for name in missing.filter(|_| !view.checked.lists.gst && bill.party().is_none()) {
        ui.add_space(6.0);
        note(
            ui,
            NoteKind::Warn,
            &format!(
                "{} \"{name}\". {}",
                lit("No ledger named"),
                lit("The assistant does not invent ledgers. Pick one, or create it in Masters.")
            ),
        );
    }
    chose
}

/// An amount as read from the bill, or "Not read".
fn read_amount(ui: &Ui, read: Option<&ledgerly_api::Transcribed<Paise>>) -> RichText {
    let t = tokens(ui);
    read.map_or_else(
        || {
            RichText::new(lit("Not read"))
                .size(TEXT_META)
                .color(t.text_3)
        },
        |p| {
            RichText::new(format::amount(p.value))
                .size(TEXT_BODY)
                .color(t.text)
        },
    )
}

/// The printed total and tax as read, and the engine's total only when the engine made one, side by
/// side.
fn totals_box(ui: &mut Ui, view: &BillView, open: bool) -> Option<Pick> {
    let mut picked = None;
    let c = tokens(ui);
    let draft = &view.draft;
    let printed = [
        (
            lit("Printed total"),
            DraftField::DocumentTotal,
            draft.document_total.as_ref(),
            true,
        ),
        (
            lit("Printed tax"),
            DraftField::DocumentTax,
            draft.document_tax.as_ref(),
            true,
        ),
        (
            t("s112.fig.round_off"),
            DraftField::RoundOff,
            draft.round_off.as_ref(),
            false,
        ),
    ];
    Frame::new()
        .fill(c.surface_2)
        .stroke(Stroke::new(border_width(kind(ui)), c.border))
        .corner_radius(RADIUS_M)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new(("bill-totals", view.id.0))
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for (label, field, read, always) in printed {
                        if read.is_none() && !always {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(TEXT_META).color(c.text_2));
                            if read.is_some() {
                                picked = review_tag(ui, view, field, ProvKind::FromBill, open)
                                    .or(picked.take());
                            }
                        });
                        let value = read_amount(ui, read);
                        ui.label(value);
                        ui.end_row();
                    }
                    ui.horizontal(|ui| {
                        let label = lit("Engine total");
                        ui.label(RichText::new(label).size(TEXT_META).color(c.text_2));
                        let _ = prov(ui, ProvKind::Engine);
                    });
                    ui.label(view.checked.engine_total.map_or_else(
                        || {
                            RichText::new(lit("Shown when the engine makes the voucher"))
                                .size(TEXT_META)
                                .color(c.text_3)
                        },
                        |total| {
                            RichText::new(format::amount(total))
                                .size(TEXT_BODY)
                                .color(c.text)
                                .strong()
                        },
                    ));
                    ui.end_row();
                });
        });
    picked
}

/// The engine's checks under the card.
fn bill_checks(ui: &mut Ui, view: &BillView, tr: &crate::i18n::Tr) {
    let t = tokens(ui);
    let waiting = view
        .review
        .iter()
        .filter(|f| !view.edits.confirmed.contains(f) && !chosen_covers(view, **f))
        .count();
    let mut lines: Vec<(Icon, Color32, String)> = Vec::new();
    if waiting > 0 {
        let words = if waiting == 1 {
            lit("value read from the bill needs review: confirm it against the photo.")
        } else {
            lit("values read from the bill need review: confirm each against the photo.")
        };
        lines.push((Icon::X, t.bad, format!("{waiting} {words}")));
    }
    for (sure, line) in answers::outcome_lines(&view.bill(true), tr) {
        lines.push(if sure {
            (Icon::Check, t.ok, line)
        } else {
            (Icon::Info, t.text_2, line)
        });
    }
    for found in &view.rejected {
        let words = [("text", found.text.as_str()), ("reason", &found.reason)];
        lines.push((Icon::Info, t.text_2, tr.tf("s112.not_used", &words)));
    }
    lines.push(match &view.checked.verdict {
        Ok(()) => (Icon::Check, t.ok, lit("Dr equals Cr (engine).")),
        Err(_) if waiting > 0 => (
            Icon::X,
            t.bad,
            lit("Confirm each value read from the bill."),
        ),
        Err(reason) => (Icon::X, t.bad, sentence_case(reason)),
    });
    if let (Some(date), Some(lock)) = view.checked.dates {
        lines.push(if date > lock {
            (
                Icon::Check,
                t.ok,
                format!("{} {}", format::date(date), lit("is after the lock date.")),
            )
        } else {
            (
                Icon::X,
                t.bad,
                format!(
                    "{} {} {}{}",
                    format::date(date),
                    lit("is on or before the lock date,"),
                    format::date(lock),
                    lit("; the engine refuses it.")
                ),
            )
        });
    }
    for (glyph, color, line) in lines {
        ui.horizontal_wrapped(|ui| {
            icon(ui, glyph, color);
            ui.label(RichText::new(line).size(TEXT_META).color(color));
        });
    }
}

/// Whether `field` is settled by a ledger choice rather than a confirmation: the ledger of a line
/// the person chose one for, or of a line that names none and waits for their choice.
fn chosen_covers(view: &BillView, field: DraftField) -> bool {
    match field {
        // A line that names no ledger is the person's choice, made in its select and checked
        // as "Choose a ledger": it is not a value to confirm (the mock's count leaves it out).
        DraftField::LineLedger(n) => {
            view.edits.line_ledgers.iter().any(|(i, _)| *i == n)
                || (view.edits.bill.party.is_some()
                    && view.draft.lines.get(n).is_some_and(|l| l.side == DrCr::Cr))
                || view.draft.lines.get(n).is_some_and(|l| l.ledger.is_none())
        }
        // A ledger the person chose stands instead of the name read, and a place they gave instead
        // of the one printed.
        DraftField::PartyName => view.edits.bill.party.is_some(),
        DraftField::PlaceOfSupply => view.edits.place_of_supply.is_some(),
        DraftField::Date
        | DraftField::InvoiceNumber
        | DraftField::SupplierGstin
        | DraftField::LineAmount(_)
        | DraftField::DocumentTotal
        | DraftField::DocumentTax
        | DraftField::RoundOff
        | DraftField::Item(_) => false,
    }
}

/// `text` with its first letter upper case, for an engine reason that starts a sentence.
fn sentence_case(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A pixel count as points, for scaling the photo.
#[expect(
    clippy::cast_precision_loss,
    reason = "image sides are far below 2^24, where f32 is exact"
)]
fn pixels(n: usize) -> f32 {
    n as f32
}

/// A box coordinate as points, for scaling the photo.
fn box_pixels(n: u32) -> f32 {
    pixels(usize::try_from(n).unwrap_or(usize::MAX))
}

/// The file name of `path`, as the AI log keeps it.
fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Why this build does not read `bytes`, or `None` for a PNG.
fn not_read(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&PNG_SIGNATURE) {
        None
    } else if bytes.starts_with(b"%PDF") {
        Some(lit(
            "a PDF is not read in this build; save the page as a PNG, or type the bill.",
        ))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(lit(
            "a JPEG photo is not read in this build; save it as a PNG, or type the bill.",
        ))
    } else {
        Some(lit(
            "the file is not a PNG image; this build reads PNG bill photos.",
        ))
    }
}

/// Reads the file at `path` on the worker: the file, the gate's read, and the engine's check.
fn read(
    api: &mut Api,
    path: &std::path::Path,
    cancel: &CancelToken,
    again: bool,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let file = file_name(path);
    let place = match api.ai_gate(ledgerly_api::AiFeature::BillReading)? {
        AiGate::Ready(info) => info.place,
        refused @ (AiGate::NotChosen
        | AiGate::Off
        | AiGate::FeatureOff
        | AiGate::NotInstalled(_)
        | AiGate::NotConfigured(_)) => return Ok(ReadDone::Refused(refused)),
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Ok(ReadDone::FileError(
                file,
                format!("{} {e}", lit("the file could not be opened:")),
            ));
        }
    };
    if let Some(reason) = not_read(&bytes) {
        return Ok(ReadDone::FileError(file, reason));
    }
    let image = match decode_png(&bytes) {
        Ok(image) => image,
        Err(reason) => return Ok(ReadDone::FileError(file, reason)),
    };
    let photo = Photo {
        file,
        image: Arc::new(image),
        boxes: Vec::new(),
    };
    let read = if again {
        api.read_bill_again(&bytes, &photo.file, cancel)?
    } else {
        api.read_bill_photo(&bytes, &photo.file, cancel)?
    };
    drafted(api, photo, read, place)
}

/// Sends the photo `consent` was shown for to the cloud provider as `choice`, on the worker.
fn send(
    api: &mut Api,
    photo: Photo,
    consent: &CloudBillConsent,
    choice: CloudBillChoice,
    cancel: &CancelToken,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let read = api.send_bill_to_cloud(consent, choice, cancel)?;
    drafted(api, photo, read, ProviderPlace::Cloud)
}

/// What a read gave, with the engine's check of a draft.
fn drafted(
    api: &mut Api,
    photo: Photo,
    read: BillRead,
    place: ProviderPlace,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let file = photo.file.clone();
    let (id, proposal, rejected) = match read {
        BillRead::Drafted {
            id,
            proposal,
            rejected,
        } => (id, proposal, rejected),
        BillRead::Refused(gate) => return Ok(ReadDone::Refused(gate)),
        BillRead::Failed(reason) => return Ok(ReadDone::Failed(file, reason)),
        BillRead::Cancelled => return Ok(ReadDone::Cancelled),
        BillRead::ReadBefore(earlier) => return Ok(ReadDone::ReadBefore(Box::new(photo), earlier)),
        BillRead::NeedsConsent(consent) => {
            return Ok(ReadDone::NeedsConsent(Box::new(photo), consent));
        }
    };
    let draft = match proposal {
        Proposal::VoucherDraft(d) => d,
        Proposal::MatchSuggestion(_)
        | Proposal::ReportQuery(_)
        | Proposal::MappingSuggestion(_)
        | Proposal::ReconExplanation(_) => {
            return Ok(ReadDone::Failed(
                file,
                lit("the assistant did not draft a voucher"),
            ));
        }
    };
    show_draft(api, photo, (id, draft, rejected), place)
}

/// The draft an earlier read of the same file stored, on the photo just opened.
fn reopen(api: &mut Api, photo: Photo, id: EventSeq) -> Result<ReadDone, ledgerly_api::ApiError> {
    let place = match api.ai_gate(ledgerly_api::AiFeature::BillReading)? {
        AiGate::Ready(info) => info.place,
        refused @ (AiGate::NotChosen
        | AiGate::Off
        | AiGate::FeatureOff
        | AiGate::NotInstalled(_)
        | AiGate::NotConfigured(_)) => return Ok(ReadDone::Refused(refused)),
    };
    match api.ai_draft(id)?.proposal {
        Proposal::VoucherDraft(draft) => show_draft(api, photo, (id, draft, Vec::new()), place),
        Proposal::MatchSuggestion(_)
        | Proposal::ReportQuery(_)
        | Proposal::MappingSuggestion(_)
        | Proposal::ReconExplanation(_) => Ok(ReadDone::Failed(
            photo.file,
            lit("the assistant did not draft a voucher"),
        )),
    }
}

/// The draft with the engine's first check of it.
fn show_draft(
    api: &mut Api,
    photo: Photo,
    (id, draft, rejected): (EventSeq, Box<VoucherDraft>, Vec<RejectedField>),
    place: ProviderPlace,
) -> Result<ReadDone, ledgerly_api::ApiError> {
    let edits = DraftEdits::default();
    let checked = check(api, &draft, &edits)?;
    let photo = Photo {
        boxes: boxes_of(&draft),
        ..photo
    };
    let view = BillView {
        id,
        review: needs_review(&draft),
        rejected,
        edits,
        confidence: lowest_confidence(&draft),
        draft,
        place,
        checked,
    };
    Ok(ReadDone::Drafted(Box::new(photo), Box::new(view)))
}

/// The PNG decoded for the screen, or why it could not be.
fn decode_png(bytes: &[u8]) -> Result<ColorImage, String> {
    match image::load_from_memory_with_format(bytes, image::ImageFormat::Png) {
        Ok(decoded) => {
            let rgba = decoded.to_rgba8();
            let size = [
                usize::try_from(rgba.width()).unwrap_or(0),
                usize::try_from(rgba.height()).unwrap_or(0),
            ];
            Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
        }
        Err(e) => Err(format!("{} {e}", lit("the PNG could not be decoded:"))),
    }
}

/// The engine's check of the draft with the person's answers, and the lines as the card shows
/// them.
fn check(
    api: &Api,
    draft: &VoucherDraft,
    edits: &DraftEdits,
) -> Result<Checked, ledgerly_api::ApiError> {
    let bill = api.check_bill(draft, edits)?;
    let books = match api.books()? {
        Outcome::Value(books) => Some(books),
        Outcome::Unsupported(_) => None,
    };
    let lists = books.as_ref().map(Lists::of).unwrap_or_default();
    let name_of = |id: LedgerId| {
        let ledgers = &books.as_ref()?.masters.ledgers;
        ledgers.get(&id).map(|l| l.name.clone())
    };
    let lines = draft
        .lines
        .iter()
        .enumerate()
        .map(|(n, l)| {
            let mut answers = edits.line_ledgers.iter().rev();
            let picked = answers.find(|(i, _)| *i == n).map(|(_, id)| *id);
            let supplier = l.side == DrCr::Cr;
            // The engine makes the tax lines of a company with GST from its tax ledgers.
            let head = lists.gst
                && books
                    .as_ref()
                    .is_some_and(|b| printed_head(l, &b.masters).is_some());
            BillLine {
                side: l.side,
                ledger: edits
                    .bill
                    .party
                    .filter(|_| supplier)
                    .or(picked)
                    .or(l.ledger)
                    .and_then(name_of),
                read: l.ledger_name.value.clone(),
                amount: l.amount.value,
                open: l.ledger.is_none() && !supplier && !head,
                head,
            }
        })
        .collect();
    let bill_date = edits.date.or(draft.date.as_ref().map(|d| d.value));
    let (engine_total, verdict, blocked_on, date) = match &bill.outcome {
        Outcome::Value(DraftCheck::Ok(voucher)) => {
            // The value of the bill: what the supplier is owed, before any tax deducted.
            let owed = voucher
                .ledger_lines
                .iter()
                .find(|l| Some(l.ledger) == voucher.party && l.amount.side == DrCr::Cr)
                .map(|l| l.amount.amount);
            let total = bill.engine.map(|e| e.total).or(owed);
            (total, Ok(()), None, Some(voucher.date))
        }
        Outcome::Value(DraftCheck::Blocked { field, reason }) => (
            bill.engine.map(|e| e.total),
            Err(reason.clone()),
            Some(field.clone()),
            bill_date,
        ),
        Outcome::Unsupported(u) => (None, Err(unsupported_text(u)), None, bill_date),
    };
    Ok(Checked {
        lines,
        engine_total,
        verdict,
        blocked_on,
        bill,
        lists,
        dates: (date, api.lock_date()),
    })
}

/// The reader's lowest confidence over the draft's amounts and ledger names, per mille.
fn lowest_confidence(draft: &VoucherDraft) -> u16 {
    draft
        .lines
        .iter()
        .map(|l| {
            l.amount
                .confidence_permille
                .min(l.ledger_name.confidence_permille)
        })
        .min()
        .unwrap_or(0)
}

/// The value, a label and a box for each value the draft read from the photo, once per box. An
/// image read by a cloud provider comes with no boxes.
fn boxes_of(draft: &VoucherDraft) -> Vec<(DraftField, String, [u32; 4])> {
    let on_photo = |s: &SourceRef| match s {
        SourceRef::Document { bbox, .. } => Some(*bbox).filter(|[_, _, w, h]| *w > 0 && *h > 0),
        SourceRef::Typed { .. } | SourceRef::StatementLine { .. } | SourceRef::Edited => None,
    };
    let mut boxes: Vec<(DraftField, String, [u32; 4])> = Vec::new();
    let mut add = |field: DraftField, label: String, source: &SourceRef| {
        if let Some(bbox) = on_photo(source)
            && !boxes.iter().any(|(_, _, b)| *b == bbox)
        {
            boxes.push((field, label, bbox));
        }
    };
    if let Some(p) = &draft.party_name {
        add(DraftField::PartyName, lit("Supplier"), &p.source);
    }
    if let Some(p) = &draft.supplier_gstin {
        add(DraftField::SupplierGstin, "GSTIN".to_owned(), &p.source);
    }
    if let Some(p) = &draft.invoice_number {
        add(DraftField::InvoiceNumber, lit("Bill no."), &p.source);
    }
    if let Some(p) = &draft.date {
        add(DraftField::Date, lit("Date"), &p.source);
    }
    if let Some(p) = &draft.place_of_supply {
        add(DraftField::PlaceOfSupply, t("s112.place"), &p.source);
    }
    for (n, row) in draft.items.iter().enumerate() {
        let number = n.saturating_add(1).to_string();
        let label = crate::i18n::tf("s112.row_box", &[("row", &number)]);
        // One box round the row, from its name to its amount.
        let whole = match (on_photo(&row.name.source), &row.amount) {
            (Some([x, y, w, h]), Some(amount)) => {
                on_photo(&amount.source).map(|[ax, ay, aw, ah]| {
                    let (left, top) = (x.min(ax), y.min(ay));
                    let right = x.saturating_add(w).max(ax.saturating_add(aw));
                    let foot = y.saturating_add(h).max(ay.saturating_add(ah));
                    [
                        left,
                        top,
                        right.saturating_sub(left),
                        foot.saturating_sub(top),
                    ]
                })
            }
            (name, _) => name,
        };
        if let Some(bbox) = whole {
            boxes.push((DraftField::Item(n), label, bbox));
        }
    }
    let mut add = |field: DraftField, label: String, source: &SourceRef| {
        if let Some(bbox) = on_photo(source)
            && !boxes.iter().any(|(_, _, b)| *b == bbox)
        {
            boxes.push((field, label, bbox));
        }
    };
    if let Some(p) = &draft.document_total {
        add(DraftField::DocumentTotal, lit("Total"), &p.source);
    }
    if let Some(p) = &draft.document_tax {
        add(DraftField::DocumentTax, t("s112.fig.tax"), &p.source);
    }
    if let Some(p) = &draft.round_off {
        add(DraftField::RoundOff, t("s112.fig.round_off"), &p.source);
    }
    for (n, line) in draft.lines.iter().enumerate() {
        let label = line.ledger_name.value.clone();
        add(DraftField::LineAmount(n), label, &line.amount.source);
    }
    boxes
}

/// The image column before a photo is read: what the column will show, or what is happening.
fn empty_photo(ui: &mut Ui, phase: &Phase) {
    let t = tokens(ui);
    let (glyph, title, line) = match phase {
        Phase::Reading(file) => (Icon::Cpu, file.clone(), lit("Reading on this computer.")),
        Phase::Failed(file, _) => (
            Icon::File,
            file.clone(),
            lit("Nothing was read from this file."),
        ),
        Phase::Choose
        | Phase::Draft(..)
        | Phase::Posted(..)
        | Phase::Rejected(_)
        | Phase::Consent(..)
        | Phase::CloudReading(..)
        | Phase::ReadBefore(..)
        | Phase::InForm(..)
        | Phase::Declined(_) => (
            Icon::Camera,
            lit("No bill chosen"),
            lit("The photo shows here with a box on each value read from it."),
        ),
    };
    ui.vertical_centered(|ui| {
        ui.add_space(180.0);
        icon_sized(ui, glyph, t.text_3, 36.0);
        ui.add_space(10.0);
        ui.label(
            RichText::new(title)
                .font(bold_font(ui, TEXT_H2))
                .color(t.text),
        );
        ui.add_space(4.0);
        ui.add(egui::Label::new(para_text(&line, TEXT_BODY, t.text_2)).wrap());
    });
}

/// The name of a field of the draft, as the screens call it.
pub(crate) fn field_name(field: DraftField, tr: &crate::i18n::Tr) -> String {
    let row = |key: &str, n: usize| tr.tf(key, &[("row", &n.saturating_add(1).to_string())]);
    match field {
        DraftField::Date => tr.t("s112.field.date"),
        DraftField::PartyName => tr.t("s112.field.party"),
        DraftField::InvoiceNumber => tr.t("s112.field.number"),
        DraftField::SupplierGstin => tr.t("s112.field.gstin"),
        DraftField::LineLedger(_) | DraftField::LineAmount(_) => tr.t("s112.field.amounts"),
        DraftField::DocumentTotal => tr.t("s112.field.total"),
        DraftField::DocumentTax => tr.t("s112.field.tax"),
        DraftField::PlaceOfSupply => tr.t("s112.field.place"),
        DraftField::RoundOff => tr.t("s112.field.round_off"),
        DraftField::Item(n) => row("s112.field.item", n),
    }
}
