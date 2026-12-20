//! The Rule 42 reversal of input credit for a month and for the financial year (round s95), opened
//! from the GSTR-3B tab with Alt+R, laid out as the mock's `gst.rule42-month` and
//! `gst.rule42-year` states (`design/mock-v2/index.html`).
//!
//! Every figure is the engine's ([`ledgerly_api::Api::rule42_month`] and
//! [`ledgerly_api::Api::rule42_year`]); the screen adds nothing up. What the books cannot know,
//! the credit on inputs used for one purpose only, is typed in the form (E) and kept by
//! [`ledgerly_api::Api::set_rule42_marks`]. The notes the engine returns are all shown.

use egui::Ui;
use ledgerly_api::{
    Api, Gstr3bTaxAmounts, Rule42Marks, Rule42Month, Rule42Note, Rule42Year, Rule42YearRow,
};
use ledgerly_core::{FinancialYear, Gstin, Outcome, Paise, Period, StateCode};

use crate::i18n::Tr;
use crate::screens::home::draw::title;
use crate::screens::wire::{Done, Latest, unsupported_text};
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

/// An amount typed as `1,000.50`: digits, commas and at most two decimals. `None` for anything
/// else, and for a negative amount.
fn parse_rupees(text: &str) -> Option<Paise> {
    let cleaned: String = text.chars().filter(|c| *c != ',' && *c != ' ').collect();
    let (whole, fraction) = match cleaned.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (cleaned.as_str(), ""),
    };
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if fraction.len() > 2
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !fraction.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let rupees: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let paise: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()?.checked_mul(10)?,
        _ => fraction.parse().ok()?,
    };
    Some(Paise::new(rupees.checked_mul(100)?.checked_add(paise)?))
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
                match parse_rupees(text) {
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

/// The Rule 42 screen.
pub struct Rule42Screen {
    gstin: Gstin,
    state: StateCode,
    period: Period,
    view: View,
    feed: Rule42Feed,
    call: Latest<Rule42Feed>,
    wanted: Option<Wanted>,
    form: Option<MarksForm>,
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
            call: Latest::default(),
            wanted: Some(Wanted::Fetch),
            form: None,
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
        if let Rule42Feed::Month(m) = &self.feed {
            self.form = Some(MarksForm::from_marks(&m.marks));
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
            self.call.start(worker, move |api| {
                if let Wanted::Save(marks) = wanted {
                    match api.set_rule42_marks(period.from(), marks) {
                        Ok(Outcome::Value(())) => crate::shell::submit::note_changed(),
                        Ok(Outcome::Unsupported(u)) => {
                            return Rule42Feed::Unsupported(unsupported_text(&u));
                        }
                        Err(e) => return Rule42Feed::Failed(e.to_string()),
                    }
                }
                fetch(api, &gstin, period, view)
            });
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => self.feed = feed,
            Some(Done::Lost) => self.feed = Rule42Feed::Failed(self.tr.t("rule42.lost")),
            None => {}
        }
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        let what = match self.view {
            View::Month => format!(
                "{} to {}",
                crate::ui::format::date_in(self.period.from(), tr),
                crate::ui::format::date_in(self.period.to(), tr)
            ),
            View::Year => FinancialYear::containing(self.period.from())
                .map(FinancialYear::label)
                .unwrap_or_default(),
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

    fn apply(&mut self, cmd: Cmd) -> ScreenAction {
        match cmd {
            Cmd::Back if self.form.is_some() => self.form = None,
            Cmd::Back => return ScreenAction::Pop,
            Cmd::Switch if self.form.is_none() => self.switch_view(),
            Cmd::Edit if self.form.is_none() => self.open_form(),
            Cmd::Save => self.save_form(),
            Cmd::Switch | Cmd::Edit => {}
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
                    for text in row.iter_mut() {
                        ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
                    }
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.checkbox(&mut form.partly, tr.t("rule42.form.partly"));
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

fn draw_notes(ui: &mut Ui, notes: &[Rule42Note], tr: &Tr) {
    for n in notes {
        note(ui, NoteKind::Info, &note_text(*n, tr));
    }
}

/// The words of a note the engine returned.
fn note_text(n: Rule42Note, tr: &Tr) -> String {
    match n {
        Rule42Note::NothingMarked => tr.t("rule42.note.nothing_marked"),
        Rule42Note::ExclusiveCreditLeftOut => tr.t("rule42.note.exclusive_left_out"),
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
    draw_notes(ui, &m.notes, tr);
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
                    heads_sum(row.total),
                    row.exempt_turnover,
                    row.total_turnover,
                    heads_sum(row.entered),
                ] {
                    ui.label(para_text(&crate::ui::format::amount(p), TEXT_BODY, text));
                }
                ui.end_row();
            }
        });
}

/// The four heads as one figure for the period list; a sum that overflows shows as nil there and
/// the per-head table above it carries the true figures.
fn heads_sum(a: Gstr3bTaxAmounts) -> Paise {
    heads_of(a)
        .into_iter()
        .try_fold(Paise::ZERO, Paise::checked_add)
        .unwrap_or(Paise::ZERO)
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
        });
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
        year_advice(ui, tr, y);
    });
    ui.add_space(10.0);
    crate::ui::card::card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        title(ui, &tr.t("rule42.year.periods"));
        year_rows_grid(ui, tr, &y.rows);
    });
    ui.add_space(10.0);
    draw_notes(ui, &y.notes, tr);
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
