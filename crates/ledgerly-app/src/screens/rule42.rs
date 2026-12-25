//! The Rule 42 reversal of input credit for a month and for the financial year (round s95), opened
//! from the GSTR-3B tab with Alt+R, laid out as the mock's `gst.rule42-month` and
//! `gst.rule42-year` states (`design/mock-v2/index.html`).
//!
//! Every figure is the engine's ([`ledgerly_api::Api::rule42_month`] and
//! [`ledgerly_api::Api::rule42_year`]); the screen adds nothing up. What the books cannot know,
//! the credit on inputs used for one purpose only, is typed in the form (E) and kept by
//! [`ledgerly_api::Api::set_rule42_marks_of`]. The notes the engine returns are all shown.

use egui::Ui;
use ledgerly_api::{
    Api, Gstr3bTaxAmounts, Rule42Marks, Rule42Month, Rule42Note, Rule42Year, Rule42YearRow,
};
use ledgerly_core::{FinancialYear, Gstin, Outcome, Paise, Period, StateCode};

use crate::i18n::Tr;
use crate::screens::home::draw::title;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::note::{NoteKind, note};
use crate::ui::{para, para_text, tokens};
use crate::{AppCtx, Screen, ScreenAction};

/// The month or the year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Rule 42(1) for the period of the GSTR-3B tab.
    Month,
    /// Rule 42(2) for the financial year of that period.
    Year,
}

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule42Feed {
    /// The first answer has not come.
    Loading,
    /// The working of the month.
    Month(Box<Rule42Month>),
    /// The working of the year.
    Year(Box<Rule42Year>),
    /// The engine does not support the working; the words say why.
    Unsupported(String),
    /// The call failed.
    Failed(String),
}

/// A call the screen is to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// Fetch the working of the view.
    Fetch,
    /// Keep the marks, then fetch.
    Save(Rule42Marks),
}

/// A key the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// Y: the other view.
    Switch,
    /// E: open the marks form.
    Edit,
    /// Ctrl+A: keep the marks typed.
    Save,
    /// Esc: close the form, or go back.
    Back,
    /// Ctrl+E: export the working as text.
    Export,
}

/// The heads in the order the screen shows them.
const HEAD_KEYS: [&str; 4] = [
    "voucher.rcm.head_igst",
    "voucher.rcm.head_cgst",
    "voucher.rcm.head_state",
    "voucher.rcm.head_cess",
];

/// The marks form: four tax heads for each of four kinds of credit, and the flag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MarksForm {
    /// T1, T2, T4 and the capital goods credit, each as four texts.
    fields: [[String; 4]; 4],
    /// The common credit is partly for non-business use.
    partly: bool,
    /// A field is not an amount.
    bad: bool,
    /// The form has just opened and the first field is to have the keyboard.
    fresh: bool,
}

fn heads_of(a: Gstr3bTaxAmounts) -> [Paise; 4] {
    [a.integrated, a.central, a.state_ut, a.cess]
}

fn amounts_of(heads: [Paise; 4]) -> Gstr3bTaxAmounts {
    let [integrated, central, state_ut, cess] = heads;
    Gstr3bTaxAmounts {
        integrated,
        central,
        state_ut,
        cess,
    }
}

/// An amount typed as the other forms take it (`12,34,567.00`); `None` for anything else and for
/// a negative amount.
fn parse_amount(text: &str) -> Option<Paise> {
    crate::screens::masters::parse_rupees("amount", text)
        .ok()
        .filter(|p| !p.is_negative())
}

fn field_text(p: Paise) -> String {
    if p.is_zero() {
        String::new()
    } else {
        crate::ui::format::amount(p)
    }
}

impl MarksForm {
    fn from_marks(marks: &Rule42Marks) -> Self {
        let sets = [
            marks.non_business,
            marks.exempt_only,
            marks.taxable_only,
            marks.capital_goods,
        ];
        let mut fields: [[String; 4]; 4] = Default::default();
        for (row, set) in fields.iter_mut().zip(sets) {
            for (slot, head) in row.iter_mut().zip(heads_of(set)) {
                *slot = field_text(head);
            }
        }
        Self {
            fields,
            partly: marks.partly_non_business,
            bad: false,
            fresh: true,
        }
    }

    /// The marks typed, or `None` (and the form says so) when a field is not an amount.
    fn marks(&mut self) -> Option<Rule42Marks> {
        self.bad = false;
        let mut sets = [Gstr3bTaxAmounts::default(); 4];
        for (set, row) in sets.iter_mut().zip(&self.fields) {
            let mut heads = [Paise::ZERO; 4];
            for (slot, text) in heads.iter_mut().zip(row) {
                if text.trim().is_empty() {
                    continue;
                }
                match parse_amount(text) {
                    Some(p) => *slot = p,
                    None => self.bad = true,
                }
            }
            *set = amounts_of(heads);
        }
        if self.bad {
            return None;
        }
        let [non_business, exempt_only, taxable_only, capital_goods] = sets;
        Some(Rule42Marks {
            non_business,
            exempt_only,
            taxable_only,
            capital_goods,
            partly_non_business: self.partly,
        })
    }
}

fn fetch(api: &mut Api, gstin: &Gstin, period: Period, view: View) -> Rule42Feed {
    match view {
        View::Month => match api.rule42_month(gstin, period) {
            Ok(Outcome::Value(m)) => Rule42Feed::Month(Box::new(m)),
            Ok(Outcome::Unsupported(u)) => Rule42Feed::Unsupported(unsupported_text(&u)),
            Err(e) => Rule42Feed::Failed(e.to_string()),
        },
        View::Year => match FinancialYear::containing(period.from()) {
            Ok(fy) => match api.rule42_year(gstin, fy) {
                Ok(Outcome::Value(y)) => Rule42Feed::Year(Box::new(y)),
                Ok(Outcome::Unsupported(u)) => Rule42Feed::Unsupported(unsupported_text(&u)),
                Err(e) => Rule42Feed::Failed(e.to_string()),
            },
            Err(e) => Rule42Feed::Failed(e.to_string()),
        },
    }
}

/// What a call came back with.
#[derive(Debug)]
struct Answer {
    feed: Rule42Feed,
    /// The marks the form opens with: the stored ones, or the typed ones that were refused.
    kept: Rule42Marks,
    stored: Rule42Marks,
    /// Why the signed-in user may not write the working to a file, if so.
    export_refused: Option<String>,
}

/// The Rule 42 screen.
pub struct Rule42Screen {
    gstin: Gstin,
    state: StateCode,
    period: Period,
    view: View,
    feed: Rule42Feed,
    /// The marks kept for the period, so the form opens with them even when the working refuses.
    kept: Rule42Marks,
    /// The marks stored when they were last read; `kept` holds the typed ones after a refusal.
    stored: Rule42Marks,
    /// `stored` when the form opened.
    opened: Rule42Marks,
    /// Why the signed-in user may not write the working to a file, if so.
    export_refused: Option<String>,
    call: Latest<Answer>,
    wanted: Option<Wanted>,
    form: Option<MarksForm>,
    notice: Option<String>,
    tr: Tr,
}

impl Rule42Screen {
    /// The screen for `gstin` in `state`, opened on the month or quarter `period`.
    #[must_use]
    pub fn new(gstin: Gstin, state: StateCode, period: Period) -> Self {
        Self {
            gstin,
            state,
            period,
            view: View::Month,
            feed: Rule42Feed::Loading,
            kept: Rule42Marks::default(),
            stored: Rule42Marks::default(),
            opened: Rule42Marks::default(),
            export_refused: None,
            call: Latest::default(),
            wanted: Some(Wanted::Fetch),
            form: None,
            notice: None,
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &Rule42Feed {
        &self.feed
    }

    /// The view on show.
    #[must_use]
    pub fn view(&self) -> View {
        self.view
    }

    /// Whether the marks form is open.
    #[must_use]
    pub fn form_open(&self) -> bool {
        self.form.is_some()
    }

    /// Whether an answer is on its way or wanted.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.call.is_pending() || self.wanted.is_some()
    }

    /// Y: shows the other view.
    pub fn switch_view(&mut self) {
        self.view = match self.view {
            View::Month => View::Year,
            View::Year => View::Month,
        };
        self.form = None;
        self.feed = Rule42Feed::Loading;
        self.wanted = Some(Wanted::Fetch);
    }

    /// E: opens the marks form with the marks kept for the month on show.
    pub fn open_form(&mut self) {
        if self.view != View::Month {
            return;
        }
        match &self.feed {
            // A working can refuse because of the marks (more than the credit in the books), so
            // the form still opens with what is kept. Marks that cannot be read open empty.
            Rule42Feed::Month(_) | Rule42Feed::Unsupported(_) => {
                self.opened = self.stored;
                self.form = Some(MarksForm::from_marks(&self.kept));
            }
            Rule42Feed::Loading | Rule42Feed::Year(_) | Rule42Feed::Failed(_) => {}
        }
    }

    /// Types `text` in the form's field of kind `row` (T1, T2, T4, capital goods) and tax head
    /// `head` (both counted from 0). Does nothing when the form is closed or the place is not
    /// one.
    pub fn type_in(&mut self, row: usize, head: usize, text: &str) {
        if let Some(form) = self.form.as_mut()
            && let Some(slot) = form.fields.get_mut(row).and_then(|r| r.get_mut(head))
        {
            text.clone_into(slot);
        }
    }

    /// Ctrl+A: keeps the marks typed; a field that is not an amount keeps the form open.
    pub fn save_form(&mut self) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        if let Some(marks) = form.marks() {
            self.wanted = Some(Wanted::Save(marks));
            self.form = None;
            self.feed = Rule42Feed::Loading;
        }
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if self.wanted.is_none() && self.call.is_stale() {
            self.wanted = Some(Wanted::Fetch);
        }
        if let Some(worker) = worker
            && let Some(wanted) = self.wanted.take()
        {
            let (gstin, period, view) = (self.gstin.clone(), self.period, self.view);
            let opened = self.opened;
            self.call.start(worker, move |api| {
                let from = period.from();
                if let Wanted::Save(marks) = wanted {
                    let saved = save_opened(
                        api,
                        "rule42.form.title",
                        &opened,
                        |api| api.rule42_marks_of(Some(&gstin), from),
                        |api| api.set_rule42_marks_of(Some(&gstin), from, marks),
                    );
                    let refused = match saved {
                        Ok(Outcome::Value(())) => None,
                        Ok(Outcome::Unsupported(u)) => {
                            Some(Rule42Feed::Unsupported(unsupported_text(&u)))
                        }
                        Err(e) => Some(Rule42Feed::Failed(e)),
                    };
                    if let Some(feed) = refused {
                        return Answer {
                            feed,
                            kept: marks,
                            stored: api.rule42_marks_of(Some(&gstin), from).unwrap_or(opened),
                            export_refused: None,
                        };
                    }
                    crate::shell::submit::note_changed();
                }
                match api.rule42_marks_of(Some(&gstin), from) {
                    Ok(kept) => Answer {
                        feed: fetch(api, &gstin, period, view),
                        kept,
                        stored: kept,
                        export_refused: super::export_refusal(api),
                    },
                    Err(e) => Answer {
                        feed: Rule42Feed::Failed(e.to_string()),
                        kept: Rule42Marks::default(),
                        stored: Rule42Marks::default(),
                        export_refused: None,
                    },
                }
            });
        }
        match self.call.poll() {
            Some(Done::Ready(answer)) => {
                self.feed = answer.feed;
                self.export_refused = answer.export_refused;
                self.kept = answer.kept;
                self.stored = answer.stored;
            }
            Some(Done::Lost) => self.feed = Rule42Feed::Failed(self.tr.t("rule42.lost")),
            None => {}
        }
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        let what = match self.view {
            View::Month => tr.tf(
                "rule42.subtitle_range",
                &[
                    ("from", &crate::ui::format::date_in(self.period.from(), tr)),
                    ("to", &crate::ui::format::date_in(self.period.to(), tr)),
                ],
            ),
            View::Year => FinancialYear::containing(self.period.from())
                .ok()
                .map_or_default(FinancialYear::label),
        };
        tr.tf(
            "rule42.subtitle",
            &[
                ("gstin", self.gstin.as_str()),
                ("state", self.state.name()),
                ("what", &what),
            ],
        )
    }

    /// Asks where to save the working's text and writes it there, as the CMP-08 screen does.
    /// Nothing is uploaded.
    fn export(&mut self) {
        let (text, name) = match &self.feed {
            Rule42Feed::Month(m) => (
                ledgerly_api::rule42_month_text(m),
                format!("rule42-{}-{}.txt", self.gstin.as_str(), self.period.from()),
            ),
            Rule42Feed::Year(y) => (
                ledgerly_api::rule42_year_text(y),
                format!(
                    "rule42-{}-{}.txt",
                    self.gstin.as_str(),
                    y.financial_year.label()
                ),
            ),
            Rule42Feed::Loading | Rule42Feed::Unsupported(_) | Rule42Feed::Failed(_) => {
                self.notice = Some(self.tr.t("rule42.export.nothing"));
                return;
            }
        };
        if let Some(why) = &self.export_refused {
            self.notice = Some(why.clone());
            return;
        }
        let Some(path) = crate::ui::dialogs::save_file(
            &self.tr.t("rule42.export.dialog"),
            Some(&name),
            &[("Text", &["txt"])],
        ) else {
            self.notice = Some(self.tr.t("rule42.export.cancelled"));
            return;
        };
        let shown = path.display().to_string();
        self.notice = Some(match std::fs::write(&path, text) {
            Ok(()) => self.tr.tf("rule42.export.saved", &[("path", &shown)]),
            Err(e) => self.tr.tf(
                "rule42.export.failed",
                &[("path", &shown), ("error", &e.to_string())],
            ),
        });
    }

    fn apply(&mut self, cmd: Cmd) -> ScreenAction {
        match cmd {
            Cmd::Back if self.form.is_some() => self.form = None,
            Cmd::Back => return ScreenAction::Pop,
            Cmd::Switch if self.form.is_none() => self.switch_view(),
            Cmd::Edit if self.form.is_none() => self.open_form(),
            Cmd::Save => self.save_form(),
            Cmd::Export if self.form.is_none() => self.export(),
            Cmd::Switch | Cmd::Edit | Cmd::Export => {}
        }
        ScreenAction::Stay
    }

    fn draw(&mut self, ui: &mut Ui) -> ScreenAction {
        let mut cmds = read_keys(ui, self.form.is_some());
        let subtitle = self.subtitle_text(&self.tr);
        crate::ui::page_head::page_head(ui, &self.tr.t("rule42.title"), Some(&subtitle), |_| {});
        egui::ScrollArea::vertical()
            .id_salt("rule42-body")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(form) = self.form.as_mut() {
                    draw_form(ui, &self.tr, form, &mut cmds);
                    return;
                }
                if let Some(text) = &self.notice {
                    note(ui, NoteKind::Info, text);
                }
                match &self.feed {
                    Rule42Feed::Loading => {
                        let dim = tokens(ui).text_3;
                        let _wait = para(ui, &self.tr.t("rule42.working"), TEXT_BODY, dim);
                    }
                    Rule42Feed::Month(m) => draw_month(ui, m, &self.tr),
                    Rule42Feed::Year(y) => draw_year(ui, y, &self.tr),
                    Rule42Feed::Unsupported(text) | Rule42Feed::Failed(text) => {
                        note(ui, NoteKind::Bad, text);
                    }
                }
            });
        let mut action = ScreenAction::Stay;
        for cmd in cmds {
            if matches!(self.apply(cmd), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        action
    }
}

/// Reads the screen's keys. With the form open only Ctrl+A and Esc are read; otherwise nothing is
/// read while a text field has the keyboard.
fn read_keys(ui: &Ui, form_open: bool) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let mut out = Vec::new();
    if form_open {
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::A) {
                out.push(Cmd::Save);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(Cmd::Back);
            }
        });
        return out;
    }
    if ctx.egui_wants_keyboard_input() {
        return out;
    }
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::COMMAND, Key::E) {
            out.push(Cmd::Export);
        }
        if i.consume_key(Modifiers::NONE, Key::Y) {
            out.push(Cmd::Switch);
        }
        if i.consume_key(Modifiers::NONE, Key::E) {
            out.push(Cmd::Edit);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
    });
    out
}

/// The form of the marks, in the place of the working.
fn draw_form(ui: &mut Ui, tr: &Tr, form: &mut MarksForm, cmds: &mut Vec<Cmd>) {
    let form_id = egui::Id::unique("rule42-marks-form");
    if crate::ui::form::keys(ui, form_id) == crate::ui::form::FormKey::PastLast {
        cmds.push(Cmd::Save);
    }
    if std::mem::take(&mut form.fresh) {
        crate::ui::form::focus_first(ui.ctx(), form_id);
    }
    let colour = tokens(ui).text_2;
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("rule42.form.title"));
        let _lead = para(ui, &tr.t("rule42.form.lead"), TEXT_BODY, colour);
        ui.add_space(8.0);
        egui::Grid::new("rule42-marks")
            .num_columns(5)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.label("");
                for key in HEAD_KEYS {
                    ui.label(para_text(&tr.t(key), TEXT_META, colour));
                }
                ui.end_row();
                for (row, key) in form.fields.iter_mut().zip([
                    "rule42.form.t1",
                    "rule42.form.t2",
                    "rule42.form.t4",
                    "rule42.form.capital",
                ]) {
                    ui.label(para_text(&tr.t(key), TEXT_BODY, colour));
                    for text in row {
                        let id = crate::ui::form::field_id(ui.ctx(), form_id.with(key));
                        let field = ui.add(crate::ui::form::line(text).id(id).desired_width(110.0));
                        crate::ui::form::register(
                            ui.ctx(),
                            form_id,
                            field.id,
                            crate::ui::form::Stop::Line,
                        );
                    }
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        crate::ui::form::check_box(ui, form_id, &tr.t("rule42.form.partly"), &mut form.partly);
        if form.bad {
            note(ui, NoteKind::Warn, &tr.t("rule42.form.bad"));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if button(
                ui,
                &tr.t("rule42.form.save"),
                Some("Ctrl+A"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                cmds.push(Cmd::Save);
            }
            if button(
                ui,
                &tr.t("rule42.form.cancel"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                cmds.push(Cmd::Back);
            }
        });
    });
}

/// One line of the step table: the label and the four heads.
fn step_row(ui: &mut Ui, label: &str, a: Gstr3bTaxAmounts) {
    let t = tokens(ui);
    ui.label(para_text(label, TEXT_BODY, t.text));
    for head in heads_of(a) {
        ui.label(para_text(
            &crate::ui::format::amount(head),
            TEXT_BODY,
            t.text,
        ));
    }
    ui.end_row();
}

fn step_head(ui: &mut Ui, tr: &Tr) {
    let colour = tokens(ui).text_3;
    ui.label("");
    for key in HEAD_KEYS {
        ui.label(para_text(&tr.t(key), TEXT_META, colour));
    }
    ui.end_row();
}

fn draw_notes(ui: &mut Ui, notes: &[Rule42Note], left_out: &[Period], tr: &Tr) {
    for n in notes {
        note(ui, NoteKind::Info, &note_text(*n, left_out, tr));
    }
}

/// The words of a note the engine returned.
fn note_text(n: Rule42Note, left_out: &[Period], tr: &Tr) -> String {
    match n {
        Rule42Note::NothingMarked => tr.t("rule42.note.nothing_marked"),
        Rule42Note::ExclusiveCreditReversed => tr.t("rule42.note.exclusive_reversed"),
        Rule42Note::EarlierTurnover(p) => tr.tf(
            "rule42.note.earlier_turnover",
            &[
                ("from", &crate::ui::format::date_in(p.from(), tr)),
                ("to", &crate::ui::format::date_in(p.to(), tr)),
            ],
        ),
        Rule42Note::NoExemptSupply => tr.t("rule42.note.no_exempt"),
        Rule42Note::NothingToReverse => tr.t("rule42.note.nothing_to_reverse"),
        Rule42Note::SpecialSuppliesNotSeparated => tr.t("rule42.note.special_supplies"),
        Rule42Note::YearNotOver => tr.t("rule42.note.year_not_over"),
        Rule42Note::PeriodsLeftOut => {
            let names: Vec<String> = left_out
                .iter()
                .map(|p| {
                    format!(
                        "{} - {}",
                        crate::ui::format::date_in(p.from(), tr),
                        crate::ui::format::date_in(p.to(), tr)
                    )
                })
                .collect();
            tr.tf("rule42.note.left_out", &[("periods", &names.join("; "))])
        }
    }
}

fn turnover_line(ui: &mut Ui, tr: &Tr, exempt: Paise, total: Paise) {
    let line = tr.tf(
        "rule42.turnover",
        &[
            ("e", &crate::ui::format::amount(exempt)),
            ("f", &crate::ui::format::amount(total)),
        ],
    );
    let colour = tokens(ui).text;
    let _turnover = para(ui, &line, TEXT_BODY, colour);
}

/// The step table of the rule: T, T1 to T4, C1, C2, D1, D2, C3 and the reversal.
fn steps_grid(ui: &mut Ui, tr: &Tr, id: &str, m: &Rule42Month) {
    egui::Grid::new(id)
        .num_columns(5)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            step_head(ui, tr);
            step_row(ui, &tr.t("rule42.step.t"), m.total);
            step_row(ui, &tr.t("rule42.step.t1"), m.marks.non_business);
            step_row(ui, &tr.t("rule42.step.t2"), m.marks.exempt_only);
            step_row(ui, &tr.t("rule42.step.t3"), m.blocked);
            step_row(ui, &tr.t("rule42.step.t4"), m.marks.taxable_only);
            step_row(ui, &tr.t("rule42.step.c1"), m.steps.c1);
            step_row(ui, &tr.t("rule42.step.c2"), m.steps.c2);
            step_row(ui, &tr.t("rule42.step.d1"), m.steps.d1);
            step_row(ui, &tr.t("rule42.step.d2"), m.steps.d2);
            step_row(ui, &tr.t("rule42.step.c3"), m.steps.c3);
            step_row(ui, &tr.t("rule42.step.reversal"), m.steps.reversal);
            step_row(ui, &tr.t("rule42.step.to_reverse"), m.to_reverse);
            step_row(ui, &tr.t("rule42.step.entered"), m.entered);
            step_row(ui, &tr.t("rule42.step.still"), m.still_to_enter);
            if m.entered_over != Gstr3bTaxAmounts::default() {
                step_row(ui, &tr.t("rule42.step.over"), m.entered_over);
            }
        });
}

fn draw_month(ui: &mut Ui, m: &Rule42Month, tr: &Tr) {
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("rule42.month.title"));
        turnover_line(ui, tr, m.exempt_turnover, m.total_turnover);
        ui.add_space(8.0);
        steps_grid(ui, tr, "rule42-month-steps", m);
        ui.add_space(8.0);
        let colour = tokens(ui).text_2;
        let _how = para(ui, &tr.t("rule42.month.how"), TEXT_META, colour);
    });
    ui.add_space(10.0);
    draw_notes(ui, &m.notes, &[], tr);
}

fn year_rows_grid(ui: &mut Ui, tr: &Tr, rows: &[Rule42YearRow]) {
    let colour = tokens(ui).text_3;
    egui::Grid::new("rule42-year-rows")
        .num_columns(5)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for key in [
                "rule42.col.period",
                "rule42.col.t",
                "rule42.col.e",
                "rule42.col.f",
                "rule42.col.entered",
            ] {
                ui.label(para_text(&tr.t(key), TEXT_META, colour));
            }
            ui.end_row();
            for row in rows {
                let text = tokens(ui).text;
                let label = format!(
                    "{} - {}",
                    crate::ui::format::date_in(row.period.from(), tr),
                    crate::ui::format::date_in(row.period.to(), tr)
                );
                ui.label(para_text(&label, TEXT_BODY, text));
                for p in [
                    row.total_sum,
                    row.exempt_turnover,
                    row.total_turnover,
                    row.entered_sum,
                ] {
                    ui.label(para_text(&crate::ui::format::amount(p), TEXT_BODY, text));
                }
                ui.end_row();
            }
        });
}

/// The year's step table, with what the months reversed and what is left to enter.
fn year_grid(ui: &mut Ui, tr: &Tr, y: &Rule42Year) {
    let c = &y.annual.final_credit;
    egui::Grid::new("rule42-year-steps")
        .num_columns(5)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            step_head(ui, tr);
            step_row(ui, &tr.t("rule42.step.t"), y.inputs.total);
            step_row(ui, &tr.t("rule42.step.t1"), y.inputs.non_business);
            step_row(ui, &tr.t("rule42.step.t2"), y.inputs.exempt);
            step_row(ui, &tr.t("rule42.step.t3"), y.inputs.blocked);
            step_row(ui, &tr.t("rule42.step.t4"), y.inputs.taxable_only);
            step_row(ui, &tr.t("rule42.step.c1"), c.c1);
            step_row(ui, &tr.t("rule42.step.c2"), c.c2);
            step_row(ui, &tr.t("rule42.step.d1"), c.d1);
            step_row(ui, &tr.t("rule42.step.d2"), c.d2);
            step_row(ui, &tr.t("rule42.step.c3"), c.c3);
            step_row(ui, &tr.t("rule42.year.final"), c.reversal);
            step_row(ui, &tr.t("rule42.year.months"), y.reversed_in_months);
            step_row(ui, &tr.t("rule42.year.exclusive"), y.exclusive_credit);
            step_row(ui, &tr.t("rule42.year.exclusive_left"), y.exclusive_left);
            step_row(
                ui,
                &tr.t("rule42.year.compared"),
                y.annual.monthly_reversals,
            );
            if !y.in_progress {
                year_grid_after(ui, tr, y);
            }
        });
}

/// The rows of the year's table that exist once the year has ended.
fn year_grid_after(ui: &mut Ui, tr: &Tr, y: &Rule42Year) {
    step_row(ui, &tr.t("rule42.year.more"), y.annual.additional_reversal);
    step_row(ui, &tr.t("rule42.year.less"), y.annual.credit_to_reclaim);
    step_row(ui, &tr.t("rule42.year.entered_more"), y.entered_additional);
    step_row(ui, &tr.t("rule42.year.entered_less"), y.entered_reclaim);
    step_row(ui, &tr.t("rule42.year.left_more"), y.additional_left);
    step_row(ui, &tr.t("rule42.year.left_less"), y.reclaim_left);
    if y.additional_over != Gstr3bTaxAmounts::default() {
        step_row(ui, &tr.t("rule42.year.over_more"), y.additional_over);
    }
    if y.reclaim_over != Gstr3bTaxAmounts::default() {
        step_row(ui, &tr.t("rule42.year.over_less"), y.reclaim_over);
    }
}

/// What to do about the difference, and by when.
fn year_advice(ui: &mut Ui, tr: &Tr, y: &Rule42Year) {
    let none = Gstr3bTaxAmounts::default();
    let by = crate::ui::format::date_in(y.annual.last_return_period.to(), tr);
    let colour = tokens(ui).text;
    if y.annual.additional_reversal == none && y.annual.credit_to_reclaim == none {
        let _same = para(ui, &tr.t("rule42.year.same"), TEXT_BODY, colour);
        return;
    }
    if y.annual.additional_reversal != none {
        let line = tr.tf("rule42.year.advice_more", &[("by", &by)]);
        let _more = para(ui, &line, TEXT_BODY, colour);
    }
    if y.annual.credit_to_reclaim != none {
        let line = tr.tf("rule42.year.advice_less", &[("by", &by)]);
        let _less = para(ui, &line, TEXT_BODY, colour);
    }
    if let Some(from) = y.annual.interest_from {
        let line = tr.tf(
            "rule42.year.interest",
            &[("from", &crate::ui::format::date_in(from, tr))],
        );
        note(ui, NoteKind::Warn, &line);
    }
}

fn draw_year(ui: &mut Ui, y: &Rule42Year, tr: &Tr) {
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("rule42.year.title"));
        turnover_line(ui, tr, y.inputs.exempt_turnover, y.inputs.total_turnover);
        ui.add_space(8.0);
        year_grid(ui, tr, y);
        ui.add_space(8.0);
        if !y.in_progress {
            year_advice(ui, tr, y);
        }
    });
    ui.add_space(10.0);
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("rule42.year.periods"));
        year_rows_grid(ui, tr, &y.rows);
    });
    ui.add_space(10.0);
    draw_notes(ui, &y.notes, &y.left_out, tr);
}

impl Screen for Rule42Screen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("rule42.crumb")
    }

    fn page_title(&self, tr: &Tr) -> String {
        tr.t("rule42.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn sidebar_title(&self, tr: &Tr) -> String {
        tr.lit("GST returns")
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        tr.t("rule42.crumb")
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        if self.form.is_some() {
            return vec![
                KeyHint::new("Ctrl+A", tr.t("rule42.form.save")),
                KeyHint::new("Esc", tr.t("rule42.form.cancel")),
            ];
        }
        let switch = match self.view {
            View::Month => tr.t("rule42.key.year"),
            View::Year => tr.t("rule42.key.month"),
        };
        let mut hints = vec![KeyHint::new("Y", switch)];
        if self.view == View::Month {
            hints.push(KeyHint::new("E", tr.t("rule42.key.edit")));
        }
        hints.push(KeyHint::new("Ctrl+E", tr.t("rule42.export_text")));
        hints.push(KeyHint::new("Esc", tr.t("chrome.back")));
        hints
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        self.tick(ctx.api.as_ref());
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.draw(ui)
    }
}
