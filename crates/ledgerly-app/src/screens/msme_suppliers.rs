//! The MSME suppliers screen (round s110): the dated facts of each supplier under the MSMED Act,
//! 2006, which the MSME Supplier Dues and MSME Year-end Disallowance reports read
//! ([`ledgerly_model::msme`] says what each fact is for and where it comes from).
//!
//! One row for each entry: the supplier, the day the entry starts, the enterprise class, the Udyam
//! number, whether the supplier is a trader and the days agreed in writing. Alt+C opens a new
//! entry, Enter opens the entry on the cursor, Ctrl+A saves, Alt+D deletes the open entry. An
//! entry holds until the next one of the same supplier starts, so a change of class is a new entry
//! and the older bills keep the class they had.
//!
//! The facts are the user's to state. Nothing is filled in: a question left empty stays
//! unanswered, and the reports refuse the bills that depend on it.

use egui::{Key, Modifiers, Ui};
use ledgerly_api::Api;
use ledgerly_core::{Date, FinancialYear, LedgerId, Outcome};
use ledgerly_model::{Books, EnterpriseClass, MsmeFact, MsmeHistory};

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::currencies::{field, refusal};
use crate::screens::home::draw::{split, title};
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest};
use crate::theme::TEXT_BODY;
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::format::date as day;
use crate::ui::icon::Icon;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::page_head::page_head_with;
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

const COLUMNS: [Width; 6] = [
    Width::Rest,
    Width::Fixed(100.0),
    Width::Fixed(80.0),
    Width::Fixed(190.0),
    Width::Fixed(70.0),
    Width::Fixed(90.0),
];

/// One entry as the table lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRow {
    /// The supplier's ledger.
    pub ledger: LedgerId,
    /// Its name.
    pub name: String,
    /// The entry.
    pub fact: MsmeFact,
}

/// What one read of the screen brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Every entry, by supplier name and then by date.
    pub entries: Vec<EntryRow>,
    /// The company's first financial year, for dates typed without a year.
    pub fy: FinancialYear,
}

/// Where the screen stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MsmeState {
    /// The entries are being read.
    Loading,
    /// They were read.
    Ready(Read),
    /// They could not be read.
    Failed(String),
}

/// The entry form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryForm {
    /// The entry being altered: its supplier and the day it starts. `None` for a new one.
    pub altering: Option<(LedgerId, Date)>,
    /// The supplier, by ledger name.
    pub supplier: String,
    /// The day the entry starts.
    pub from: String,
    /// Micro, small, medium or none.
    pub class: String,
    /// The Udyam number; empty when it is not known.
    pub udyam: String,
    /// Yes or No; empty while not answered.
    pub trader: String,
    /// The days agreed in writing; empty when none are.
    pub agreed_days: String,
}

/// What a change brought back: the supplier's name and whether it was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Changed {
    name: String,
    deleted: bool,
    result: Result<(), String>,
}

/// The MSME suppliers screen.
#[derive(Debug)]
pub struct MsmeSuppliersScreen {
    state: MsmeState,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<EntryForm>,
    focus_first: bool,
    form_error: Option<String>,
    job: Latest<Changed>,
    note: Option<(NoteKind, String)>,
}

impl Default for MsmeSuppliersScreen {
    fn default() -> Self {
        Self::new()
    }
}

/// What the form's buttons were asked to do this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    save: bool,
    close: bool,
    delete: bool,
}

impl MsmeSuppliersScreen {
    /// The screen, before it has read the entries.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: MsmeState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
            form: None,
            focus_first: false,
            form_error: None,
            job: Latest::default(),
            note: None,
        }
    }

    /// Where the screen stands.
    #[must_use]
    pub fn state(&self) -> &MsmeState {
        &self.state
    }

    /// The entries, when they were read.
    #[must_use]
    pub fn entries(&self) -> &[EntryRow] {
        match &self.state {
            MsmeState::Ready(read) => &read.entries,
            MsmeState::Loading | MsmeState::Failed(_) => &[],
        }
    }

    /// The open form, if any.
    #[must_use]
    pub fn form(&self) -> Option<&EntryForm> {
        self.form.as_ref()
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut EntryForm> {
        self.form.as_mut()
    }

    /// Why the form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
    }

    /// The note the screen shows, when there is one.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_ref().map(|(_, text)| text.as_str())
    }

    /// Whether a call is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.load.is_pending() || self.job.is_pending()
    }

    fn tick(&mut self, worker: &ApiWorker) {
        if !self.started || (self.load.is_stale() && !self.job.is_pending()) {
            self.started = true;
            self.load.start(worker, read_all);
        }
        if let Some(done) = self.load.poll() {
            self.state = match done {
                Done::Ready(Ok(read)) => MsmeState::Ready(read),
                Done::Ready(Err(why)) => MsmeState::Failed(why),
                Done::Lost => MsmeState::Failed(t("currencies.worker_stopped")),
            };
            let count = self.entries().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
            self.load.start(worker, read_all);
        }
    }

    fn finish(&mut self, done: Done<Changed>) {
        let changed = match done {
            Done::Ready(changed) => changed,
            Done::Lost => {
                self.note = Some((NoteKind::Bad, t("currencies.worker_stopped")));
                return;
            }
        };
        match changed.result {
            Ok(()) => {
                self.close_form();
                let key = if changed.deleted {
                    "msme.deleted"
                } else {
                    "msme.saved"
                };
                self.note = Some((NoteKind::Ok, tf(key, &[("name", &changed.name)])));
            }
            Err(why) => self.form_error = Some(tf("currencies.not_saved", &[("why", &why)])),
        }
    }

    fn open(&mut self, form: EntryForm) {
        self.form = Some(form);
        self.form_error = None;
        self.focus_first = true;
    }

    /// Alt+C: a new entry, for the supplier on the cursor when there is one.
    fn open_new(&mut self) {
        let supplier = self
            .entries()
            .get(self.selected)
            .map_or_else(String::new, |e| e.name.clone());
        self.open(EntryForm {
            supplier,
            ..EntryForm::default()
        });
    }

    /// Enter: the entry on the cursor.
    fn open_alter(&mut self) {
        if let Some(row) = self.entries().get(self.selected) {
            let form = form_of(row);
            self.open(form);
        }
    }

    fn close_form(&mut self) {
        self.form = None;
        self.form_error = None;
    }

    fn save(&mut self, worker: &ApiWorker) {
        let (Some(form), MsmeState::Ready(read)) = (self.form.clone(), &self.state) else {
            return;
        };
        match fact_of(&form, read.fy) {
            Ok(fact) => {
                self.form_error = None;
                self.job.start(worker, move |api: &mut Api| Changed {
                    name: form.supplier.trim().to_owned(),
                    deleted: false,
                    result: save_entry(api, &form, fact),
                });
            }
            Err(why) => self.form_error = Some(tf("currencies.not_saved", &[("why", &why)])),
        }
    }

    /// Alt+D: takes the open entry off its supplier.
    fn delete(&mut self, worker: &ApiWorker) {
        let Some(form) = self.form.clone() else {
            return;
        };
        let Some((ledger, from)) = form.altering else {
            return;
        };
        self.form_error = None;
        self.job.start(worker, move |api: &mut Api| Changed {
            name: form.supplier,
            deleted: true,
            result: replace(api, ledger, Some(from), None),
        });
    }

    /// Reads this frame's keys; the screen never leaves on a key of its own.
    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        if let Some(form) = &self.form {
            let altering = form.altering.is_some();
            let asked = ui.input_mut(|i| Asked {
                save: i.consume_key(Modifiers::COMMAND, Key::A),
                close: i.consume_key(Modifiers::NONE, Key::Escape),
                delete: altering && i.consume_key(Modifiers::ALT, Key::D),
            });
            self.act(asked, worker);
            return;
        }
        if ui.ctx().text_edit_focused() {
            return;
        }
        let (new, alter, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::C),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if new {
            self.open_new();
        } else if alter {
            self.open_alter();
        }
        if down {
            let last = self.entries().len().saturating_sub(1);
            self.selected = self.selected.saturating_add(1).min(last);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    fn act(&mut self, asked: Asked, worker: Option<&ApiWorker>) {
        if asked.close {
            self.close_form();
        } else if let Some(w) = worker {
            if self.job.is_pending() {
                return;
            }
            if asked.delete {
                self.delete(w);
            } else if asked.save {
                self.save(w);
            }
        }
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        let mut new = false;
        page_head_with(
            ui,
            &t("msme.title"),
            |ui| {
                let tk = tokens(ui);
                ui.set_max_width((ui.available_width() - 220.0).max(160.0));
                ui.add(egui::Label::new(para_text(&t("msme.sub"), TEXT_BODY, tk.text_2)).wrap());
            },
            |ui| {
                new =
                    button(ui, &t("msme.btn.new"), Some("Alt+C"), ButtonKind::Secondary).clicked();
            },
        );
        if new {
            self.open_new();
        }
        if let Some((kind, text)) = &self.note {
            icon_note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let mut clicked = None;
        let mut asked = Asked::default();
        let state = &self.state;
        let selected = self.selected;
        let focus = std::mem::take(&mut self.focus_first);
        let error = self.form_error.as_deref();
        let form = &mut self.form;
        split(
            ui,
            |ui| clicked = draw_entries(ui, state, selected),
            |ui| {
                card(ui, |ui| {
                    if let Some(form) = form.as_mut() {
                        asked = draw_form(ui, form, error, focus);
                        return;
                    }
                    title(ui, &t("msme.about.title"));
                    let text = para_text(&t("msme.about"), TEXT_BODY, tokens(ui).text_2);
                    ui.add(egui::Label::new(text).wrap());
                });
            },
        );
        if let Some(index) = clicked {
            self.selected = index;
        }
        self.act(asked, worker);
    }
}

fn read_all(api: &mut Api) -> Result<Read, String> {
    let books = books_of(api)?;
    let facts = api.msme_suppliers().map_err(|e| e.to_string())?;
    let mut entries: Vec<EntryRow> = facts
        .iter()
        .flat_map(|(ledger, history)| history.facts().iter().map(move |f| (*ledger, f)))
        .map(|(ledger, fact)| EntryRow {
            ledger,
            name: books
                .masters
                .ledgers
                .get(&ledger)
                .map_or_else(|| format!("ledger {}", ledger.0), |l| l.name.clone()),
            fact: fact.clone(),
        })
        .collect();
    entries.sort_by(|a, b| {
        (a.name.as_str(), a.ledger, a.fact.from).cmp(&(b.name.as_str(), b.ledger, b.fact.from))
    });
    let fy = FinancialYear::containing(books.company.fy_start).map_err(|e| e.to_string())?;
    Ok(Read { entries, fy })
}

fn books_of(api: &Api) -> Result<Books, String> {
    match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => Ok(b),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// An entry's fields as the form shows them.
fn form_of(row: &EntryRow) -> EntryForm {
    EntryForm {
        altering: Some((row.ledger, row.fact.from)),
        supplier: row.name.clone(),
        from: format_entry_date(row.fact.from),
        class: row.fact.class.word().to_owned(),
        udyam: row.fact.udyam.clone().unwrap_or_default(),
        trader: match row.fact.trader {
            Some(true) => "Yes",
            Some(false) => "No",
            None => "",
        }
        .to_owned(),
        agreed_days: row
            .fact
            .agreed_days
            .map_or_else(String::new, |n| n.to_string()),
    }
}

/// The entry the form gives.
///
/// # Errors
/// The reason when a field is not in its form.
pub fn fact_of(f: &EntryForm, fy: FinancialYear) -> Result<MsmeFact, String> {
    let from = parse_entry_date(&f.from, fy).map_err(|e| e.to_string())?;
    let class = EnterpriseClass::from_word(&f.class).ok_or_else(|| t("msme.err.class"))?;
    let trader = match f.trader.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "yes" | "y" => Some(true),
        "no" | "n" => Some(false),
        _other => return Err(t("msme.err.trader")),
    };
    let days = f.agreed_days.trim();
    let agreed_days = if days.is_empty() {
        None
    } else {
        Some(days.parse().map_err(|_| t("msme.err.days"))?)
    };
    let udyam = f.udyam.trim().to_ascii_uppercase();
    Ok(MsmeFact {
        from,
        class,
        udyam: (!udyam.is_empty()).then_some(udyam),
        trader,
        agreed_days,
    })
}

/// Saves the form's entry: a new one is added, an altered one takes the place of what it was.
fn save_entry(api: &mut Api, form: &EntryForm, fact: MsmeFact) -> Result<(), String> {
    let name = form.supplier.trim();
    let books = books_of(api)?;
    let mut named = books.masters.ledgers.values().filter(|l| l.name == name);
    let (Some(ledger), None) = (named.next(), named.next()) else {
        return Err(tf("msme.err.supplier", &[("name", name)]));
    };
    match form.altering {
        Some((before, _)) if before != ledger.id => Err(t("msme.err.moved")),
        Some((_, from)) => replace(api, ledger.id, Some(from), Some(fact)),
        None => replace(api, ledger.id, None, Some(fact)),
    }
}

/// Takes the entry of `ledger` that starts on `out` off and puts `fact` in.
fn replace(
    api: &mut Api,
    ledger: LedgerId,
    out: Option<Date>,
    fact: Option<MsmeFact>,
) -> Result<(), String> {
    let stored = api.msme_suppliers().map_err(|e| e.to_string())?;
    let mut facts: Vec<MsmeFact> = stored
        .get(&ledger)
        .map_or_else(Vec::new, |h| h.facts().to_vec());
    facts.retain(|f| Some(f.from) != out);
    facts.extend(fact);
    let history = MsmeHistory::new(facts)?;
    refusal(api.set_msme_supplier(ledger, &history))
}

fn class_label(class: EnterpriseClass) -> String {
    t(match class {
        EnterpriseClass::Micro => "msme.class.micro",
        EnterpriseClass::Small => "msme.class.small",
        EnterpriseClass::Medium => "msme.class.medium",
        EnterpriseClass::None => "msme.class.none",
    })
}

/// The entries, or the note saying there are none. Returns the row clicked, when one was.
fn draw_entries(ui: &mut Ui, state: &MsmeState, selected: usize) -> Option<usize> {
    let read = match state {
        MsmeState::Loading => {
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("msme.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
            return None;
        }
        MsmeState::Failed(why) => {
            icon_note(ui, NoteKind::Bad, &tf("msme.failed", &[("why", why)]));
            return None;
        }
        MsmeState::Ready(read) => read,
    };
    if read.entries.is_empty() {
        icon_note(ui, NoteKind::Info, &t("msme.empty"));
        return None;
    }
    let mut clicked = None;
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let head = [
            t("msme.supplier"),
            t("msme.from"),
            t("msme.class"),
            t("msme.udyam"),
            t("msme.trader"),
            t("msme.agreed"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let cells = read.entries.iter().map(row_cells).collect();
        let (_, lines) = mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(selected));
        for (at, (line, entry)) in lines.iter().zip(&read.entries).enumerate() {
            let id = ui.make_persistent_id(("msme-row", at));
            let response = ui.interact(*line, id, egui::Sense::click());
            let name = format!("{} {}", entry.name, day(entry.fact.from));
            a11y::name(ui, &response, egui::Role::Row, &name);
            if response.clicked() {
                clicked = Some(at);
            }
        }
    });
    clicked
}

fn row_cells<'a>(entry: &EntryRow) -> Vec<mock_table::Cell<'a>> {
    let f = &entry.fact;
    let trader = match f.trader {
        Some(true) => t("msme.yes"),
        Some(false) => t("msme.no"),
        None => String::new(),
    };
    [
        entry.name.clone(),
        day(f.from),
        class_label(f.class),
        f.udyam.clone().unwrap_or_default(),
        trader,
        f.agreed_days.map_or_else(String::new, |n| n.to_string()),
    ]
    .into_iter()
    .map(mock_table::text_owned)
    .collect()
}

fn icon_note(ui: &mut Ui, kind: NoteKind, text: &str) {
    let icon = match kind {
        NoteKind::Ok => Icon::Check,
        NoteKind::Warn | NoteKind::Bad => Icon::Alert,
        NoteKind::Info => Icon::Info,
        NoteKind::Ai => Icon::Spark,
    };
    note_with_icon(ui, kind, icon, |ui, ink| {
        ui.add(egui::Label::new(para_text(text, TEXT_BODY, ink)).wrap());
    });
}

fn draw_form(ui: &mut Ui, f: &mut EntryForm, error: Option<&str>, focus: bool) -> Asked {
    let altering = f.altering.is_some();
    title(
        ui,
        &t(if altering {
            "msme.alter.title"
        } else {
            "msme.new.title"
        }),
    );
    // An altered entry stays with its supplier, so the keyboard starts on its date.
    let start = usize::from(altering);
    let fields: [(&mut String, &str, &str); 6] = [
        (&mut f.supplier, "msme.supplier", "msme.hint.supplier"),
        (&mut f.from, "msme.from", "msme.hint.from"),
        (&mut f.class, "msme.class", "msme.hint.class"),
        (&mut f.udyam, "msme.udyam", "msme.hint.udyam"),
        (&mut f.trader, "msme.trader", "msme.hint.trader"),
        (&mut f.agreed_days, "msme.agreed", "msme.hint.agreed"),
    ];
    for (at, (text, label, hint)) in fields.into_iter().enumerate() {
        field(ui, &t(label), text, &t(hint), focus && at == start);
    }
    if let Some(error) = error {
        icon_note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let mut asked = Asked::default();
    ui.horizontal(|ui| {
        let mut one = |key: &str, cap, kind| button(ui, &t(key), Some(cap), kind).clicked();
        asked.save = one("currencies.btn.save", "Ctrl+A", ButtonKind::Primary);
        asked.close = one("currencies.btn.close", "Esc", ButtonKind::Secondary);
        if altering {
            asked.delete = one("msme.kb.delete", "Alt+D", ButtonKind::Secondary);
        }
    });
    asked
}

impl Screen for MsmeSuppliersScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("msme.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("msme.sub"))
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        t(match &self.form {
            Some(f) if f.altering.is_some() => "msme.alter.title",
            Some(_) => "msme.new.title",
            None => "msme.title",
        })
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        match &self.form {
            Some(f) => {
                let mut keys = vec![
                    KeyHint::new("Ctrl+A", t("currencies.kb.save")),
                    KeyHint::new("Tab", t("currencies.kb.next")),
                ];
                if f.altering.is_some() {
                    keys.push(KeyHint::new("Alt+D", t("msme.kb.delete")));
                }
                keys.push(KeyHint::new("Esc", t("currencies.kb.close")));
                keys
            }
            None => vec![
                KeyHint::new("J / K", t("currencies.kb.move")),
                KeyHint::new("Enter", t("msme.alter.title")),
                KeyHint::new("Alt+C", t("msme.new.title")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.entries()
            .get(self.selected)
            .map(|e| format!("{} {}", e.name, day(e.fact.from)))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let worker = ctx.api.as_ref();
        if let Some(w) = worker {
            self.tick(w);
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.handle_keys(ui, worker);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.draw(ui, worker));
        ScreenAction::Stay
    }
}
