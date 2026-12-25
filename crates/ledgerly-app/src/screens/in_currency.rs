//! The Statement in a foreign currency screen (round s111): which statement, in which currency and
//! at what rate, then the report itself (`ledgerly_reports::in_currency`, which cites the help).
//! The rate is asked for each time and printed under the report; nothing is filled in.

use egui::{Id, Key, Modifiers, Ui};
use ledgerly_api::{AnalysisKind, CurrencyStatement, ReportKind};
use ledgerly_core::{CurrencyId, Decimal, Rate};

use crate::i18n::{lit, t};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::form::{self, FormKey, Stop};
use crate::ui::note::{NoteKind, note};
use crate::ui::page_head::page_head;
use crate::ui::pick::{self, PickOption};
use crate::ui::{a11y, para, para_text, tokens};

/// Width of the form's fields.
const FIELD_WIDTH: f32 = 360.0;

/// The Statement in a foreign currency screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InCurrencyScreen {
    /// The statement; `None` until one is picked.
    pub statement: Option<CurrencyStatement>,
    /// The currency; `None` until one is picked.
    pub currency: Option<CurrencyId>,
    /// The rate of exchange as typed: rupees for one unit.
    pub rate: String,
    error: Option<String>,
    started: bool,
}

fn form_id() -> Id {
    Id::unique("in-currency-form")
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(para_text(text, TEXT_META, tokens(ui).text_2));
}

impl InCurrencyScreen {
    /// The screen with nothing chosen.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Why the report was not opened, when it was not.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The report the form asks for.
    ///
    /// # Errors
    /// The reason when a choice is not made or the rate is not a number above zero.
    pub fn report(&self) -> Result<ReportKind, String> {
        let statement = self
            .statement
            .ok_or_else(|| t("in_currency.err.statement"))?;
        let currency = self.currency.ok_or_else(|| t("in_currency.err.currency"))?;
        let rate = self
            .rate
            .trim()
            .parse::<Decimal>()
            .ok()
            .filter(|rate| *rate > Decimal::ZERO)
            .ok_or_else(|| t("in_currency.err.rate"))?;
        Ok(ReportKind::Analysis(AnalysisKind::InCurrency(
            statement,
            currency,
            Rate(rate),
        )))
    }

    fn draw_form(&mut self, ui: &mut Ui, currencies: &[PickOption<CurrencyId>]) {
        let statements = CurrencyStatement::ALL.map(|s| PickOption::new(s, lit(s.title())));
        let empty = t("interest.choose");
        let name = t("in_currency.statement");
        label(ui, &name);
        pick::pick(
            ui,
            form_id(),
            Id::unique("in-currency-statement"),
            &name,
            FIELD_WIDTH,
            &mut self.statement,
            &statements,
            &empty,
        );
        ui.add_space(10.0);
        let name = t("in_currency.currency");
        label(ui, &name);
        pick::pick(
            ui,
            form_id(),
            Id::unique("in-currency-currency"),
            &name,
            FIELD_WIDTH,
            &mut self.currency,
            currencies,
            &empty,
        );
        ui.add_space(10.0);
        let name = t("in_currency.rate");
        label(ui, &name);
        let edit = form::line(&mut self.rate).desired_width(FIELD_WIDTH);
        let response = a11y::text_edit(ui, &name, edit);
        form::register(ui.ctx(), form_id(), response.id, Stop::Line);
        let _hint = para(
            ui,
            &t("in_currency.hint.rate"),
            TEXT_META,
            tokens(ui).text_3,
        );
        ui.add_space(10.0);
    }
}

impl Screen for InCurrencyScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("in_currency.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("in_currency.sub"))
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        vec![
            KeyHint::new("Ctrl+A", t("in_currency.show")),
            KeyHint::new("Tab", t("currencies.kb.next")),
            KeyHint::new("Esc", t("chrome.back")),
        ]
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        if !self.started {
            self.started = true;
            form::focus_first(ui.ctx(), form_id());
        }
        // An open list keeps the first Esc for itself.
        let listing = pick::focused_list_open(ui.ctx());
        let past_last = form::keys(ui, form_id()) == FormKey::PastLast;
        let (mut show, back) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::A) || past_last,
                !listing && i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if back {
            return ScreenAction::Pop;
        }
        page_head(
            ui,
            &t("in_currency.title"),
            Some(&t("in_currency.sub")),
            |ui| {
                show |= button(
                    ui,
                    &t("in_currency.show"),
                    Some("Ctrl+A"),
                    ButtonKind::Primary,
                )
                .clicked();
            },
        );
        let currencies: Vec<PickOption<CurrencyId>> = ctx
            .books
            .iter()
            .flat_map(|books| books.masters.currencies.values())
            .map(|c| PickOption::new(c.id, format!("{} ({})", c.formal_name, c.symbol)))
            .collect();
        if currencies.is_empty() {
            let dim = tokens(ui).text_3;
            let _none = para(ui, &t("in_currency.none"), TEXT_BODY, dim);
            return ScreenAction::Stay;
        }
        self.draw_form(ui, &currencies);
        if show {
            let opened = self.report().and_then(|kind| {
                crate::shell::navigate::open_report(kind, ctx).map_err(|e| e.to_string())
            });
            match opened {
                Ok(screen) => {
                    self.error = None;
                    return ScreenAction::Push(screen);
                }
                Err(why) => self.error = Some(why),
            }
        }
        if let Some(why) = &self.error {
            note(ui, NoteKind::Bad, why);
        }
        ScreenAction::Stay
    }
}
