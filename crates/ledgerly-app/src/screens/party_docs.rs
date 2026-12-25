//! Statements of account, payment reminders and balance confirmations for customers and
//! suppliers, as PDFs in a folder (round s110). The letters, their figures and the reasons a party
//! gets none are the engine's ([`ledgerly_api::Api::write_party_docs`]); this screen picks the
//! letter, its dates, the parties, the folder and the company's wording.
//!
//! It opens from the bills receivable and payable (the parties the report lists are marked), from
//! a customer's or supplier's vouchers (that party is marked) and from the palette (none is).
//! The whole run is one job of the API worker, so the books cannot change between two letters;
//! it is stopped with Esc, or by leaving the screen, and the PDFs already written stay. Nothing
//! is sent.
//!
//! The keys are this project's own: 1, 2, 3 pick the letter, J and K move, Space marks, Alt+W
//! opens the wording, Ctrl+A makes the PDFs.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::{Key, Modifiers, RichText, Sense, Ui, vec2};
use ledgerly_api::{
    Api, PartyDocKind, PartyDocParty, PartyDocRequest, PartyDocSkip, PartyDocWording, PartyDocsRun,
    PartyDocsStop, PartySide,
};
use ledgerly_core::{CancelToken, Date, LedgerId, Outcome, Period};

use crate::i18n::{Tr, t, tf};
use crate::screen::KeyHint;
use crate::screens::report_view::parse_period_date;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::shown_path::{shown_path, typed_path};
use crate::ui::table::{self, CellPlace, RowState, T_ROW_HEIGHT};
use crate::ui::{a11y, bold_font, para, tokens};
use crate::worker::ApiWorker;
use crate::{AppCtx, Screen, ScreenAction};

/// The height of the party list, in points; it scrolls inside.
const LIST_HEIGHT: f32 = 300.0;
/// The width of a date field, in points.
const DATE_WIDTH: f32 = 130.0;

/// What the screen reads from the engine when it opens and after a change.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Loaded {
    parties: Vec<PartyDocParty>,
    /// The wording in force of each letter, in the order of [`PartyDocKind::ALL`].
    wordings: Vec<PartyDocWording>,
}

/// The run the worker is on.
#[derive(Debug)]
struct Running {
    cancel: CancelToken,
    done: Arc<AtomicUsize>,
    total: usize,
}

/// Which text of the wording is typed in, and what the last save said.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Draft {
    /// The words in force when the card opened.
    opened: PartyDocWording,
    wording: PartyDocWording,
    error: Option<String>,
}

/// A change of the wording that was asked for.
#[derive(Debug)]
enum WordingChange {
    /// The company's own words.
    Own(PartyDocWording),
    /// Back to the built-in words.
    Standard,
}

/// The screen.
#[derive(Debug)]
pub struct PartyDocsScreen {
    kind: PartyDocKind,
    from: String,
    to: String,
    as_on: String,
    folder: String,
    find: String,
    marked: BTreeSet<LedgerId>,
    cursor: usize,
    feed: Option<Result<Loaded, String>>,
    call: Latest<Result<Loaded, String>>,
    draft: Option<Draft>,
    save: Latest<Result<(), String>>,
    running: Option<Running>,
    run: Latest<Result<PartyDocsRun, String>>,
    result: Option<PartyDocsRun>,
    error: Option<String>,
    run_wanted: bool,
    save_wanted: Option<WordingChange>,
}

/// A date as the fields hold it: day, month, year.
fn typed(d: Date) -> String {
    format!("{:02}-{:02}-{:04}", d.day(), u8::from(d.month()), d.year())
}

/// The Documents folder under the home folder, or the home folder itself when there is none.
fn default_folder() -> String {
    let home = typed_path("~");
    let documents = home.join("Documents");
    shown_path(if documents.is_dir() {
        &documents
    } else {
        &home
    })
}

fn load(api: &mut Api) -> Result<Loaded, String> {
    let parties = match api.party_doc_parties() {
        Ok(Outcome::Value(parties)) => parties,
        Ok(Outcome::Unsupported(u)) => return Err(unsupported_text(&u)),
        Err(e) => return Err(e.to_string()),
    };
    let wordings = PartyDocKind::ALL
        .iter()
        .map(|kind| api.party_doc_wording(*kind).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    Ok(Loaded { parties, wordings })
}

/// The name of a letter on its tab.
fn kind_name(kind: PartyDocKind) -> String {
    t(match kind {
        PartyDocKind::Statement => "s110.docs.statement",
        PartyDocKind::Reminder => "s110.docs.reminder",
        PartyDocKind::Confirmation => "s110.docs.confirmation",
    })
}

/// Why a party got no letter, in the app's language; a report's own refusal is in its words.
fn skip_text(why: &PartyDocSkip) -> String {
    t(match why {
        PartyDocSkip::NotAParty => "s110.docs.skip.not_a_party",
        PartyDocSkip::Supplier => "s110.docs.skip.supplier",
        PartyDocSkip::NoEntries => "s110.docs.skip.no_entries",
        PartyDocSkip::NilBalance => "s110.docs.skip.nil",
        PartyDocSkip::NotBillWise => "s110.docs.skip.not_bill_wise",
        PartyDocSkip::NothingOverdue => "s110.docs.skip.nothing_overdue",
        PartyDocSkip::OwesNothing => "s110.docs.skip.owes_nothing",
        PartyDocSkip::Refused(reason) => {
            return tf("s110.docs.skip.refused", &[("reason", reason)]);
        }
    })
}

impl PartyDocsScreen {
    /// The screen on `kind`, with `period` for a statement, `as_on` for the other two and
    /// `marked` chosen.
    #[must_use]
    pub fn new(
        kind: PartyDocKind,
        period: Period,
        as_on: Date,
        marked: impl IntoIterator<Item = LedgerId>,
    ) -> Self {
        Self {
            kind,
            from: typed(period.from()),
            to: typed(period.to()),
            as_on: typed(as_on),
            folder: default_folder(),
            find: String::new(),
            marked: marked.into_iter().collect(),
            cursor: 0,
            feed: None,
            call: Latest::default(),
            draft: None,
            save: Latest::default(),
            running: None,
            run: Latest::default(),
            result: None,
            error: None,
            run_wanted: false,
            save_wanted: None,
        }
    }

    /// The letter chosen.
    #[must_use]
    pub fn kind(&self) -> PartyDocKind {
        self.kind
    }

    /// Chooses the letter; nothing changes while a run is on.
    pub fn set_kind(&mut self, kind: PartyDocKind) {
        if self.running.is_none() && kind != self.kind {
            self.kind = kind;
            self.cursor = 0;
            self.draft = None;
            self.result = None;
            self.error = None;
        }
    }

    /// The folder field, as typed.
    pub fn set_folder(&mut self, folder: &str) {
        folder.clone_into(&mut self.folder);
    }

    /// The parties of the list (the ones a letter of this kind can go to whose name has the text
    /// of the Find field).
    fn listed(&self) -> Vec<PartyDocParty> {
        let find = self.find.trim().to_lowercase();
        self.offered()
            .filter(|p| find.is_empty() || p.name.to_lowercase().contains(&find))
            .cloned()
            .collect()
    }

    /// The parties a letter of this kind can go to: a reminder goes to customers only.
    fn offered(&self) -> impl Iterator<Item = &PartyDocParty> {
        self.feed
            .iter()
            .flatten()
            .flat_map(|loaded| &loaded.parties)
            .filter(|p| self.kind != PartyDocKind::Reminder || p.side == PartySide::Customer)
    }

    /// The marked parties a letter of this kind can go to, by name. One the Find field hides
    /// counts: what is marked is what is made.
    #[must_use]
    pub fn chosen(&self) -> Vec<LedgerId> {
        self.offered()
            .filter(|p| self.marked.contains(&p.ledger))
            .map(|p| p.ledger)
            .collect()
    }

    /// Whether the parties have been read.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self.feed, Some(Ok(_)))
    }

    /// Whether a run is on.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running.is_some() || self.run_wanted
    }

    /// What the last run did.
    #[must_use]
    pub fn result(&self) -> Option<&PartyDocsRun> {
        self.result.as_ref()
    }

    /// Why the last run did not start.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Marks every party of `side`, or with `None` clears every mark.
    pub fn mark_all(&mut self, side: Option<PartySide>) {
        if self.running.is_some() {
            return;
        }
        match side {
            None => self.marked.clear(),
            Some(side) => {
                let more: Vec<LedgerId> = self
                    .offered()
                    .filter(|p| p.side == side)
                    .map(|p| p.ledger)
                    .collect();
                self.marked.extend(more);
            }
        }
    }

    fn toggle(&mut self, ledger: LedgerId) {
        if self.running.is_none() && !self.marked.remove(&ledger) {
            self.marked.insert(ledger);
        }
    }

    /// Ctrl+A: makes the PDFs on the next frame.
    pub fn start(&mut self) {
        if !self.is_running() {
            self.run_wanted = true;
        }
    }

    /// Esc on a run: no more letters after the one being made.
    pub fn cancel(&self) {
        if let Some(running) = &self.running {
            running.cancel.cancel();
        }
    }

    fn request(&self) -> Result<PartyDocRequest, String> {
        let date = |text: &str| parse_period_date(text).map_err(|e| e.to_string());
        Ok(match self.kind {
            PartyDocKind::Statement => {
                let period = Period::new(date(&self.from)?, date(&self.to)?)
                    .map_err(|_| t("s110.docs.err.period"))?;
                PartyDocRequest::Statement(period)
            }
            PartyDocKind::Reminder => PartyDocRequest::Reminder(date(&self.as_on)?),
            PartyDocKind::Confirmation => PartyDocRequest::Confirmation(date(&self.as_on)?),
        })
    }

    /// Checks what is typed and gives the run to the worker.
    fn begin(&mut self, worker: Option<&ApiWorker>) -> Result<(), String> {
        let worker = worker.ok_or_else(|| t("s110.docs.err.no_company"))?;
        let request = self.request()?;
        let parties = self.chosen();
        if parties.is_empty() {
            return Err(t("s110.docs.err.none"));
        }
        if self.folder.trim().is_empty() {
            return Err(t("s110.docs.err.folder"));
        }
        let folder: PathBuf = typed_path(self.folder.trim());
        let running = Running {
            cancel: CancelToken::new(),
            done: Arc::new(AtomicUsize::new(0)),
            total: parties.len(),
        };
        let (cancel, done) = (running.cancel.clone(), Arc::clone(&running.done));
        self.run.start(worker, move |api| {
            let mut progress = |n: usize, _total: usize| done.store(n, Ordering::Relaxed);
            match api.write_party_docs(&parties, &request, &folder, &cancel, &mut progress) {
                Ok(Outcome::Value(run)) => Ok(run),
                Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
                Err(e) => Err(e.to_string()),
            }
        });
        self.running = Some(running);
        Ok(())
    }

    fn tick(&mut self, worker: Option<&ApiWorker>) {
        if std::mem::take(&mut self.run_wanted) {
            self.result = None;
            self.error = self.begin(worker).err();
        }
        match self.run.poll() {
            Some(Done::Ready(answer)) => {
                self.running = None;
                match answer {
                    Ok(run) => self.result = Some(run),
                    Err(e) => self.error = Some(e),
                }
            }
            Some(Done::Lost) => {
                self.running = None;
                self.error = Some(t("s110.docs.err.lost"));
            }
            None => {}
        }
        self.tick_wording(worker);
        if let Some(worker) = worker
            && !self.call.is_pending()
            && !self.is_running()
            && (self.feed.is_none() || self.call.is_stale())
        {
            self.call.start(worker, load);
        }
        match self.call.poll() {
            Some(Done::Ready(answer)) => self.feed = Some(answer),
            Some(Done::Lost) => self.feed = Some(Err(t("s110.docs.err.lost"))),
            None => {}
        }
    }

    /// Stores a wording that was asked for, and closes its card once it is stored.
    fn tick_wording(&mut self, worker: Option<&ApiWorker>) {
        if let Some(change) = self.save_wanted.take()
            && let Some(worker) = worker
            && let Some(opened) = self.draft.as_ref().map(|d| d.opened.clone())
        {
            let kind = self.kind;
            self.save.start(worker, move |api| {
                let own = match &change {
                    WordingChange::Own(wording) => Some(wording),
                    WordingChange::Standard => None,
                };
                let saved = save_opened(
                    api,
                    "s110.docs.title",
                    &opened,
                    |api| api.party_doc_wording(kind),
                    |api| api.set_party_doc_wording(kind, own),
                )?;
                match saved {
                    Outcome::Value(()) => Ok(()),
                    Outcome::Unsupported(u) => Err(unsupported_text(&u)),
                }
            });
        }
        let failed = match self.save.poll() {
            Some(Done::Ready(Ok(()))) => {
                crate::shell::submit::note_changed();
                self.draft = None;
                None
            }
            Some(Done::Ready(Err(e))) => Some(e),
            Some(Done::Lost) => Some(t("s110.docs.err.lost")),
            None => None,
        };
        if let (Some(error), Some(draft)) = (failed, &mut self.draft) {
            draft.error = Some(error);
        }
    }

    /// The open wording, to type in.
    pub fn wording_mut(&mut self) -> Option<&mut PartyDocWording> {
        self.draft.as_mut().map(|d| &mut d.wording)
    }

    /// Why the open wording was not stored, when it was not.
    #[must_use]
    pub fn wording_error(&self) -> Option<&str> {
        self.draft.as_ref()?.error.as_deref()
    }

    /// Whether a wording is being stored.
    #[must_use]
    pub fn is_storing(&self) -> bool {
        self.save.is_pending() || self.save_wanted.is_some()
    }

    /// Alt+W: opens the wording of this letter, or closes it without storing.
    pub fn toggle_wording(&mut self) {
        if self.draft.take().is_some() || self.running.is_some() {
            return;
        }
        let at = PartyDocKind::ALL.iter().position(|k| *k == self.kind);
        let current = self
            .feed
            .iter()
            .flatten()
            .find_map(|l| at.and_then(|n| l.wordings.get(n)));
        self.draft = current.map(|w| Draft {
            opened: w.clone(),
            wording: w.clone(),
            error: None,
        });
    }

    /// The keys, taken before the fields read them; the plain ones only while no field is typed
    /// in.
    fn read_keys(&mut self, ui: &Ui) -> ScreenAction {
        let ctx = ui.ctx();
        let typing = ctx.egui_wants_keyboard_input();
        if self.is_running() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.cancel();
            }
            return ScreenAction::Stay;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::W)) {
            self.toggle_wording();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            if let Some(draft) = &self.draft {
                self.save_wanted = Some(WordingChange::Own(draft.wording.clone()));
            } else {
                self.start();
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.draft.take().is_some() {
                return ScreenAction::Stay;
            }
            return ScreenAction::Pop;
        }
        if typing {
            return ScreenAction::Stay;
        }
        for (key, kind) in [Key::Num1, Key::Num2, Key::Num3]
            .into_iter()
            .zip(PartyDocKind::ALL)
        {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                self.set_kind(kind);
            }
        }
        self.read_list_keys(ui);
        ScreenAction::Stay
    }

    fn read_list_keys(&mut self, ui: &Ui) {
        let (down, up, mark) = ui.ctx().input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Space),
            )
        });
        let listed = self.listed();
        if down {
            self.cursor = self
                .cursor
                .saturating_add(1)
                .min(listed.len().saturating_sub(1));
        }
        if up {
            self.cursor = self.cursor.saturating_sub(1);
        }
        if mark && let Some(party) = listed.get(self.cursor) {
            self.toggle(party.ledger);
        }
    }

    /// The dates and the folder.
    fn draw_fields(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
            match self.kind {
                PartyDocKind::Statement => {
                    field(ui, &t("s110.docs.from"), &mut self.from, DATE_WIDTH);
                    field(ui, &t("s110.docs.to"), &mut self.to, DATE_WIDTH);
                }
                PartyDocKind::Reminder | PartyDocKind::Confirmation => {
                    field(ui, &t("s110.docs.as_on"), &mut self.as_on, DATE_WIDTH);
                }
            }
            field(ui, &t("s110.docs.folder"), &mut self.folder, 320.0);
            if button(ui, &t("s110.docs.browse"), None, ButtonKind::Secondary).clicked()
                && let Some(folder) = crate::ui::dialogs::pick_folder(&t("s110.docs.folder"))
            {
                self.folder = shown_path(&folder);
            }
        });
    }

    /// The party list with its Find field and the buttons that mark many.
    fn draw_parties(&mut self, ui: &mut Ui) {
        let tk = tokens(ui);
        let listed = self.listed();
        let chosen = self.chosen().len();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
            field(ui, &t("s110.docs.find"), &mut self.find, 200.0);
            let secondary = ButtonKind::Secondary;
            if button(ui, &t("s110.docs.all_customers"), None, secondary).clicked() {
                self.mark_all(Some(PartySide::Customer));
            }
            if self.kind != PartyDocKind::Reminder
                && button(ui, &t("s110.docs.all_suppliers"), None, secondary).clicked()
            {
                self.mark_all(Some(PartySide::Supplier));
            }
            if button(ui, &t("s110.docs.none"), None, secondary).clicked() {
                self.mark_all(None);
            }
            let count = tf("s110.docs.chosen", &[("count", &chosen.to_string())]);
            ui.label(RichText::new(count).size(TEXT_META).color(tk.text_2));
        });
        ui.add_space(6.0);
        if listed.is_empty() {
            para(ui, &t("s110.docs.no_parties"), TEXT_BODY, tk.text_2);
            return;
        }
        self.cursor = self.cursor.min(listed.len().saturating_sub(1));
        let mut toggled = None;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            egui::ScrollArea::vertical()
                .id_salt("party-docs-list")
                .max_height(LIST_HEIGHT)
                .auto_shrink([false, true])
                .show_rows(ui, T_ROW_HEIGHT, listed.len(), |ui, shown| {
                    for (n, party) in listed.iter().enumerate() {
                        if shown.contains(&n) && self.draw_party(ui, party, n == self.cursor) {
                            toggled = Some((n, party.ledger));
                        }
                    }
                });
        });
        if let Some((n, ledger)) = toggled {
            self.cursor = n;
            self.toggle(ledger);
        }
    }

    /// One line of the list; true when it was clicked.
    #[allow(clippy::float_arithmetic, reason = "layout in points")]
    fn draw_party(&self, ui: &mut Ui, party: &PartyDocParty, selected: bool) -> bool {
        let tk = tokens(ui);
        let marked = self.marked.contains(&party.ledger);
        let size = vec2(ui.available_width(), T_ROW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        a11y::name_selected(ui, &response, egui::Role::CheckBox, marked, &party.name);
        table::paint_row(
            ui,
            rect,
            RowState {
                selected,
                hovered: response.hovered(),
                sub: false,
            },
        );
        a11y::focus_ring(ui, &response, rect);
        let font = egui::FontId::proportional(TEXT_BODY);
        let mark = if marked { "\u{2022}" } else { "" };
        let name = rect.with_min_x(rect.left() + 28.0);
        let group = t(match party.side {
            PartySide::Customer => "s110.docs.customer",
            PartySide::Supplier => "s110.docs.supplier",
        });
        let left = CellPlace::Left(table::CELL_PAD_X);
        table::paint_cell_text(ui, rect, 1.0, mark, font.clone(), tk.accent, left);
        table::paint_cell_text(ui, name, 1.0, &party.name, font.clone(), tk.text, left);
        table::paint_cell_text(ui, rect, 1.0, &group, font, tk.text_2, CellPlace::Right);
        response.clicked()
    }

    /// The wording card.
    fn draw_wording(&mut self, ui: &mut Ui) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        let tk = tokens(ui);
        let (mut save, mut standard, mut close) = (false, false, false);
        card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let title = tf("s110.docs.wording", &[("letter", &kind_name(self.kind))]);
            ui.label(
                RichText::new(title)
                    .font(bold_font(ui, TEXT_BODY))
                    .color(tk.text),
            );
            ui.add_space(6.0);
            for (key, text) in [
                ("s110.docs.before", &mut draft.wording.before),
                ("s110.docs.after", &mut draft.wording.after),
            ] {
                let label = t(key);
                ui.label(RichText::new(&label).size(TEXT_META).color(tk.text_2));
                a11y::text_edit(
                    ui,
                    &label,
                    egui::TextEdit::multiline(text)
                        .desired_rows(4)
                        .desired_width(ui.available_width()),
                );
                ui.add_space(6.0);
            }
            let places: Vec<String> = PartyDocWording::places(self.kind)
                .iter()
                .map(|p| format!("{{{p}}}"))
                .collect();
            let hint = tf("s110.docs.places", &[("places", &places.join(", "))]);
            para(ui, &hint, TEXT_META, tk.text_3);
            if let Some(error) = &draft.error {
                ui.add_space(6.0);
                note(ui, NoteKind::Bad, error);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = t("s110.docs.save_wording");
                save = button(ui, &label, Some("Ctrl+A"), ButtonKind::Primary).clicked();
                let label = t("s110.docs.standard");
                standard = button(ui, &label, None, ButtonKind::Secondary).clicked();
                let label = t("s110.docs.close");
                close = button(ui, &label, Some("Esc"), ButtonKind::Secondary).clicked();
            });
        });
        ui.add_space(12.0);
        if save {
            self.save_wanted = Some(WordingChange::Own(draft.wording.clone()));
        } else if standard {
            self.save_wanted = Some(WordingChange::Standard);
        } else if close {
            self.draft = None;
        }
    }

    /// What the last run did: how many PDFs, why it stopped, and every party that got none.
    fn draw_result(&self, ui: &mut Ui) {
        if let Some(error) = &self.error {
            note(ui, NoteKind::Bad, error);
            ui.add_space(12.0);
        }
        let Some(run) = &self.result else {
            return;
        };
        let written = run.written.len().to_string();
        let skipped = run.skipped.len().to_string();
        let folder = run
            .written
            .first()
            .and_then(|w| w.path.parent())
            .map_or_else(String::new, shown_path);
        let words = if run.written.is_empty() {
            tf("s110.docs.done_none", &[("skipped", &skipped)])
        } else {
            tf(
                "s110.docs.done",
                &[
                    ("written", &written),
                    ("folder", &folder),
                    ("skipped", &skipped),
                ],
            )
        };
        let kind = if run.written.is_empty() {
            NoteKind::Warn
        } else {
            NoteKind::Ok
        };
        note(ui, kind, &words);
        match &run.stopped {
            None => {}
            Some(PartyDocsStop::Cancelled { left }) => {
                ui.add_space(6.0);
                let words = tf("s110.docs.cancelled", &[("left", &left.to_string())]);
                note(ui, NoteKind::Warn, &words);
            }
            Some(PartyDocsStop::WriteFailed {
                party,
                reason,
                left,
            }) => {
                ui.add_space(6.0);
                let words = tf(
                    "s110.docs.write_failed",
                    &[
                        ("party", party),
                        ("reason", reason),
                        ("left", &left.to_string()),
                    ],
                );
                note(ui, NoteKind::Bad, &words);
            }
        }
        ui.add_space(8.0);
        draw_outcomes(ui, run);
        ui.add_space(12.0);
    }

    fn draw_running(&self, ui: &mut Ui) {
        let Some(running) = &self.running else {
            return;
        };
        let done = running.done.load(Ordering::Relaxed).to_string();
        let words = if running.cancel.is_cancelled() {
            t("s110.docs.cancelling")
        } else {
            tf(
                "s110.docs.running",
                &[("done", &done), ("total", &running.total.to_string())],
            )
        };
        note(ui, NoteKind::Info, &words);
        ui.add_space(6.0);
        let label = t("s110.docs.cancel");
        if button(ui, &label, Some("Esc"), ButtonKind::Secondary).clicked() {
            self.cancel();
        }
        ui.add_space(12.0);
    }

    fn draw(&mut self, ui: &mut Ui) {
        let title = t("s110.docs.title");
        let sub = t("s110.docs.sub");
        crate::ui::page_head::page_head(ui, &title, Some(&sub), |_| {});
        egui::ScrollArea::vertical()
            .id_salt("party-docs-body")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.draw_running(ui);
                let idle = !self.is_running();
                ui.add_enabled_ui(idle, |ui| self.draw_form(ui));
            });
    }

    fn draw_form(&mut self, ui: &mut Ui) {
        let names = PartyDocKind::ALL.map(kind_name);
        let items: Vec<(&str, &str)> = names
            .iter()
            .map(String::as_str)
            .zip(["1", "2", "3"])
            .collect();
        let at = PartyDocKind::ALL
            .iter()
            .position(|k| *k == self.kind)
            .unwrap_or_default();
        let clicked = crate::ui::tabs::tabs_with_keys(ui, &items, at).clicked;
        if let Some(kind) = clicked.and_then(|n| PartyDocKind::ALL.get(n)) {
            self.set_kind(*kind);
        }
        self.draw_fields(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let label = t("s110.docs.make");
            if button(ui, &label, Some("Ctrl+A"), ButtonKind::Primary).clicked() {
                self.start();
            }
            let label = t("s110.docs.change_wording");
            if button(ui, &label, Some("Alt+W"), ButtonKind::Secondary).clicked() {
                self.toggle_wording();
            }
        });
        ui.add_space(12.0);
        self.draw_result(ui);
        self.draw_wording(ui);
        match &self.feed {
            None => {
                let words = crate::ui::skeleton::loading(&t("s110.docs.title"));
                para(ui, &words, TEXT_BODY, tokens(ui).text_2);
            }
            Some(Err(e)) => {
                note(ui, NoteKind::Bad, e);
            }
            Some(Ok(_)) => self.draw_parties(ui),
        }
    }
}

/// A labelled one-line field.
fn field(ui: &mut Ui, label: &str, text: &mut String, width: f32) {
    let tk = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(tk.text_2));
    a11y::text_edit(ui, label, crate::ui::form::line(text).desired_width(width));
}

/// The parties skipped with the reason, then the files written.
fn draw_outcomes(ui: &mut Ui, run: &PartyDocsRun) {
    if !run.skipped.is_empty() {
        let head = [t("s110.docs.col.skipped"), t("s110.docs.col.why")];
        let rows = run
            .skipped
            .iter()
            .map(|s| (s.party.clone(), skip_text(&s.reason)))
            .collect();
        draw_pairs(ui, "party-docs-skipped", &head, rows);
        ui.add_space(8.0);
    }
    if !run.written.is_empty() {
        let head = [t("s110.docs.col.written"), t("s110.docs.col.file")];
        let rows = run
            .written
            .iter()
            .map(|w| {
                let file = w.path.file_name();
                let file = file.map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                (w.party.clone(), file)
            })
            .collect();
        draw_pairs(ui, "party-docs-written", &head, rows);
    }
}

/// A two-column table that scrolls inside when it is long.
fn draw_pairs(ui: &mut Ui, id: &str, head: &[String; 2], rows: Vec<(String, String)>) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(LIST_HEIGHT)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let head = [head[0].as_str(), head[1].as_str()];
            let rows = rows
                .into_iter()
                .map(|(a, b)| vec![mock_table::text_owned(a), mock_table::text_owned(b)])
                .collect();
            mock_table::table(ui, &[Width::Fixed(260.0), Width::Rest], Some(&head), rows);
        });
}

/// Leaving the screen stops the run: nobody would see its list of skipped parties.
impl Drop for PartyDocsScreen {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Screen for PartyDocsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("s110.docs.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(tr.t("s110.docs.sub"))
    }

    fn keys(&self, tr: &Tr) -> Vec<KeyHint> {
        if self.is_running() {
            return vec![KeyHint::new("Esc", tr.t("s110.docs.cancel"))];
        }
        if self.draft.is_some() {
            return vec![
                KeyHint::new("Ctrl+A", tr.t("s110.docs.save_wording")),
                KeyHint::new("Esc", tr.t("s110.docs.close")),
            ];
        }
        vec![
            KeyHint::new("J / K", tr.lit("Move")),
            KeyHint::new("Space", tr.lit("Select")),
            KeyHint::new("Alt+W", tr.t("s110.docs.change_wording")),
            KeyHint::new("Ctrl+A", tr.t("s110.docs.make")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let action = self.read_keys(ui);
        self.tick(ctx.api.as_ref());
        if self.is_running() || self.call.is_pending() || self.save.is_pending() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.draw(ui);
        action
    }
}
