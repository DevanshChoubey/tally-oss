//! The Interest calculation screen (round s111): the interest settings of each ledger, which the
//! Interest Receivable and Payable and the Ledger Interest reports read. What each setting means
//! and where it comes from is in `ledgerly_model::InterestTerms` and `ledgerly_engine::interest`.
//!
//! One row for each ledger with settings. Alt+C opens a new one, Enter opens the row on the
//! cursor, Ctrl+A saves, Alt+D removes the settings. Enter moves from field to field
//! ([`crate::ui::form`]), and on the last one saves. Nothing is chosen for the user: a choice left
//! empty is asked for when the form is saved.

use egui::{Id, Key, Modifiers, RichText, Ui};
use ledgerly_api::{AnalysisKind, Api, InterestLedger, ReportKind};
use ledgerly_core::{Decimal, FinancialYear, LedgerId, Outcome, Rate};
use ledgerly_model::{
    InterestBalances, InterestBasis, InterestRate, InterestRounding, InterestRoundingMethod,
    InterestStyle, InterestTerms, RateStart,
};

use crate::i18n::{lit, t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::currencies::refusal;
use crate::screens::home::draw::{split, title};
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::shell::submit::save_opened;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::{card, card_flush};
use crate::ui::form::{self, FormKey, Stop};
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::pick::{self, PickOption};
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

const COLUMNS: [Width; 4] = [
    Width::Rest,
    Width::Fixed(110.0),
    Width::Fixed(170.0),
    Width::Fixed(130.0),
];

/// How many rates the form has room for; more when the ledger already has more.
const RATE_LINES: usize = 3;

/// What one read of the screen brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Read {
    /// The ledgers that can bear interest, by name.
    ledgers: Vec<InterestLedger>,
    /// The company's first financial year, for dates typed without a year.
    fy: FinancialYear,
}

/// One rate as the form has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RateLine {
    /// The percentage; empty when the line is not used.
    pub percent: String,
    /// The period it is for.
    pub style: Option<InterestStyle>,
    /// The date it starts, or the days after the due date; empty for a rate from the start.
    pub start: String,
}

/// The form's choices and typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InterestForm {
    /// The ledger; `None` until one is picked.
    pub ledger: Option<LedgerId>,
    /// What interest is worked out on.
    pub basis: Option<InterestBasis>,
    /// Which balances bear interest.
    pub balances: Option<InterestBalances>,
    /// Whether the starts of the rates are days after a bill's due date.
    pub after_due: bool,
    /// The rates.
    pub rates: Vec<RateLine>,
    /// Whether an amount added counts on its own day.
    pub count_day_added: bool,
    /// Whether an amount deducted counts on its own day.
    pub count_day_deducted: bool,
    /// The rounding: `Some(None)` for no rounding.
    pub rounding: Option<Option<InterestRoundingMethod>>,
    /// The amount to round to, in rupees.
    pub round_to: String,
    /// The bills without interest, a name in each. A name can have any mark in it, a comma too, so
    /// they are never put in one text; an empty one counts for nothing.
    pub free_bills: Vec<String>,
}

/// What a change brought back: the ledger's name and whether it was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Changed {
    name: String,
    deleted: bool,
    result: Result<(), String>,
}

/// The Interest calculation screen.
#[derive(Debug, Default)]
pub struct InterestScreen {
    read: Option<Read>,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<InterestForm>,
    /// The settings being altered as they were when the form opened; `None` for new ones.
    opened: Option<InterestTerms>,
    form_error: Option<String>,
    job: Latest<Changed>,
    note: Option<(NoteKind, String)>,
}

/// What the form's buttons were asked to do this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    save: bool,
    close: bool,
    delete: bool,
}

impl InterestScreen {
    /// The screen, before it has read the settings.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The ledgers with settings, by name.
    #[must_use]
    pub fn listed(&self) -> Vec<(&InterestLedger, &InterestTerms)> {
        self.read
            .iter()
            .flat_map(|read| &read.ledgers)
            .filter_map(|ledger| Some((ledger, ledger.terms.as_ref()?)))
            .collect()
    }

    /// The open form, if any.
    #[must_use]
    pub fn form(&self) -> Option<&InterestForm> {
        self.form.as_ref()
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut InterestForm> {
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
            match done {
                Done::Ready(Ok(read)) => self.read = Some(read),
                Done::Ready(Err(why)) => self.note = Some((NoteKind::Bad, why)),
                Done::Lost => self.note = Some((NoteKind::Bad, t("currencies.worker_stopped"))),
            }
            let count = self.listed().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
            self.load.start(worker, read_all);
        }
    }

    fn finish(&mut self, done: Done<Changed>) {
        match done {
            Done::Lost => self.note = Some((NoteKind::Bad, t("currencies.worker_stopped"))),
            Done::Ready(Changed {
                name,
                deleted,
                result: Ok(()),
            }) => {
                self.close_form();
                let key = if deleted {
                    "interest.deleted"
                } else {
                    "interest.saved"
                };
                self.note = Some((NoteKind::Ok, tf(key, &[("name", &name)])));
            }
            Done::Ready(Changed {
                result: Err(why), ..
            }) => self.form_error = Some(tf("currencies.not_saved", &[("why", &why)])),
        }
    }

    /// Alt+C: settings for a ledger that has none.
    fn open_new(&mut self, ctx: &egui::Context) {
        self.form = Some(InterestForm {
            rates: vec![RateLine::default(); RATE_LINES],
            ..InterestForm::default()
        });
        self.opened = None;
        self.form_error = None;
        form::focus_first(ctx, form_id());
    }

    /// Enter: the settings on the cursor.
    fn open_alter(&mut self, ctx: &egui::Context) {
        let row = self
            .listed()
            .get(self.selected)
            .map(|(ledger, terms)| (ledger.ledger, (*terms).clone()));
        if let Some((ledger, terms)) = row {
            self.form = Some(form_of(ledger, &terms));
            self.opened = Some(terms);
            self.form_error = None;
            form::focus_first(ctx, form_id());
        }
    }

    fn close_form(&mut self) {
        self.form = None;
        self.opened = None;
        self.form_error = None;
    }

    fn ledger_name(&self, id: LedgerId) -> String {
        self.read
            .iter()
            .flat_map(|read| &read.ledgers)
            .find(|l| l.ledger == id)
            .map_or_default(|l| l.name.clone())
    }

    fn save(&mut self, worker: &ApiWorker) {
        let (Some(form), Some(read)) = (&self.form, &self.read) else {
            return;
        };
        match terms_of(form, read.fy) {
            Ok((ledger, terms)) => self.send(worker, ledger, Some(terms)),
            Err(why) => self.form_error = Some(tf("currencies.not_saved", &[("why", &why)])),
        }
    }

    fn send(&mut self, worker: &ApiWorker, ledger: LedgerId, terms: Option<InterestTerms>) {
        let name = self.ledger_name(ledger);
        let opened = self.opened.clone();
        self.form_error = None;
        self.job.start(worker, move |api: &mut Api| {
            let now = |api: &Api| Ok(api.interest_terms()?.remove(&ledger));
            Changed {
                name,
                deleted: terms.is_none(),
                result: save_opened(api, "interest.title", &opened, now, |api| {
                    Ok(refusal(api.set_interest_terms(ledger, terms.as_ref())))
                })
                .flatten(),
            }
        });
    }

    fn act(&mut self, asked: Asked, worker: Option<&ApiWorker>) {
        if asked.close {
            self.close_form();
        } else if let Some(w) = worker.filter(|_| !self.job.is_pending()) {
            if asked.save {
                self.save(w);
            } else if asked.delete
                && self.opened.is_some()
                && let Some(ledger) = self.form.as_ref().and_then(|f| f.ledger)
            {
                self.send(w, ledger, None);
            }
        }
    }

    /// Reads this frame's keys; the screen never leaves on a key of its own.
    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        if self.form.is_some() {
            // An open list keeps the first Esc for itself.
            let listing = pick::focused_list_open(ui.ctx());
            let past_last = form::keys(ui, form_id()) == FormKey::PastLast;
            let asked = ui.input_mut(|i| Asked {
                save: i.consume_key(Modifiers::COMMAND, Key::A) || past_last,
                close: !listing && i.consume_key(Modifiers::NONE, Key::Escape),
                delete: i.consume_key(Modifiers::ALT, Key::D),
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
            self.open_new(ui.ctx());
        } else if alter {
            self.open_alter(ui.ctx());
        }
        if down {
            let last = self.listed().len().saturating_sub(1);
            self.selected = self.selected.saturating_add(1).min(last);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// Draws the screen; `true` when the report was asked for.
    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) -> bool {
        let (mut new, mut report) = (false, false);
        page_head(ui, &t("interest.title"), Some(&t("interest.sub")), |ui| {
            new = button(
                ui,
                &t("interest.btn.new"),
                Some("Alt+C"),
                ButtonKind::Secondary,
            )
            .clicked();
            report = button(ui, &t("interest.btn.report"), None, ButtonKind::Secondary).clicked();
        });
        if new {
            self.open_new(ui.ctx());
        }
        if let Some((kind, text)) = &self.note {
            note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let mut clicked = None;
        let mut asked = Asked::default();
        let mut form = self.form.take();
        split(
            ui,
            |ui| clicked = self.draw_list(ui),
            |ui| {
                card(ui, |ui| {
                    if let (Some(form), Some(read)) = (form.as_mut(), &self.read) {
                        let error = self.form_error.as_deref();
                        asked = draw_form(ui, form, read, self.opened.is_some(), error);
                        return;
                    }
                    title(ui, &t("interest.about.title"));
                    let text = para_text(&t("interest.about"), TEXT_BODY, tokens(ui).text_2);
                    ui.add(egui::Label::new(text).wrap());
                });
            },
        );
        self.form = form;
        if let Some(index) = clicked {
            self.selected = index;
        }
        self.act(asked, worker);
        report
    }

    /// The ledgers with settings, or the note saying there are none. Returns the row clicked.
    fn draw_list(&self, ui: &mut Ui) -> Option<usize> {
        if self.read.is_none() {
            // What could not be read is said above; nothing more is on its way.
            if matches!(self.note, Some((NoteKind::Bad, _))) {
                return None;
            }
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("interest.title")),
                &[0.8, 0.62, 0.72],
            );
            return None;
        }
        let listed = self.listed();
        if listed.is_empty() {
            note(ui, NoteKind::Info, &t("interest.empty"));
            return None;
        }
        let mut clicked = None;
        card_flush(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let head = [
                t("interest.ledger"),
                t("interest.basis"),
                t("interest.rate"),
                t("interest.balances"),
            ];
            let head: Vec<&str> = head.iter().map(String::as_str).collect();
            let cells = listed
                .iter()
                .map(|(ledger, terms)| {
                    [
                        ledger.name.clone(),
                        basis_label(terms.basis),
                        rates_text(&terms.rates),
                        balances_label(terms.balances),
                    ]
                    .into_iter()
                    .map(mock_table::text_owned)
                    .collect()
                })
                .collect();
            let (_, lines) =
                mock_table::table_rows(ui, &COLUMNS, Some(&head), cells, Some(self.selected));
            for (at, (line, (ledger, _))) in lines.iter().zip(&listed).enumerate() {
                let id = ui.make_persistent_id(("interest-row", at));
                let response = ui.interact(*line, id, egui::Sense::click());
                a11y::name(ui, &response, egui::Role::Row, &ledger.name);
                if response.clicked() {
                    clicked = Some(at);
                }
            }
        });
        clicked
    }
}

fn read_all(api: &mut Api) -> Result<Read, String> {
    let ledgers = match api.interest_ledgers().map_err(|e| e.to_string())? {
        Outcome::Value(ledgers) => ledgers,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let fy = FinancialYear::containing(books.company.fy_start).map_err(|e| e.to_string())?;
    Ok(Read { ledgers, fy })
}

fn basis_label(basis: InterestBasis) -> String {
    t(match basis {
        InterestBasis::Balance => "interest.basis.balance",
        InterestBasis::Bills => "interest.basis.bills",
    })
}

fn balances_label(balances: InterestBalances) -> String {
    t(match balances {
        InterestBalances::All => "interest.balances.all",
        InterestBalances::Debit => "interest.balances.debit",
        InterestBalances::Credit => "interest.balances.credit",
    })
}

fn rounding_label(method: Option<InterestRoundingMethod>) -> String {
    t(match method {
        None => "interest.round.none",
        Some(InterestRoundingMethod::Normal) => "interest.round.normal",
        Some(InterestRoundingMethod::Upward) => "interest.round.upward",
        Some(InterestRoundingMethod::Downward) => "interest.round.downward",
    })
}

/// The first rate in words, and how many more there are.
fn rates_text(rates: &[InterestRate]) -> String {
    let Some(first) = rates.first() else {
        return String::new();
    };
    let one = format!(
        "{}% · {}",
        first.percent.0.normalize(),
        lit(first.style.label())
    );
    match rates.len().saturating_sub(1) {
        0 => one,
        more => tf(
            "interest.more_rates",
            &[("first", &one), ("count", &more.to_string())],
        ),
    }
}

/// The settings as the form shows them.
fn form_of(ledger: LedgerId, terms: &InterestTerms) -> InterestForm {
    let mut rates: Vec<RateLine> = terms
        .rates
        .iter()
        .map(|r| RateLine {
            percent: r.percent.0.normalize().to_string(),
            style: Some(r.style),
            start: match r.start {
                RateStart::Always => String::new(),
                RateStart::On(day) => format_entry_date(day),
                RateStart::PastDue(days) => days.to_string(),
            },
        })
        .collect();
    while rates.len() < RATE_LINES {
        rates.push(RateLine::default());
    }
    InterestForm {
        ledger: Some(ledger),
        basis: Some(terms.basis),
        balances: Some(terms.balances),
        after_due: terms
            .rates
            .iter()
            .any(|r| matches!(r.start, RateStart::PastDue(_))),
        rates,
        count_day_added: terms.count_day_added,
        count_day_deducted: terms.count_day_deducted,
        rounding: Some(terms.rounding.map(|r| r.method)),
        round_to: terms
            .rounding
            .map_or_default(|r| crate::ui::format::amount(r.limit)),
        free_bills: terms.free_bills.clone(),
    }
}

/// The rate of one line of the form; `None` for a line with nothing on it.
fn rate_of(
    line: &RateLine,
    after_due: bool,
    fy: FinancialYear,
) -> Result<Option<InterestRate>, String> {
    let (percent, start) = (line.percent.trim(), line.start.trim());
    if percent.is_empty() {
        return if start.is_empty() {
            Ok(None)
        } else {
            Err(t("interest.err.percent"))
        };
    }
    let percent: Decimal = percent.parse().map_err(|_| t("interest.err.percent"))?;
    let style = line.style.ok_or_else(|| t("interest.err.style"))?;
    let start = match (after_due, start.is_empty()) {
        (true, _) => RateStart::PastDue(start.parse().map_err(|_| t("interest.err.days"))?),
        (false, true) => RateStart::Always,
        (false, false) => RateStart::On(parse_entry_date(start, fy).map_err(|e| e.to_string())?),
    };
    Ok(Some(InterestRate {
        start,
        percent: Rate(percent),
        style,
    }))
}

/// The ledger and the settings the form gives.
///
/// # Errors
/// The reason when a choice is not made or a field is not in its form.
pub fn terms_of(f: &InterestForm, fy: FinancialYear) -> Result<(LedgerId, InterestTerms), String> {
    let ledger = f.ledger.ok_or_else(|| t("interest.err.ledger"))?;
    let mut rates = Vec::new();
    for line in &f.rates {
        rates.extend(rate_of(line, f.after_due, fy)?);
    }
    let rounding = match f.rounding.ok_or_else(|| t("interest.err.rounding"))? {
        None => None,
        Some(method) => Some(InterestRounding {
            method,
            limit: crate::screens::masters::parse_rupees(&t("interest.round_to"), &f.round_to)
                .map_err(|e| e.to_string())?,
        }),
    };
    let terms = InterestTerms {
        basis: f.basis.ok_or_else(|| t("interest.err.basis"))?,
        count_day_added: f.count_day_added,
        count_day_deducted: f.count_day_deducted,
        balances: f.balances.ok_or_else(|| t("interest.err.balances"))?,
        rates,
        rounding,
        // The field is shown only for interest on each bill.
        free_bills: match f.basis {
            Some(InterestBasis::Bills) => f.free_bills.clone(),
            Some(InterestBasis::Balance) | None => Vec::new(),
        },
    };
    Ok((ledger, terms.checked()?))
}

/// The form its fields are walked under ([`crate::ui::form`]).
fn form_id() -> Id {
    Id::unique("interest-form")
}

fn label(ui: &mut Ui, text: &str) {
    let ink = tokens(ui).text_2;
    ui.label(RichText::new(text).size(TEXT_META).color(ink));
}

fn hint(ui: &mut Ui, key: &str) {
    let ink = tokens(ui).text_3;
    let text = RichText::new(t(key)).size(TEXT_META).color(ink);
    ui.add(egui::Label::new(text).wrap());
    ui.add_space(10.0);
}

/// A one-line field called `name`.
fn line_field(ui: &mut Ui, name: &str, text: &mut String, width: f32) {
    let response = a11y::text_edit(ui, name, form::line(text).desired_width(width));
    form::register(ui.ctx(), form_id(), response.id, Stop::Line);
}

/// One labelled field picked from `options`, `empty` while nothing is.
fn pick_line<T: Copy + PartialEq>(
    ui: &mut Ui,
    key: &str,
    current: &mut Option<T>,
    options: &[PickOption<T>],
    hint_key: &str,
) {
    let name = t(key);
    label(ui, &name);
    let width = ui.available_width();
    let id = Id::unique(("interest-form", key));
    let empty = t("interest.choose");
    pick::pick(ui, form_id(), id, &name, width, current, options, &empty);
    hint(ui, hint_key);
}

fn draw_rates(ui: &mut Ui, f: &mut InterestForm) {
    if f.basis == Some(InterestBasis::Bills) {
        let _due = form::check_box(ui, form_id(), &t("interest.after_due"), &mut f.after_due);
        ui.add_space(6.0);
    } else {
        f.after_due = false;
    }
    let start_key = if f.after_due {
        "interest.rate.days"
    } else {
        "interest.rate.from"
    };
    let styles = InterestStyle::ALL.map(|s| PickOption::new(s, lit(s.label())));
    label(ui, &t("interest.rates"));
    for (at, rate) in f.rates.iter_mut().enumerate() {
        let number = at.saturating_add(1).to_string();
        let named = |key: &str| tf("interest.rate_field", &[("field", &t(key)), ("n", &number)]);
        let third = ((ui.available_width() - 16.0) / 3.0).max(60.0);
        ui.horizontal(|ui| {
            line_field(
                ui,
                &named("interest.rate.percent"),
                &mut rate.percent,
                third - 12.0,
            );
            pick::pick(
                ui,
                form_id(),
                Id::unique(("interest-form-style", at)),
                &named("interest.rate.style"),
                third,
                &mut rate.style,
                &styles,
                &t("interest.rate.style"),
            );
            line_field(ui, &named(start_key), &mut rate.start, third - 12.0);
        });
        ui.add_space(4.0);
    }
    hint(
        ui,
        if f.after_due {
            "interest.hint.rates_due"
        } else {
            "interest.hint.rates"
        },
    );
}

fn draw_rounding(ui: &mut Ui, f: &mut InterestForm) {
    let methods = [
        None,
        Some(InterestRoundingMethod::Normal),
        Some(InterestRoundingMethod::Upward),
        Some(InterestRoundingMethod::Downward),
    ]
    .map(|m| PickOption::new(m, rounding_label(m)));
    pick_line(
        ui,
        "interest.rounding",
        &mut f.rounding,
        &methods,
        "interest.hint.rounding",
    );
    if matches!(f.rounding, Some(Some(_))) {
        let name = t("interest.round_to");
        label(ui, &name);
        let width = ui.available_width();
        line_field(ui, &name, &mut f.round_to, width);
        hint(ui, "interest.hint.round_to");
    }
}

/// The bills without interest, one in each field, with an empty field for the next.
fn draw_free_bills(ui: &mut Ui, names: &mut Vec<String>) {
    label(ui, &t("interest.free_bills"));
    let width = ui.available_width();
    let mut next = String::new();
    for (at, name) in names.iter_mut().chain([&mut next]).enumerate() {
        let number = at.saturating_add(1).to_string();
        let called = tf("interest.free_bill_n", &[("n", &number)]);
        line_field(ui, &called, name, width);
        ui.add_space(4.0);
    }
    if !next.is_empty() {
        names.push(next);
    }
    hint(ui, "interest.hint.free_bills");
}

fn draw_form(
    ui: &mut Ui,
    f: &mut InterestForm,
    read: &Read,
    altering: bool,
    error: Option<&str>,
) -> Asked {
    if altering {
        title(ui, &t("interest.alter.title"));
        // Altered settings stay with their ledger.
        let name = read.ledgers.iter().find(|l| Some(l.ledger) == f.ledger);
        let name = name.map_or("", |l| l.name.as_str());
        ui.label(para_text(name, TEXT_BODY, tokens(ui).text));
        ui.add_space(10.0);
    } else {
        title(ui, &t("interest.new.title"));
        let free: Vec<PickOption<LedgerId>> = read
            .ledgers
            .iter()
            .filter(|l| l.terms.is_none())
            .map(|l| PickOption::new(l.ledger, l.name.clone()))
            .collect();
        pick_line(
            ui,
            "interest.ledger",
            &mut f.ledger,
            &free,
            "interest.hint.ledger",
        );
    }
    let bases =
        [InterestBasis::Balance, InterestBasis::Bills].map(|b| PickOption::new(b, basis_label(b)));
    pick_line(
        ui,
        "interest.basis",
        &mut f.basis,
        &bases,
        "interest.hint.basis",
    );
    let balances = [
        InterestBalances::All,
        InterestBalances::Debit,
        InterestBalances::Credit,
    ]
    .map(|b| PickOption::new(b, balances_label(b)));
    pick_line(
        ui,
        "interest.balances",
        &mut f.balances,
        &balances,
        "interest.hint.balances",
    );
    draw_rates(ui, f);
    for (key, on) in [
        ("interest.day_added", &mut f.count_day_added),
        ("interest.day_deducted", &mut f.count_day_deducted),
    ] {
        let _day = form::check_box(ui, form_id(), &t(key), on);
    }
    hint(ui, "interest.hint.days");
    draw_rounding(ui, f);
    if f.basis == Some(InterestBasis::Bills) {
        draw_free_bills(ui, &mut f.free_bills);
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
        if altering {
            asked.delete = one("interest.kb.delete", "Alt+D", ButtonKind::Secondary);
        }
    });
    asked
}

impl Screen for InterestScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("interest.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("interest.sub"))
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        if self.form.is_none() {
            return vec![
                KeyHint::new("J / K", t("currencies.kb.move")),
                KeyHint::new("Enter", t("interest.alter.title")),
                KeyHint::new("Alt+C", t("interest.new.title")),
            ];
        }
        let mut keys = vec![
            KeyHint::new("Ctrl+A", t("currencies.kb.save")),
            KeyHint::new("Tab", t("currencies.kb.next")),
        ];
        if self.opened.is_some() {
            keys.push(KeyHint::new("Alt+D", t("interest.kb.delete")));
        }
        keys.push(KeyHint::new("Esc", t("currencies.kb.close")));
        keys
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.listed()
            .get(self.selected)
            .map(|(ledger, _)| ledger.name.clone())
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
        let report = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.draw(ui, worker))
            .inner;
        if report {
            let kind = ReportKind::Analysis(AnalysisKind::Interest);
            match crate::shell::navigate::open_report(kind, ctx) {
                Ok(screen) => return ScreenAction::Push(screen),
                Err(e) => self.note = Some((NoteKind::Bad, e.to_string())),
            }
        }
        ScreenAction::Stay
    }
}
