//! The cheque books screen (S25): the cheque ranges and the cheque layouts of the bank accounts,
//! and cheque printing.
//!
//! # What it shows
//!
//! Each cheque range set on a bank account ([`ledgerly_api::Api::cheque_ranges`]): the bank
//! account, the name of the cheque book, the first and last leaf and the engine's count of leaves
//! ([`ledgerly_api::ChequeRange::leaves`]). Beside them, each bank account of the company with the
//! size of its cheque layout, or Not set ([`ledgerly_api::Api::cheque_layout`]). A range is From
//! Number, To Number and the Name of Cheque Book, set on the bank account, and cheque dimensions are
//! set in millimetres (`help.tallysolutions.com/cheque-payments-set-up/`, read 2026-11-29). The
//! words, the layout and the keys are ours. The mock states are `cheque-book.default`, `.empty`,
//! `.range-form`, `.layout-form`, `.print-form`, `.print-refused`, `.printed` and `.removed`
//! (design/mock-v2/index.html, `SCREENS['cheque-book']`).
//!
//! # What it does
//!
//! Alt+C opens the form for a new cheque book; Ctrl+A saves it through
//! [`ledgerly_api::Api::add_cheque_range`], which refuses a ledger that is not a bank account and a
//! range that shares a leaf with one already set. Alt+D removes the cheque book on the cursor.
//! Ctrl+Enter opens the cheque layout of the bank on the cursor, filled from the stored layout and
//! empty when none is stored (nothing has a default); Ctrl+A stores it through
//! [`ledgerly_api::Api::set_cheque_layout`], and every field empty clears it. Ctrl+P asks for a
//! payment by its voucher number and prints its cheque on the layout of its bank
//! ([`ledgerly_api::Api::print_cheque`]) as a PDF, written where the save dialog says. A number
//! that names no voucher, or more than one, is refused, never guessed. Every change is an audited
//! setting change; Esc closes a form. The screen is read again after each change.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use std::path::PathBuf;

use egui::{Key, Modifiers, RichText, Ui};
use ledgerly_api::{Api, ChequeLayout, ChequeRange};
use ledgerly_core::{LedgerId, Outcome};

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::home::draw::{split, title};
use crate::screens::print_job::SavePicker;
use crate::screens::voucher_sheet::FIELD_HEIGHT;
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_INPUT, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::icon::Icon;
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::page_head::page_head;
use crate::ui::shown_path::shown_path;
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

/// The cheque books table's columns: Bank account, Cheque book, From, To, Leaves.
const BOOK_COLUMNS: [Width; 5] = [
    Width::Rest,
    Width::Fixed(125.0),
    Width::Fixed(69.0),
    Width::Fixed(69.0),
    Width::Fixed(69.0),
];

/// The layout form's grid: Printed, Left, Top, Width.
const SPOT_COLUMNS: [Width; 4] = [Width::Fixed(124.0), Width::Rest, Width::Rest, Width::Rest];

/// The four things a cheque prints, in the layout form's order, as their label keys.
const SPOT_LABELS: [&str; 4] = [
    "cheques.layout.date",
    "cheques.layout.payee",
    "cheques.layout.words",
    "cheques.layout.figures",
];

/// The save dialog of the printed cheque (a closure has no `Debug`).
struct Picker(SavePicker);

impl std::fmt::Debug for Picker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Picker")
    }
}

/// The system save dialog, offering PDF.
fn save_pdf_dialog(suggested: &str) -> Option<PathBuf> {
    crate::ui::dialogs::save_file(
        &t("cheques.save_title"),
        Some(suggested),
        &[("PDF", &["pdf"])],
    )
}

/// One cheque book: a range set on a bank account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookRow {
    /// The bank ledger.
    pub bank: LedgerId,
    /// The bank ledger's name.
    pub bank_name: String,
    /// The Name of Cheque Book (may be empty).
    pub name: String,
    /// The first leaf number.
    pub from: u64,
    /// The last leaf number (inclusive).
    pub to: u64,
    /// How many leaves the range holds, as the engine counts them.
    pub leaves: u64,
}

/// The stored cheque layout of one bank account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredLayout {
    /// No layout is stored.
    NotSet,
    /// The stored layout.
    Set(ChequeLayout),
}

/// The layout stored for `bank`, or why its text cannot be read.
fn stored_layout(
    api: &Api,
    bank: LedgerId,
) -> Result<Result<StoredLayout, String>, ledgerly_api::ApiError> {
    Ok(match api.cheque_layout(bank)? {
        None => Ok(StoredLayout::NotSet),
        Some(text) => ChequeLayout::from_toml(&text)
            .map(StoredLayout::Set)
            .map_err(|e| e.to_string()),
    })
}

/// One bank account and its cheque layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankRow {
    /// The bank ledger.
    pub bank: LedgerId,
    /// The bank ledger's name.
    pub name: String,
    /// Its stored layout, or why the stored text cannot be read.
    pub layout: Result<StoredLayout, String>,
}

/// What one read of the screen brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// The cheque books, in the order they were set.
    pub books: Vec<BookRow>,
    /// The company's bank accounts, in ledger order.
    pub banks: Vec<BankRow>,
}

/// Where the screen stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChequesState {
    /// The cheque books are being read.
    Loading,
    /// The cheque books were read.
    Ready(Read),
    /// They could not be read.
    Failed(String),
}

/// The new cheque book form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RangeForm {
    /// The bank ledger, by name.
    pub bank: String,
    /// The first leaf number.
    pub from: String,
    /// The last leaf number.
    pub to: String,
    /// The Name of Cheque Book.
    pub name: String,
}

/// The cheque layout form's typed text, in whole millimetres.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutForm {
    /// The bank ledger, by name.
    pub bank: String,
    /// The cheque's width.
    pub width: String,
    /// The cheque's height.
    pub height: String,
    /// Left, top and width of the date, the payee, the amount in words and the amount in
    /// figures, in that order.
    pub spots: [[String; 3]; 4],
}

/// The print form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintForm {
    /// The payment's voucher number.
    pub voucher: String,
}

/// The form that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A new cheque book.
    Range(RangeForm),
    /// The cheque layout of a bank account.
    Layout(Box<LayoutForm>),
    /// Print a cheque.
    Print(PrintForm),
}

/// What a change brought back: `Err` holds the reason it was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Changed {
    /// A cheque book was saved on the named bank.
    Range {
        bank: String,
        from: u64,
        to: u64,
        result: Result<(), String>,
    },
    /// A cheque book was removed.
    Removed {
        bank: String,
        from: u64,
        to: u64,
        result: Result<(), String>,
    },
    /// A layout was stored (`cleared` when it was cleared).
    Layout {
        bank: String,
        cleared: bool,
        result: Result<(), String>,
    },
    /// The cheque of the numbered voucher was printed: the PDF bytes.
    Printed {
        voucher: String,
        result: Result<Vec<u8>, String>,
    },
}

/// The cheque books screen.
#[derive(Debug)]
pub struct ChequesScreen {
    state: ChequesState,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<Form>,
    focus_first: bool,
    form_error: Option<String>,
    /// The bank accounts as they were listed when the layout form opened.
    shown: Vec<BankRow>,
    job: Latest<Changed>,
    note: Option<(NoteKind, String)>,
    picker: Picker,
}

impl Default for ChequesScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl ChequesScreen {
    /// The screen, before it has read the cheque books.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: ChequesState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
            form: None,
            focus_first: false,
            form_error: None,
            shown: Vec::new(),
            job: Latest::default(),
            note: None,
            picker: Picker(Box::new(save_pdf_dialog)),
        }
    }

    /// Replaces the save dialog Ctrl+P's print uses (the tests pick a file).
    pub fn set_picker(&mut self, picker: SavePicker) {
        self.picker = Picker(picker);
    }

    /// Where the screen stands.
    #[must_use]
    pub fn state(&self) -> &ChequesState {
        &self.state
    }

    /// The cheque books, when they were read.
    #[must_use]
    pub fn books(&self) -> &[BookRow] {
        match &self.state {
            ChequesState::Ready(read) => &read.books,
            ChequesState::Loading | ChequesState::Failed(_) => &[],
        }
    }

    /// The bank accounts and their layouts, when they were read.
    #[must_use]
    pub fn banks(&self) -> &[BankRow] {
        match &self.state {
            ChequesState::Ready(read) => &read.banks,
            ChequesState::Loading | ChequesState::Failed(_) => &[],
        }
    }

    /// The open form, if any.
    #[must_use]
    pub fn form(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut Form> {
        self.form.as_mut()
    }

    /// Why the form was not saved or printed, when it was not.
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

    fn start_load(&mut self, worker: &ApiWorker) {
        self.load.start(worker, read_all);
    }

    fn tick(&mut self, worker: &ApiWorker) {
        if !self.started || (self.load.is_stale() && !self.job.is_pending()) {
            self.started = true;
            self.start_load(worker);
        }
        if let Some(done) = self.load.poll() {
            self.state = match done {
                Done::Ready(Ok(read)) => ChequesState::Ready(read),
                Done::Ready(Err(why)) => ChequesState::Failed(why),
                Done::Lost => ChequesState::Failed(t("cheques.worker_stopped")),
            };
            let count = self.books().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
            self.start_load(worker);
        }
    }

    /// The bank of the cheque book on the cursor, by name; empty with no cheque book.
    fn cursor_bank(&self) -> (Option<LedgerId>, String) {
        self.books()
            .get(self.selected)
            .map_or((None, String::new()), |b| {
                (Some(b.bank), b.bank_name.clone())
            })
    }

    fn open(&mut self, form: Form) {
        self.form = Some(form);
        self.form_error = None;
        self.focus_first = true;
    }

    fn open_range(&mut self) {
        let (_, bank) = self.cursor_bank();
        self.open(Form::Range(RangeForm {
            bank,
            ..RangeForm::default()
        }));
    }

    fn open_layout(&mut self) {
        let (id, bank) = self.cursor_bank();
        let stored = id.and_then(|id| self.banks().iter().find(|b| b.bank == id));
        let form = match stored.map(|b| &b.layout) {
            Some(Ok(StoredLayout::Set(layout))) => layout_form(&bank, layout),
            Some(Ok(StoredLayout::NotSet) | Err(_)) | None => LayoutForm {
                bank,
                ..LayoutForm::default()
            },
        };
        self.shown = self.banks().to_vec();
        self.open(Form::Layout(Box::new(form)));
    }

    fn open_print(&mut self) {
        self.open(Form::Print(PrintForm::default()));
    }

    fn save(&mut self, worker: &ApiWorker) {
        let Some(form) = &self.form else {
            return;
        };
        match form.clone() {
            Form::Range(f) => self.save_range(worker, &f),
            Form::Layout(f) => self.save_layout(worker, &f),
            Form::Print(f) => self.start_print(worker, &f),
        }
    }

    fn save_range(&mut self, worker: &ApiWorker, form: &RangeForm) {
        let (Ok(from), Ok(to)) = (
            form.from.trim().parse::<u64>(),
            form.to.trim().parse::<u64>(),
        ) else {
            self.form_error = Some(tf(
                "cheques.not_saved",
                &[("why", &t("cheques.err.number"))],
            ));
            return;
        };
        self.form_error = None;
        let bank = form.bank.trim().to_owned();
        let name = form.name.trim().to_owned();
        self.job.start(worker, move |api: &mut Api| {
            let result = add_range(api, &bank, from, to, &name);
            Changed::Range {
                bank,
                from,
                to,
                result,
            }
        });
    }

    fn save_layout(&mut self, worker: &ApiWorker, form: &LayoutForm) {
        let text = match layout_toml(form) {
            Ok(text) => text,
            Err(why) => {
                self.form_error = Some(tf("cheques.not_saved", &[("why", &why)]));
                return;
            }
        };
        self.form_error = None;
        let bank = form.bank.trim().to_owned();
        let shown = self.shown.clone();
        self.job.start(worker, move |api: &mut Api| {
            let cleared = text.is_none();
            let result = ledger_named(api, &bank).and_then(|id| {
                let opened = shown
                    .into_iter()
                    .find(|b| b.bank == id)
                    .map_or(Ok(StoredLayout::NotSet), |b| b.layout);
                refusal(save_opened(
                    api,
                    "cheques.layout.title",
                    &opened,
                    |api| stored_layout(api, id),
                    |api| api.set_cheque_layout(id, text.as_deref()),
                ))
            });
            Changed::Layout {
                bank,
                cleared,
                result,
            }
        });
    }

    fn start_print(&mut self, worker: &ApiWorker, form: &PrintForm) {
        self.form_error = None;
        let voucher = form.voucher.trim().to_owned();
        self.job.start(worker, move |api: &mut Api| {
            let result = print(api, &voucher);
            Changed::Printed { voucher, result }
        });
    }

    fn remove(&mut self, worker: &ApiWorker) {
        let Some(book) = self.books().get(self.selected).cloned() else {
            return;
        };
        self.job.start(worker, move |api: &mut Api| {
            let result = refusal(
                api.remove_cheque_range(book.bank, book.from)
                    .map_err(|e| e.to_string()),
            );
            Changed::Removed {
                bank: book.bank_name,
                from: book.from,
                to: book.to,
                result,
            }
        });
    }

    fn finish(&mut self, done: Done<Changed>) {
        let changed = match done {
            Done::Ready(changed) => changed,
            Done::Lost => {
                self.note = Some((NoteKind::Bad, t("cheques.worker_stopped")));
                return;
            }
        };
        match changed {
            Changed::Range {
                bank,
                from,
                to,
                result,
            } => self.finish_form(result, || {
                tf(
                    "cheques.saved_range",
                    &[
                        ("from", &from.to_string()),
                        ("to", &to.to_string()),
                        ("bank", &bank),
                    ],
                )
            }),
            Changed::Layout {
                bank,
                cleared,
                result,
            } => self.finish_form(result, || {
                let key = if cleared {
                    "cheques.cleared_layout"
                } else {
                    "cheques.saved_layout"
                };
                tf(key, &[("bank", &bank)])
            }),
            Changed::Removed {
                bank,
                from,
                to,
                result,
            } => {
                self.note = Some(match result {
                    Ok(()) => (
                        NoteKind::Ok,
                        tf(
                            "cheques.removed",
                            &[
                                ("from", &from.to_string()),
                                ("to", &to.to_string()),
                                ("bank", &bank),
                            ],
                        ),
                    ),
                    Err(why) => (NoteKind::Bad, tf("cheques.not_removed", &[("why", &why)])),
                });
            }
            Changed::Printed { voucher, result } => self.finish_print(&voucher, result),
        }
    }

    /// Closes the form with `saved`'s note, or keeps it open with the refusal.
    fn finish_form(&mut self, result: Result<(), String>, saved: impl FnOnce() -> String) {
        match result {
            Ok(()) => {
                self.form = None;
                self.note = Some((NoteKind::Ok, saved()));
            }
            Err(why) => {
                self.form_error = Some(tf("cheques.not_saved", &[("why", &why)]));
            }
        }
    }

    /// Asks where to save the printed cheque and writes it; a cancelled dialog writes nothing and
    /// keeps the form open.
    fn finish_print(&mut self, voucher: &str, result: Result<Vec<u8>, String>) {
        let pdf = match result {
            Ok(pdf) => pdf,
            Err(why) => {
                self.form_error = Some(tf("cheques.not_printed", &[("why", &why)]));
                return;
            }
        };
        let suggested = format!("cheque-{}.pdf", voucher.replace('/', "-"));
        let Some(path) = (self.picker.0)(&suggested) else {
            return;
        };
        let shown = shown_path(&path);
        match std::fs::write(&path, pdf) {
            Ok(()) => {
                self.form = None;
                self.note = Some((
                    NoteKind::Ok,
                    tf("cheques.printed", &[("voucher", voucher), ("path", &shown)]),
                ));
            }
            Err(e) => {
                self.form_error = Some(tf(
                    "cheques.not_written",
                    &[
                        ("voucher", voucher),
                        ("path", &shown),
                        ("error", &e.to_string()),
                    ],
                ));
            }
        }
    }

    fn close_form(&mut self) {
        self.form = None;
        self.form_error = None;
    }

    /// Reads this frame's keys; the screen never leaves on a key of its own.
    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        if self.form.is_some() {
            let (save, close) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::A),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                )
            });
            if close {
                self.close_form();
            } else if save && let Some(w) = worker {
                self.save(w);
            }
            return;
        }
        if ui.ctx().text_edit_focused() {
            return;
        }
        let (new, remove, layout, print, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::C),
                i.consume_key(Modifiers::ALT, Key::D),
                i.consume_key(Modifiers::COMMAND, Key::Enter),
                i.consume_key(Modifiers::COMMAND, Key::P),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if new {
            self.open_range();
        } else if layout {
            self.open_layout();
        } else if print {
            self.open_print();
        } else if remove && let Some(w) = worker {
            self.remove(w);
        }
        let count = self.books().len();
        if down && count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    fn draw_head(&mut self, ui: &mut Ui) {
        let (mut new, mut layout, mut print) = (false, false, false);
        page_head(ui, &t("cheques.title"), Some(&t("cheques.sub")), |ui| {
            print = button(
                ui,
                &t("cheques.btn.print"),
                Some("Ctrl+P"),
                ButtonKind::Secondary,
            )
            .clicked();
            layout = button(
                ui,
                &t("cheques.btn.layout"),
                Some("Ctrl+Enter"),
                ButtonKind::Secondary,
            )
            .clicked();
            new = button(
                ui,
                &t("cheques.btn.new"),
                Some("Alt+C"),
                ButtonKind::Secondary,
            )
            .clicked();
        });
        if new {
            self.open_range();
        } else if layout {
            self.open_layout();
        } else if print {
            self.open_print();
        }
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        self.draw_head(ui);
        if let Some((kind, text)) = &self.note {
            icon_note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let state = self.state.clone();
        let selected = self.selected;
        let mut clicked = None;
        let (mut save, mut close) = (false, false);
        split(
            ui,
            |ui| clicked = draw_left(ui, &state, selected),
            |ui| {
                card(ui, |ui| {
                    let focus = std::mem::take(&mut self.focus_first);
                    let error = self.form_error.clone();
                    match self.form.as_mut() {
                        Some(form) => (save, close) = draw_form(ui, form, error.as_deref(), focus),
                        None => draw_layouts(ui, &state),
                    }
                });
            },
        );
        if let Some(index) = clicked {
            self.selected = index;
        }
        if close {
            self.close_form();
        } else if save && let Some(w) = worker {
            self.save(w);
        }
    }
}

/// Reads the cheque books and the bank accounts' layouts.
fn read_all(api: &mut Api) -> Result<Read, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let name_of = |id: LedgerId| {
        books
            .masters
            .ledgers
            .get(&id)
            .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone())
    };
    let ranges = api.cheque_ranges().map_err(|e| e.to_string())?;
    let rows = ranges
        .iter()
        .map(|r| BookRow {
            bank: r.bank,
            bank_name: name_of(r.bank),
            name: r.name.clone(),
            from: r.from,
            to: r.to,
            leaves: r.leaves(),
        })
        .collect();
    let mut banks = Vec::new();
    for (id, name) in crate::shell::navigate::bank_accounts(&books) {
        let layout = stored_layout(api, id).map_err(|e| e.to_string())?;
        banks.push(BankRow {
            bank: id,
            name,
            layout,
        });
    }
    Ok(Read { books: rows, banks })
}

/// The one ledger named `name`, or why there is none.
fn ledger_named(api: &Api, name: &str) -> Result<LedgerId, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let named: Vec<LedgerId> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.name == name)
        .map(|l| l.id)
        .collect();
    match named.as_slice() {
        [one] => Ok(*one),
        [] => Err(tf("cheques.err.no_ledger", &[("name", name)])),
        [_, _, ..] => Err(tf(
            "cheques.err.many_ledgers",
            &[("count", &named.len().to_string()), ("name", name)],
        )),
    }
}

/// The API's answer to a change: `Err` with its reason when it was refused or failed.
fn refusal(answer: Result<Outcome<()>, String>) -> Result<(), String> {
    match answer {
        Ok(Outcome::Value(())) => Ok(()),
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => Err(e),
    }
}

/// Sets the range `from` to `to` named `name` on the bank ledger named `bank`.
fn add_range(api: &mut Api, bank: &str, from: u64, to: u64, name: &str) -> Result<(), String> {
    let id = ledger_named(api, bank)?;
    let range = ChequeRange::new(id, from, to, name).map_err(|e| e.to_string())?;
    refusal(api.add_cheque_range(range).map_err(|e| e.to_string()))
}

/// Prints the cheque of the one voucher numbered `number` on its bank's layout.
fn print(api: &Api, number: &str) -> Result<Vec<u8>, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let named: Vec<_> = books
        .vouchers
        .values()
        .filter(|v| v.number.as_deref() == Some(number))
        .map(|v| v.id)
        .collect();
    let id = match named.as_slice() {
        [one] => *one,
        [] => return Err(tf("cheques.err.no_voucher", &[("number", number)])),
        [_, _, ..] => {
            return Err(tf(
                "cheques.err.many_vouchers",
                &[("count", &named.len().to_string()), ("number", number)],
            ));
        }
    };
    match api.print_cheque(id, None).map_err(|e| e.to_string())? {
        Outcome::Value(doc) => Ok(doc.pdf),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// The form filled from `layout`, the stored layout of `bank`.
fn layout_form(bank: &str, layout: &ChequeLayout) -> LayoutForm {
    macro_rules! spot {
        ($s:expr) => {
            [
                $s.x_mm.to_string(),
                $s.y_mm.to_string(),
                $s.width_mm.to_string(),
            ]
        };
    }
    LayoutForm {
        bank: bank.to_owned(),
        width: layout.width_mm.to_string(),
        height: layout.height_mm.to_string(),
        spots: [
            spot!(layout.date),
            spot!(layout.payee),
            spot!(layout.amount_words),
            spot!(layout.amount_figures),
        ],
    }
}

/// The layout the form gives, as the TOML the API stores; `None` when every field is empty (the
/// layout is cleared). The engine checks that each position lies on the cheque.
///
/// # Errors
/// The reason when a field is not a whole number of millimetres, or some fields are empty.
pub fn layout_toml(form: &LayoutForm) -> Result<Option<String>, String> {
    let mut fields: Vec<&str> = vec![form.width.trim(), form.height.trim()];
    fields.extend(form.spots.iter().flatten().map(|s| s.trim()));
    if fields.iter().all(|f| f.is_empty()) {
        return Ok(None);
    }
    let mm: Vec<u16> = fields
        .iter()
        .map(|f| f.parse::<u16>())
        .collect::<Result<_, _>>()
        .map_err(|_| t("cheques.err.mm"))?;
    let [width, height, d @ ..] = mm.as_slice() else {
        return Err(t("cheques.err.mm"));
    };
    let spots: Vec<String> = d
        .chunks(3)
        .map(|c| match c {
            [x, y, w] => Ok(format!("{{ x_mm = {x}, y_mm = {y}, width_mm = {w} }}")),
            _ => Err(t("cheques.err.mm")),
        })
        .collect::<Result<_, _>>()?;
    let [date, payee, words, figures] = spots.as_slice() else {
        return Err(t("cheques.err.mm"));
    };
    Ok(Some(format!(
        "width_mm = {width}\nheight_mm = {height}\ndate = {date}\npayee = {payee}\namount_words = {words}\namount_figures = {figures}\n"
    )))
}

/// The left of the page: the cheque books, or the note saying there are none. Returns the row
/// clicked, when one was.
fn draw_left(ui: &mut Ui, state: &ChequesState, selected: usize) -> Option<usize> {
    let read = match state {
        ChequesState::Loading => {
            // The list is on its way: lines to come, never a count (s28).
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("cheques.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
            return None;
        }
        ChequesState::Failed(why) => {
            icon_note(ui, NoteKind::Bad, &tf("cheques.failed", &[("why", why)]));
            return None;
        }
        ChequesState::Ready(read) => read,
    };
    if read.books.is_empty() {
        icon_note(ui, NoteKind::Warn, &t("cheques.empty"));
        return None;
    }
    let mut clicked = None;
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let head = [
            t("cheques.col.bank"),
            t("cheques.col.book"),
            t("cheques.col.from"),
            t("cheques.col.to"),
            t("cheques.col.leaves"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let cells = read
            .books
            .iter()
            .map(|b| {
                vec![
                    mock_table::text_owned(b.bank_name.clone()),
                    mock_table::text_owned(b.name.clone()),
                    mock_table::text_owned(b.from.to_string()),
                    mock_table::text_owned(b.to.to_string()),
                    mock_table::text_owned(b.leaves.to_string()),
                ]
            })
            .collect();
        let (_, lines) =
            mock_table::table_rows(ui, &BOOK_COLUMNS, Some(&head), cells, Some(selected));
        for (at, (line, b)) in lines.iter().zip(&read.books).enumerate() {
            let response = ui.interact(
                *line,
                ui.make_persistent_id(("cheque-book-row", at)),
                egui::Sense::click(),
            );
            a11y::name(
                ui,
                &response,
                egui::Role::Row,
                &format!("{} {}", b.bank_name, b.from),
            );
            if response.clicked() {
                clicked = Some(at);
            }
        }
    });
    clicked
}

/// The bank accounts with the size of their layouts, then the screen's keys as keycaps.
fn draw_layouts(ui: &mut Ui, state: &ChequesState) {
    title(ui, &t("cheques.layouts.title"));
    let banks: &[BankRow] = match state {
        ChequesState::Ready(read) => &read.banks,
        ChequesState::Loading | ChequesState::Failed(_) => &[],
    };
    let head = [t("cheques.col.bank"), t("cheques.col.layout")];
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    let rows = banks
        .iter()
        .map(|b| {
            let layout = match &b.layout {
                Ok(StoredLayout::Set(l)) => mock_table::text_owned(tf(
                    "cheques.layouts.size",
                    &[
                        ("width", &l.width_mm.to_string()),
                        ("height", &l.height_mm.to_string()),
                    ],
                )),
                Ok(StoredLayout::NotSet) => mock_table::muted_owned(t("cheques.layouts.not_set")),
                Err(why) => mock_table::muted_owned(why.clone()),
            };
            vec![mock_table::text_owned(b.name.clone()), layout]
        })
        .collect();
    mock_table::table(ui, &[Width::Rest, Width::Fixed(115.0)], Some(&head), rows);
    ui.add_space(8.0);
    let keys = [
        ("Alt+C", "cheques.key.new"),
        ("Alt+D", "cheques.key.remove"),
        ("Ctrl+Enter", "cheques.key.layout"),
        ("Ctrl+P", "cheques.key.print"),
    ];
    let rows = keys
        .iter()
        .map(|(key, what)| {
            let key = *key;
            let cap: mock_table::Cell<'_> = Box::new(move |ui: &mut Ui| {
                keycap(ui, key);
            });
            vec![cap, mock_table::muted_owned(t(what))]
        })
        .collect();
    mock_table::table(ui, &[Width::Fixed(97.0), Width::Rest], None, rows);
}

/// A note over the whole width with the mock's icon at its left: a check on a success, the
/// warning triangle on a warning or a refusal.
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

/// A single-line text edit sized as the mock's inputs: the input font, centred, field height.
fn one_line(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .font(egui::FontId::proportional(TEXT_INPUT))
        .align(egui::Align2::LEFT_CENTER)
        .min_size(egui::vec2(0.0, FIELD_HEIGHT))
}

/// One labelled single-line field with an optional hint under it.
fn field(ui: &mut Ui, label: &str, text: &mut String, hint: Option<&str>, focus: bool) {
    let tk = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(tk.text_2));
    let response = a11y::text_edit(
        ui,
        label,
        one_line(text).desired_width(ui.available_width()),
    );
    if focus {
        response.request_focus();
    }
    if let Some(hint) = hint {
        ui.label(RichText::new(hint).size(TEXT_META).color(tk.text_3));
    }
    ui.add_space(10.0);
}

/// The open form; returns whether its primary button and Close were clicked.
fn draw_form(ui: &mut Ui, form: &mut Form, error: Option<&str>, focus: bool) -> (bool, bool) {
    let primary = match form {
        Form::Range(f) => {
            title(ui, &t("cheques.range.title"));
            draw_range_fields(ui, f, focus);
            t("cheques.btn.save")
        }
        Form::Layout(f) => {
            title(ui, &t("cheques.layout.title"));
            draw_layout_fields(ui, f, focus);
            t("cheques.btn.save")
        }
        Form::Print(f) => {
            title(ui, &t("cheques.print.title"));
            field(
                ui,
                &t("cheques.print.voucher"),
                &mut f.voucher,
                Some(&t("cheques.hint.voucher")),
                focus,
            );
            t("cheques.btn.print_now")
        }
    };
    if let Some(error) = error {
        icon_note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let (mut save, mut close) = (false, false);
    ui.horizontal(|ui| {
        save = button(ui, &primary, Some("Ctrl+A"), ButtonKind::Primary).clicked();
        close = button(
            ui,
            &t("cheques.btn.close"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked();
    });
    (save, close)
}

fn draw_range_fields(ui: &mut Ui, f: &mut RangeForm, focus: bool) {
    field(
        ui,
        &t("cheques.range.bank"),
        &mut f.bank,
        Some(&t("cheques.hint.bank")),
        false,
    );
    field(
        ui,
        &t("cheques.range.from"),
        &mut f.from,
        Some(&t("cheques.hint.from")),
        focus,
    );
    field(
        ui,
        &t("cheques.range.to"),
        &mut f.to,
        Some(&t("cheques.hint.to")),
        false,
    );
    field(
        ui,
        &t("cheques.range.name"),
        &mut f.name,
        Some(&t("cheques.hint.name")),
        false,
    );
}

fn draw_layout_fields(ui: &mut Ui, f: &mut LayoutForm, focus: bool) {
    field(
        ui,
        &t("cheques.range.bank"),
        &mut f.bank,
        Some(&t("cheques.hint.bank")),
        false,
    );
    ui.columns(2, |cols| {
        if let [left, right] = cols {
            field(left, &t("cheques.layout.width"), &mut f.width, None, focus);
            field(
                right,
                &t("cheques.layout.height"),
                &mut f.height,
                None,
                false,
            );
        }
    });
    let head = [
        t("cheques.layout.col.what"),
        t("cheques.layout.col.x"),
        t("cheques.layout.col.y"),
        t("cheques.layout.col.w"),
    ];
    let names = [head[1].clone(), head[2].clone(), head[3].clone()];
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    let rows = f
        .spots
        .iter_mut()
        .zip(SPOT_LABELS)
        .map(|(spot, label)| {
            let label = t(label);
            let mut row: Vec<mock_table::Cell<'_>> = vec![mock_table::text_owned(label.clone())];
            for (value, column) in spot.iter_mut().zip(&names) {
                let name = format!("{label}, {}", column.to_lowercase());
                row.push(Box::new(move |ui: &mut Ui| {
                    a11y::text_edit(ui, &name, one_line(value).desired_width(60.0));
                }));
            }
            row
        })
        .collect();
    mock_table::table(ui, &SPOT_COLUMNS, Some(&head), rows);
    ui.add_space(8.0);
    let tk = tokens(ui);
    ui.add(
        egui::Label::new(
            RichText::new(t("cheques.hint.layout"))
                .size(TEXT_META)
                .color(tk.text_3),
        )
        .wrap(),
    );
    ui.add_space(10.0);
}

impl Screen for ChequesScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("cheques.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("cheques.sub"))
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        match &self.form {
            Some(Form::Range(_)) => t("cheques.range.title"),
            Some(Form::Layout(_)) => t("cheques.layout.title"),
            Some(Form::Print(_)) => t("cheques.print.title"),
            None => t("cheques.title"),
        }
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        match &self.form {
            Some(form) => {
                let primary = match form {
                    Form::Range(_) | Form::Layout(_) => t("cheques.kb.save"),
                    Form::Print(_) => t("cheques.kb.print_now"),
                };
                vec![
                    KeyHint::new("Ctrl+A", primary),
                    KeyHint::new("Tab", t("cheques.kb.next")),
                    KeyHint::new("Esc", t("cheques.kb.close")),
                ]
            }
            None => vec![
                KeyHint::new("J / K", t("cheques.kb.move")),
                KeyHint::new("Alt+C", t("cheques.kb.new")),
                KeyHint::new("Alt+D", t("cheques.kb.remove")),
                KeyHint::new("Ctrl+Enter", t("cheques.kb.layout")),
                KeyHint::new("Ctrl+P", t("cheques.kb.print")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.books()
            .get(self.selected)
            .map(|b| format!("{} {}", b.bank_name, b.from))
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
            .show(ui, |ui| {
                self.draw(ui, worker);
            });
        ScreenAction::Stay
    }
}
