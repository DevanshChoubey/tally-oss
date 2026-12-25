//! The Schedule III heads screen (round s111): which line of the Schedule III statements each
//! group, ledger and stock group goes to (`ledgerly_reports::schedule3` has the form and its
//! source). Nothing has a head until the user chooses one, and the statements are not shown while
//! anything with a balance has none.
//!
//! One list: every group that holds ledgers, every ledger with a head of its own, every stock
//! group and the stock in none, and every part of a balance put under another head on a date.
//! Enter opens the row on the cursor, Alt+C chooses a head for any group or ledger, Alt+P states
//! the part of a ledger's balance under another head, Alt+D takes the open choice back, Ctrl+A
//! saves.

use egui::{Id, Key, Modifiers, RichText, Ui};
use ledgerly_api::schedule3_form::{Head, Mapping, Part, Statement, Target, statement_of};
use ledgerly_api::{Api, ApiError};
use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, FinancialYear, GroupId, LedgerId, Outcome};
use ledgerly_model::{Books, ReservedGroup};

use crate::i18n::{lit, t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::budgets::parse_rupees;
use crate::screens::currencies::refusal;
use crate::screens::home::draw::{split, title};
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::form::{self, FormKey, Stop};
use crate::ui::format::date as day;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head_with;
use crate::ui::pick::{self, PickOption};
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

const COLUMNS: [Width; 3] = [Width::Rest, Width::Fixed(150.0), Width::Rest];

/// What a row of the list is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A group, ledger or stock, with the head in force; `own` when it is its own choice and not
    /// that of a group above.
    Choice {
        /// What the head is of.
        target: Target,
        /// The head in force; `None` while unmapped.
        head: Option<Head>,
        /// Whether the choice was made for this target itself.
        own: bool,
    },
    /// A part of a ledger's balance on a date that stands under another head.
    Part {
        /// The ledger.
        ledger: LedgerId,
        /// The balance sheet date.
        on: Date,
        /// The part.
        part: Part,
    },
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The name of the group, ledger or stock group.
    pub name: String,
    /// What the row is about.
    pub kind: RowKind,
}

/// What one read of the screen brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// The rows, groups first.
    pub rows: Vec<Row>,
    /// Everything a head can be chosen for, with the statement it belongs to; `None` is stock.
    targets: Vec<(PickOption<Target>, Option<Statement>)>,
    /// The company's first financial year, for dates typed without a year.
    fy: FinancialYear,
}

/// Where the screen stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadsState {
    /// The heads are being read.
    Loading,
    /// They were read.
    Ready(Read),
    /// They could not be read.
    Failed(String),
}

/// The open form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadForm {
    /// Whether it states a part of a balance and not a head.
    pub part: bool,
    /// Whether it opened on a row, whose group, ledger and date then stay.
    pub altering: bool,
    /// The group, ledger or stock.
    pub target: Option<Target>,
    /// The head.
    pub head: Option<Head>,
    /// The balance sheet date of a part.
    pub on: String,
    /// The amount of a part, in rupees.
    pub amount: String,
}

/// What a save sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Head(Target, Option<Head>),
    Part(LedgerId, Date, Option<Part>),
}

/// The Schedule III heads screen.
#[derive(Debug)]
pub struct Schedule3HeadsScreen {
    state: HeadsState,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<HeadForm>,
    form_error: Option<String>,
    job: Latest<Result<(), String>>,
    note: Option<(NoteKind, String)>,
}

impl Default for Schedule3HeadsScreen {
    fn default() -> Self {
        Self::new()
    }
}

/// What the form's buttons or keys asked for this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    save: bool,
    close: bool,
    delete: bool,
}

impl Schedule3HeadsScreen {
    /// The screen, before it has read the heads.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: HeadsState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
            form: None,
            form_error: None,
            job: Latest::default(),
            note: None,
        }
    }

    /// Where the screen stands.
    #[must_use]
    pub fn state(&self) -> &HeadsState {
        &self.state
    }

    /// The rows, when they were read.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        match &self.state {
            HeadsState::Ready(read) => &read.rows,
            HeadsState::Loading | HeadsState::Failed(_) => &[],
        }
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut HeadForm> {
        self.form.as_mut()
    }

    /// Why the form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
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
                Done::Ready(Ok(read)) => HeadsState::Ready(read),
                Done::Ready(Err(why)) => HeadsState::Failed(why),
                Done::Lost => HeadsState::Failed(t("currencies.worker_stopped")),
            };
            let last = self.rows().len().saturating_sub(1);
            self.selected = self.selected.min(last);
        }
        if let Some(done) = self.job.poll() {
            match done {
                Done::Ready(Ok(())) => {
                    self.close_form();
                    self.note = Some((NoteKind::Ok, t("schedule3.saved")));
                }
                Done::Ready(Err(why)) => self.refuse(&why),
                Done::Lost => self.refuse(&t("currencies.worker_stopped")),
            }
            self.load.start(worker, read_all);
        }
    }

    fn refuse(&mut self, why: &str) {
        self.form_error = Some(tf("currencies.not_saved", &[("why", why)]));
    }

    fn close_form(&mut self) {
        self.form = None;
        self.form_error = None;
    }

    fn open(&mut self, ctx: &egui::Context, form: HeadForm) {
        self.form = Some(form);
        self.form_error = None;
        self.note = None;
        form::focus_first(ctx, form_id());
    }

    /// Enter: the row on the cursor.
    fn open_row(&mut self, ctx: &egui::Context) {
        let Some(row) = self.rows().get(self.selected) else {
            return;
        };
        let form = match &row.kind {
            RowKind::Choice { target, head, .. } => HeadForm {
                altering: true,
                target: Some(*target),
                head: *head,
                ..HeadForm::default()
            },
            RowKind::Part { ledger, on, part } => HeadForm {
                part: true,
                altering: true,
                target: Some(Target::Ledger(*ledger)),
                head: Some(part.head),
                on: format_entry_date(*on),
                amount: format_inr(part.amount),
            },
        };
        self.open(ctx, form);
    }

    /// The change the form asks for; with `delete`, its choice taken back.
    fn change(&self, delete: bool) -> Result<Change, String> {
        let (Some(form), HeadsState::Ready(read)) = (&self.form, &self.state) else {
            return Err(t("schedule3.err.target"));
        };
        let target = form.target.ok_or_else(|| t("schedule3.err.target"))?;
        let head = || form.head.ok_or_else(|| t("schedule3.err.head"));
        if !form.part {
            let head = if delete { None } else { Some(head()?) };
            return Ok(Change::Head(target, head));
        }
        let Target::Ledger(ledger) = target else {
            return Err(t("schedule3.err.ledger"));
        };
        let on = parse_entry_date(&form.on, read.fy).map_err(|e| e.to_string())?;
        let part = if delete {
            None
        } else {
            Some(Part {
                head: head()?,
                amount: parse_rupees(&form.amount)?,
            })
        };
        Ok(Change::Part(ledger, on, part))
    }

    /// What the screen last read of what `change` replaces.
    fn shown(&self, change: Change) -> Option<Row> {
        self.rows()
            .iter()
            .find(|r| match (&r.kind, change) {
                (RowKind::Choice { target, own, .. }, Change::Head(t, _)) => *own && *target == t,
                (RowKind::Part { ledger, on, .. }, Change::Part(l, d, _)) => {
                    *ledger == l && *on == d
                }
                (RowKind::Choice { .. }, Change::Part(..))
                | (RowKind::Part { .. }, Change::Head(..)) => false,
            })
            .cloned()
    }

    fn act(&mut self, asked: Asked, worker: Option<&ApiWorker>) {
        if asked.close {
            self.close_form();
            return;
        }
        let Some(worker) = worker.filter(|_| asked.save || asked.delete) else {
            return;
        };
        if self.job.is_pending() {
            return;
        }
        match self.change(asked.delete) {
            Ok(change) => {
                let opened = self.shown(change).map(|r| r.kind);
                self.form_error = None;
                self.job.start(worker, move |api: &mut Api| {
                    save(api, change, opened.as_ref())
                });
            }
            Err(why) => self.refuse(&why),
        }
    }

    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        if let Some(form) = &self.form {
            let altering = form.altering;
            // An open list keeps the first Esc for itself.
            let listing = pick::focused_list_open(ui.ctx());
            let past_last = form::keys(ui, form_id()) == FormKey::PastLast;
            let asked = ui.input_mut(|i| Asked {
                save: i.consume_key(Modifiers::COMMAND, Key::A) || past_last,
                close: !listing && i.consume_key(Modifiers::NONE, Key::Escape),
                delete: altering && i.consume_key(Modifiers::ALT, Key::D),
            });
            self.act(asked, worker);
            return;
        }
        if ui.ctx().text_edit_focused() {
            return;
        }
        let (new, part, open, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::C),
                i.consume_key(Modifiers::ALT, Key::P),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
            )
        });
        if new || part {
            self.open_new(ui.ctx(), part);
        } else if open {
            self.open_row(ui.ctx());
        }
        if down {
            let last = self.rows().len().saturating_sub(1);
            self.selected = self.selected.saturating_add(1).min(last);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    fn open_new(&mut self, ctx: &egui::Context, part: bool) {
        let form = HeadForm {
            part,
            ..HeadForm::default()
        };
        self.open(ctx, form);
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        let (mut new, mut part) = (false, false);
        page_head_with(
            ui,
            &t("schedule3.title"),
            |ui| {
                let tk = tokens(ui);
                ui.set_max_width((ui.available_width() - 340.0).max(160.0));
                ui.add(
                    egui::Label::new(para_text(&t("schedule3.sub"), TEXT_BODY, tk.text_2)).wrap(),
                );
            },
            |ui| {
                let mut one =
                    |key: &str, cap| button(ui, &t(key), Some(cap), ButtonKind::Secondary);
                part = one("schedule3.btn.part", "Alt+P").clicked();
                new = one("schedule3.btn.head", "Alt+C").clicked();
            },
        );
        if new || part {
            self.open_new(ui.ctx(), part);
        }
        if let Some((kind, text)) = &self.note {
            note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let mut clicked = None;
        let mut asked = Asked::default();
        let (state, selected) = (&self.state, self.selected);
        let error = self.form_error.as_deref();
        let form = &mut self.form;
        split(
            ui,
            |ui| clicked = draw_rows(ui, state, selected),
            |ui| {
                card(ui, |ui| {
                    if let Some(form) = form.as_mut() {
                        asked = draw_form(ui, form, state, error);
                        return;
                    }
                    title(ui, &t("schedule3.about.title"));
                    let text = para_text(&t("schedule3.about"), TEXT_BODY, tokens(ui).text_2);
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

/// Saves `change` only while the books still have what the screen showed.
fn save(api: &mut Api, change: Change, opened: Option<&RowKind>) -> Result<(), String> {
    let now = move |api: &Api| -> Result<Option<RowKind>, ApiError> {
        let mapping = match api.schedule3_heads()? {
            Outcome::Value(mapping) => mapping,
            Outcome::Unsupported(_) => Mapping::default(),
        };
        Ok(match change {
            Change::Head(target, _) => mapping.heads.get(&target).map(|head| RowKind::Choice {
                target,
                head: Some(*head),
                own: true,
            }),
            Change::Part(ledger, on, _) => {
                mapping.parts.get(&(ledger, on)).map(|part| RowKind::Part {
                    ledger,
                    on,
                    part: *part,
                })
            }
        })
    };
    save_opened(api, "schedule3.title", &opened.cloned(), now, move |api| {
        Ok(match change {
            Change::Head(target, head) => refusal(api.set_schedule3_head(target, head)),
            Change::Part(ledger, on, part) => refusal(api.set_schedule3_part(ledger, on, part)),
        })
    })?
}

fn read_all(api: &mut Api) -> Result<Read, String> {
    let outcome = api.schedule3_heads().map_err(|e| e.to_string())?;
    let mapping = match outcome {
        Outcome::Value(mapping) => mapping,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let fy = FinancialYear::containing(books.company.fy_start).map_err(|e| e.to_string())?;
    let stock = stock_targets(&books);
    let mut targets = Vec::new();
    for g in books.masters.groups.values() {
        // The stock has its own choices, and its ledgers are no line of the statement.
        if g.reserved == Some(ReservedGroup::StockInHand) {
            continue;
        }
        if let Some(statement) = statement_of(&books, Some(g.id)) {
            let mut option = PickOption::new(Target::Group(g.id), &g.name);
            option.quiet = t("schedule3.kind.group");
            targets.push((option, Some(statement)));
        }
    }
    for l in books.masters.ledgers.values() {
        if let Some(statement) = statement_of(&books, l.group) {
            let mut option = PickOption::new(Target::Ledger(l.id), &l.name);
            option.quiet = t("schedule3.kind.ledger");
            targets.push((option, Some(statement)));
        }
    }
    targets.extend(stock.iter().map(|(target, name)| {
        let mut option = PickOption::new(*target, name);
        option.quiet = t("schedule3.kind.stock");
        (option, None)
    }));
    Ok(Read {
        rows: rows_of(&books, &mapping, stock),
        targets,
        fy,
    })
}

/// The stock groups by name, then the stock in none.
fn stock_targets(books: &Books) -> Vec<(Target, String)> {
    let groups = books.masters.stock_groups.values();
    let mut out: Vec<(Target, String)> = groups
        .map(|g| (Target::StockGroup(g.id), g.name.clone()))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out.push((Target::AllStock, t("schedule3.all_stock")));
    out
}

fn rows_of(books: &Books, mapping: &Mapping, stock: Vec<(Target, String)>) -> Vec<Row> {
    let holds: std::collections::BTreeSet<GroupId> = books
        .masters
        .ledgers
        .values()
        .filter_map(|l| l.group)
        .collect();
    let mut rows = Vec::new();
    for g in books.masters.groups.values() {
        let target = Target::Group(g.id);
        let own = mapping.heads.contains_key(&target);
        if (own || holds.contains(&g.id))
            && g.reserved != Some(ReservedGroup::StockInHand)
            && statement_of(books, Some(g.id)).is_some()
        {
            rows.push(Row {
                name: g.name.clone(),
                kind: RowKind::Choice {
                    target,
                    head: mapping.of_group(books, g.id),
                    own,
                },
            });
        }
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    let ledger = |id: &LedgerId| books.masters.ledgers.get(id).map(|l| l.name.clone());
    for (target, head) in &mapping.heads {
        if let Target::Ledger(id) = target
            && let Some(name) = ledger(id)
        {
            let kind = RowKind::Choice {
                target: *target,
                head: Some(*head),
                own: true,
            };
            rows.push(Row { name, kind });
        }
    }
    for (target, name) in stock {
        let group = match target {
            Target::StockGroup(id) => Some(id),
            Target::Group(_) | Target::Ledger(_) | Target::AllStock => None,
        };
        rows.push(Row {
            name,
            kind: RowKind::Choice {
                target,
                head: mapping.of_stock(books, group),
                own: mapping.heads.contains_key(&target),
            },
        });
    }
    for ((id, on), part) in &mapping.parts {
        if let Some(name) = ledger(id) {
            let kind = RowKind::Part {
                ledger: *id,
                on: *on,
                part: *part,
            };
            rows.push(Row { name, kind });
        }
    }
    rows
}

/// The list, or the note in its place. Returns the row clicked, when one was.
fn draw_rows(ui: &mut Ui, state: &HeadsState, selected: usize) -> Option<usize> {
    let read = match state {
        HeadsState::Loading => {
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("schedule3.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
            return None;
        }
        HeadsState::Failed(why) => {
            note(ui, NoteKind::Bad, &tf("schedule3.failed", &[("why", why)]));
            return None;
        }
        HeadsState::Ready(read) => read,
    };
    let mut clicked = None;
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let head = [
            t("schedule3.col.name"),
            t("schedule3.col.kind"),
            t("schedule3.col.head"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let cells = read
            .rows
            .iter()
            .map(|r| {
                let (kind, line) = row_words(r);
                [r.name.clone(), kind, line]
                    .into_iter()
                    .map(mock_table::text_owned)
                    .collect()
            })
            .collect();
        let (_, lines) = mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(selected));
        for (at, (line, row)) in lines.iter().zip(&read.rows).enumerate() {
            let id = ui.make_persistent_id(("schedule3-row", at));
            let response = ui.interact(*line, id, egui::Sense::click());
            let (kind, words) = row_words(row);
            a11y::name(
                ui,
                &response,
                egui::Role::Row,
                &a11y::join(&[row.name.as_str(), &kind, &words]),
            );
            if response.clicked() {
                clicked = Some(at);
            }
        }
    });
    clicked
}

/// The second and third cells of a row.
fn row_words(row: &Row) -> (String, String) {
    match &row.kind {
        RowKind::Choice { target, head, own } => {
            let kind = t(match target {
                Target::Group(_) => "schedule3.kind.group",
                Target::Ledger(_) => "schedule3.kind.ledger",
                Target::StockGroup(_) | Target::AllStock => "schedule3.kind.stock",
            });
            let words = match (head, own) {
                (None, _) => t("schedule3.unmapped"),
                (Some(head), true) => lit(head.label()),
                (Some(head), false) => tf("schedule3.from_above", &[("head", &lit(head.label()))]),
            };
            (kind, words)
        }
        RowKind::Part { on, part, .. } => (
            tf("schedule3.part_on", &[("date", &day(*on))]),
            format!("{}: {}", lit(part.head.label()), format_inr(part.amount)),
        ),
    }
}

/// The form its fields are walked under ([`crate::ui::form`]).
fn form_id() -> Id {
    Id::unique("schedule3-head-form")
}

fn label(ui: &mut Ui, text: &str) {
    let ink = tokens(ui).text_2;
    ui.label(RichText::new(text).size(TEXT_META).color(ink));
}

fn text_line(ui: &mut Ui, key: &str, text: &mut String, hint_key: &str) {
    let name = t(key);
    label(ui, &name);
    let edit = form::line(text).desired_width(ui.available_width());
    let response = a11y::text_edit(ui, &name, edit);
    form::register(ui.ctx(), form_id(), response.id, Stop::Line);
    label(ui, &t(hint_key));
    ui.add_space(10.0);
}

fn pick_line<T: Copy + PartialEq>(
    ui: &mut Ui,
    key: &str,
    current: &mut Option<T>,
    options: &[PickOption<T>],
    empty_key: &str,
) {
    let name = t(key);
    label(ui, &name);
    let width = ui.available_width();
    let id = Id::unique(("schedule3-head", key));
    pick::pick(
        ui,
        form_id(),
        id,
        &name,
        width,
        current,
        options,
        &t(empty_key),
    );
    ui.add_space(10.0);
}

/// The heads that can be chosen for `target`, or every one of the Balance Sheet for a part.
fn heads_for(read: &Read, form: &HeadForm) -> Vec<PickOption<Head>> {
    let of = |head: &Head| match form.target {
        None => false,
        Some(target) => {
            let statement = read.targets.iter().find(|(o, _)| o.value == target);
            match statement.map(|(_, s)| *s) {
                Some(Some(statement)) => {
                    head.statement() == statement
                        && !(form.part && *head == Head::TradePayablesByClass)
                }
                Some(None) => Head::OF_STOCK.contains(head),
                None => false,
            }
        }
    };
    Head::ALL
        .into_iter()
        .filter(of)
        .map(|h| PickOption::new(h, lit(h.label())))
        .collect()
}

fn draw_form(ui: &mut Ui, f: &mut HeadForm, state: &HeadsState, error: Option<&str>) -> Asked {
    title(
        ui,
        &t(if f.part {
            "schedule3.btn.part"
        } else {
            "schedule3.btn.head"
        }),
    );
    let HeadsState::Ready(read) = state else {
        return Asked::default();
    };
    if f.altering {
        let named = read.targets.iter().find(|(o, _)| Some(o.value) == f.target);
        let name = named.map_or("", |(o, _)| o.name.as_str());
        ui.label(para_text(name, TEXT_BODY, tokens(ui).text));
        ui.add_space(10.0);
    } else {
        let options: Vec<PickOption<Target>> = read
            .targets
            .iter()
            .filter(|(o, statement)| {
                !f.part
                    || (matches!(o.value, Target::Ledger(_))
                        && *statement == Some(Statement::BalanceSheet))
            })
            .map(|(o, _)| o.clone())
            .collect();
        pick_line(
            ui,
            "schedule3.col.name",
            &mut f.target,
            &options,
            "schedule3.pick.target",
        );
    }
    if f.part {
        if f.altering {
            label(ui, &tf("schedule3.part_on", &[("date", &f.on)]));
            ui.add_space(10.0);
        } else {
            text_line(ui, "schedule3.on", &mut f.on, "schedule3.hint.on");
        }
    }
    let heads = heads_for(read, f);
    pick_line(
        ui,
        "schedule3.col.head",
        &mut f.head,
        &heads,
        "schedule3.pick.head",
    );
    if f.part {
        text_line(
            ui,
            "schedule3.amount",
            &mut f.amount,
            "schedule3.hint.amount",
        );
    }
    if let Some(error) = error {
        note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let mut asked = Asked::default();
    ui.horizontal(|ui| {
        let mut one = |key: &str, cap, kind| button(ui, &t(key), Some(cap), kind).clicked();
        asked.save = one("currencies.btn.save", "Ctrl+A", ButtonKind::Primary);
        asked.close = one("currencies.btn.close", "Esc", ButtonKind::Secondary);
        if f.altering {
            asked.delete = one("schedule3.kb.delete", "Alt+D", ButtonKind::Secondary);
        }
    });
    asked
}

impl Screen for Schedule3HeadsScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("schedule3.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("schedule3.sub"))
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        t(match &self.form {
            Some(f) if f.part => "schedule3.btn.part",
            Some(_) => "schedule3.btn.head",
            None => "schedule3.title",
        })
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        match &self.form {
            Some(f) => {
                let mut keys = vec![
                    KeyHint::new("Ctrl+A", t("currencies.kb.save")),
                    KeyHint::new("Tab", t("currencies.kb.next")),
                ];
                if f.altering {
                    keys.push(KeyHint::new("Alt+D", t("schedule3.kb.delete")));
                }
                keys.push(KeyHint::new("Esc", t("currencies.kb.close")));
                keys
            }
            None => vec![
                KeyHint::new("J / K", t("currencies.kb.move")),
                KeyHint::new("Enter", t("schedule3.kb.open")),
                KeyHint::new("Alt+C", t("schedule3.btn.head")),
                KeyHint::new("Alt+P", t("schedule3.btn.part")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.rows().get(self.selected).map(|r| r.name.clone())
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
