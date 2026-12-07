//! Saved bank rules on the bank screen (round s48, mock states `bank.rules` and
//! `bank.rule-voucher`, `bankRulesDialog()` and `bankVoucherDialog(l, rule)` in
//! `design/mock-v2/index.html`).
//!
//! The accounting product's help makes vouchers from statement lines with the ledger chosen and
//! describes no saved rule (<https://help.tallysolutions.com/auto-create-vouchers/>, read
//! 2026-12-07), so the rules are Ledgerly's own design (`ledgerly_api::Api::bank_rules`):
//!
//! - a waiting line a saved rule fits shows the Rule badge and "Create payment to \<ledger\>";
//! - Alt+C on it opens the voucher from the line with the rule's ledger filled in and a note
//!   naming the rule; saving goes through `Api::voucher_from_bank_line` as before, and the API
//!   records a rule match when the ledger is still the rule's;
//! - Alt+R opens the rules: the list in the order they are tried, and a new rule (narration
//!   pattern, which lines, ledger). Ctrl+A adds it, Alt+D removes the selected rule, Esc goes
//!   back. Every check is the API's; the screen only finds the typed ledger by name or alias.

use egui::{Area, Frame, Margin, Order, RichText, Sense, Stroke, Ui, pos2};
use ledgerly_api::{Api, BankRuleSuggestion, LineDirection, MatchRule};
use ledgerly_core::Outcome;

use super::{BankScreen, Flow};
use crate::i18n::Tr;
use crate::screens::wire::{Done, unsupported_text};
use crate::theme::{self, RADIUS_L, SPACE_3, TEXT_BODY, TEXT_META, border_width};
use crate::ui::button::{ButtonKind, button, button_icon};
use crate::ui::icon::{self, Icon};
use crate::ui::{bold_font, kind, para, tokens};
use crate::worker::ApiWorker;

/// Width of the dialog (`style="width:640px"`).
const DIALOG_WIDTH: f32 = 640.0;
/// Distance from the window's top to the dialog (`.scrim{padding-top:72px}`).
const DIALOG_TOP: f32 = 72.0;

/// Which lines a rule is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleDirection {
    /// Withdrawals and deposits alike.
    Both,
    /// Withdrawals only.
    Withdrawals,
    /// Deposits only.
    Deposits,
}

impl RuleDirection {
    /// The three choices, in the mock's order.
    const ALL: [RuleDirection; 3] = [
        RuleDirection::Both,
        RuleDirection::Withdrawals,
        RuleDirection::Deposits,
    ];

    fn of(direction: Option<LineDirection>) -> Self {
        match direction {
            None => RuleDirection::Both,
            Some(LineDirection::Withdrawal) => RuleDirection::Withdrawals,
            Some(LineDirection::Deposit) => RuleDirection::Deposits,
        }
    }

    fn api(self) -> Option<LineDirection> {
        match self {
            RuleDirection::Both => None,
            RuleDirection::Withdrawals => Some(LineDirection::Withdrawal),
            RuleDirection::Deposits => Some(LineDirection::Deposit),
        }
    }

    fn words(self, tr: &Tr) -> String {
        tr.t(match self {
            RuleDirection::Both => "bank.rules.both",
            RuleDirection::Withdrawals => "bank.rules.withdrawals",
            RuleDirection::Deposits => "bank.rules.deposits",
        })
    }
}

/// A saved rule's suggestion for one statement line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleHint {
    /// The rule's number, 1 for the first.
    pub rule: usize,
    /// The rule's narration pattern.
    pub pattern: String,
    /// The lines the rule is for.
    pub direction: RuleDirection,
    /// The ledger's name, or `None` when it no longer exists.
    pub ledger_name: Option<String>,
}

impl RuleHint {
    fn of(s: &BankRuleSuggestion) -> Self {
        RuleHint {
            rule: s.rule.saturating_add(1),
            pattern: s.pattern.clone(),
            direction: RuleDirection::of(s.direction),
            ledger_name: s.ledger_name.clone(),
        }
    }
}

/// The hints of a load, by statement line.
pub(super) fn hints_of(found: &[BankRuleSuggestion]) -> std::collections::BTreeMap<u32, RuleHint> {
    found.iter().map(|s| (s.row, RuleHint::of(s))).collect()
}

/// The action column of a waiting line a rule fits (the mock's `bankAction`).
pub(super) fn action_words(hint: &RuleHint, flow: Flow, tr: &Tr) -> String {
    match &hint.ledger_name {
        Some(ledger) => tr.tf(
            match flow {
                Flow::Out => "bank.rules.action_payment",
                Flow::In => "bank.rules.action_receipt",
            },
            &[("ledger", ledger.as_str())],
        ),
        None => tr.tf(
            "bank.rules.action_gone",
            &[("rule", &hint.rule.to_string())],
        ),
    }
}

/// The note under the ledger of a voucher dialog the rule filled (the mock's words).
pub(super) fn filled_note(hint: &RuleHint, flow: Flow, tr: &Tr) -> String {
    let line = tr.t(match flow {
        Flow::Out => "bank.rules.a_withdrawal",
        Flow::In => "bank.rules.a_deposit",
    });
    tr.tf(
        "bank.rules.filled",
        &[
            ("rule", &hint.rule.to_string()),
            ("pattern", hint.pattern.as_str()),
            ("line", line.as_str()),
        ],
    )
}

/// One listed rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RuleRow {
    pattern: String,
    direction: RuleDirection,
    /// The ledger's name, or `None` when it no longer exists.
    ledger: Option<String>,
    /// The ledger's id, named when the ledger no longer exists.
    ledger_id: u64,
}

/// The rules dialog while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RulesDialog {
    rows: Vec<RuleRow>,
    selected: usize,
    pattern: String,
    applies: RuleDirection,
    ledger: String,
    error: Option<String>,
    /// A load or change is running on the worker.
    busy: bool,
    /// The pattern field has been given the keyboard once.
    focused: bool,
}

/// What the person asked of the worker.
#[derive(Debug, Clone)]
pub(super) enum RulesRequest {
    /// Read the rules.
    Load,
    /// Add a rule, the ledger as typed.
    Add {
        pattern: String,
        direction: RuleDirection,
        ledger: String,
    },
    /// Remove the rule at this index.
    Remove(usize),
}

/// Whether the request changed the rules, and the rules now (or why the change was refused).
pub(super) type RulesAnswer = (bool, Result<Outcome<Vec<RuleRow>>, String>);

/// What the person did in the dialog this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    None,
    Add,
    Remove,
    Back,
}

impl BankScreen {
    /// The saved rule's suggestion for statement line `line_no`, while the line waits.
    #[must_use]
    pub fn rule_hint(&self, line_no: u32) -> Option<&RuleHint> {
        let waiting = self.status(line_no) == Some(super::LineStatus::Pending);
        let free = self.suggestion_for(line_no).is_none();
        if waiting && free {
            self.rule_hints.get(&line_no)
        } else {
            None
        }
    }

    /// The ledger in the open voucher dialog.
    #[must_use]
    pub fn voucher_ledger(&self) -> Option<&str> {
        self.voucher.as_ref().map(|d| d.ledger.as_str())
    }

    /// The note under the ledger when a rule filled it.
    #[must_use]
    pub fn voucher_rule_note(&self) -> Option<String> {
        let d = self.voucher.as_ref()?;
        d.rule
            .as_ref()
            .map(|hint| filled_note(hint, d.flow, &self.tr))
    }

    /// Opens the rules (Alt+R) and asks the worker for them. Only in worker mode.
    pub fn open_rules(&mut self) {
        if !self.is_worker() || self.rules.is_some() {
            return;
        }
        self.rules = Some(RulesDialog {
            rows: Vec::new(),
            selected: 0,
            pattern: String::new(),
            applies: RuleDirection::Both,
            ledger: String::new(),
            error: None,
            busy: true,
            focused: false,
        });
        if let Some(run) = self.run.as_mut() {
            run.rules_pending = Some(RulesRequest::Load);
        }
    }

    /// Whether the rules dialog is open.
    #[must_use]
    pub fn rules_open(&self) -> bool {
        self.rules.is_some()
    }

    /// The saved rules as listed: number, pattern, which lines and ledger.
    #[must_use]
    pub fn rules_listed(&self) -> Vec<String> {
        let Some(d) = self.rules.as_ref() else {
            return Vec::new();
        };
        d.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                format!(
                    "{} \u{b7} {} \u{b7} {} \u{b7} {}",
                    i.saturating_add(1),
                    r.pattern,
                    r.direction.words(&self.tr),
                    ledger_words(r, &self.tr)
                )
            })
            .collect()
    }

    /// Types the new rule's pattern.
    pub fn set_rule_pattern(&mut self, text: &str) {
        if let Some(d) = self.rules.as_mut() {
            text.clone_into(&mut d.pattern);
        }
    }

    /// Chooses the lines the new rule is for.
    pub fn set_rule_applies(&mut self, direction: RuleDirection) {
        if let Some(d) = self.rules.as_mut() {
            d.applies = direction;
        }
    }

    /// Types the new rule's ledger.
    pub fn set_rule_ledger(&mut self, text: &str) {
        if let Some(d) = self.rules.as_mut() {
            text.clone_into(&mut d.ledger);
        }
    }

    /// Selects the listed rule at `index` (0 is the first).
    pub fn select_rule(&mut self, index: usize) {
        if let Some(d) = self.rules.as_mut()
            && index < d.rows.len()
        {
            d.selected = index;
        }
    }

    /// Adds the new rule (Ctrl+A). The next tick sends it to the worker.
    pub fn add_rule(&mut self) {
        let Some(d) = self.rules.as_mut() else {
            return;
        };
        if d.busy {
            return;
        }
        d.busy = true;
        d.error = None;
        let request = RulesRequest::Add {
            pattern: d.pattern.clone(),
            direction: d.applies,
            ledger: d.ledger.trim().to_owned(),
        };
        if let Some(run) = self.run.as_mut() {
            run.rules_pending = Some(request);
        }
    }

    /// Removes the selected rule (Alt+D). The next tick sends it to the worker.
    pub fn remove_rule(&mut self) {
        let Some(d) = self.rules.as_mut() else {
            return;
        };
        if d.busy || d.rows.is_empty() {
            return;
        }
        d.busy = true;
        d.error = None;
        let request = RulesRequest::Remove(d.selected);
        if let Some(run) = self.run.as_mut() {
            run.rules_pending = Some(request);
        }
    }

    /// Why the last change was refused.
    #[must_use]
    pub fn rules_error(&self) -> Option<&str> {
        self.rules.as_ref().and_then(|d| d.error.as_deref())
    }

    /// Closes the rules dialog. A change already sent still lands.
    pub fn close_rules(&mut self) {
        self.rules = None;
    }

    /// Sends a waiting request to the worker.
    pub(super) fn send_rules(&mut self, handle: &ApiWorker) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        if run.rules_job.is_pending() {
            return;
        }
        let Some(request) = run.rules_pending.take() else {
            return;
        };
        run.rules_job
            .start(handle, move |api| rules_call(api, &request));
    }

    /// Applies a finished request.
    pub(super) fn apply_rules(&mut self, done: Done<RulesAnswer>) {
        let (changed, answer) = match done {
            Done::Lost => (false, Err(super::worker::LOST.to_owned())),
            Done::Ready(answer) => answer,
        };
        if changed && let Some(run) = self.run.as_mut() {
            run.want_load = true;
        }
        let Some(d) = self.rules.as_mut() else {
            return;
        };
        d.busy = false;
        match answer {
            Ok(Outcome::Value(rows)) => {
                d.rows = rows;
                d.selected = d.selected.min(d.rows.len().saturating_sub(1));
                d.error = None;
                if changed {
                    d.pattern.clear();
                    d.ledger.clear();
                    d.applies = RuleDirection::Both;
                }
            }
            Ok(Outcome::Unsupported(u)) => d.error = Some(unsupported_text(&u)),
            Err(text) => d.error = Some(text),
        }
    }

    /// The dialog's keys: Ctrl+A adds, Alt+D removes, Esc goes back. Every other key is left to
    /// the fields.
    pub(super) fn rules_keys(&mut self, ui: &Ui) {
        let (add, remove, back) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                i.consume_key(egui::Modifiers::ALT, egui::Key::D),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if add {
            self.add_rule();
        } else if remove {
            self.remove_rule();
        } else if back {
            self.close_rules();
        }
    }

    /// Draws the rules dialog when it is open, and applies its buttons.
    pub(super) fn draw_rules(&mut self, ui: &Ui) {
        let tr = self.tr.clone();
        let Some(dialog) = self.rules.as_mut() else {
            return;
        };
        match draw(ui, dialog, &tr) {
            Choice::None => {}
            Choice::Add => self.add_rule(),
            Choice::Remove => self.remove_rule(),
            Choice::Back => self.close_rules(),
        }
    }
}

/// The ledger of a listed rule in words.
fn ledger_words(r: &RuleRow, tr: &Tr) -> String {
    r.ledger.clone().unwrap_or_else(|| {
        tr.tf(
            "bank.rules.ledger_gone",
            &[("id", &r.ledger_id.to_string())],
        )
    })
}

/// Runs `request` on the API, then reads the rules.
fn rules_call(api: &mut Api, request: &RulesRequest) -> RulesAnswer {
    let changed = match request {
        RulesRequest::Load => Ok(Outcome::Value(false)),
        RulesRequest::Add {
            pattern,
            direction,
            ledger,
        } => add(api, pattern, *direction, ledger),
        RulesRequest::Remove(index) => api
            .remove_bank_rule(*index)
            .map(|o| o.map(|()| true))
            .map_err(|e| e.to_string()),
    };
    let changed = match changed {
        Ok(Outcome::Value(changed)) => changed,
        Ok(Outcome::Unsupported(u)) => return (false, Ok(Outcome::Unsupported(u))),
        Err(text) => return (false, Err(text)),
    };
    (changed, listed(api))
}

/// Finds the typed ledger by name or alias (any case) and adds the rule.
fn add(
    api: &mut Api,
    pattern: &str,
    direction: RuleDirection,
    typed: &str,
) -> Result<Outcome<bool>, String> {
    if typed.is_empty() {
        return Ok(Outcome::unsupported(
            "a bank rule",
            "type the ledger the rule fills in",
        ));
    }
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let found = books.masters.ledgers.values().find(|l| {
        l.name.eq_ignore_ascii_case(typed)
            || l.aliases.iter().any(|a| a.eq_ignore_ascii_case(typed))
    });
    let Some(ledger) = found.map(|l| l.id) else {
        return Ok(Outcome::unsupported(
            "a bank rule",
            format!("no ledger is named '{typed}'"),
        ));
    };
    let rule = MatchRule {
        pattern: pattern.to_owned(),
        ledger,
        direction: direction.api(),
    };
    api.add_bank_rule(&rule)
        .map(|o| o.map(|()| true))
        .map_err(|e| e.to_string())
}

/// The saved rules with their ledgers' names.
fn listed(api: &Api) -> Result<Outcome<Vec<RuleRow>>, String> {
    let rules = api.bank_rules().map_err(|e| e.to_string())?;
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(books) => books,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    Ok(Outcome::Value(
        rules
            .iter()
            .map(|r| RuleRow {
                pattern: r.pattern.clone(),
                direction: RuleDirection::of(r.direction),
                ledger: books.masters.ledgers.get(&r.ledger).map(|l| l.name.clone()),
                ledger_id: r.ledger.0,
            })
            .collect(),
    ))
}

/// Draws the dialog over a scrim.
#[allow(clippy::float_arithmetic, reason = "placing the dialog")]
fn draw(ui: &Ui, dialog: &mut RulesDialog, tr: &Tr) -> Choice {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let k = kind(ui);
    let t = tokens(ui);
    let scrim_clicked = Area::new(ui.scope_id().with("bank-rules-scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(&ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0.0, theme::scrim(k));
            response.clicked()
        })
        .inner;
    let width = DIALOG_WIDTH.min(screen.width() - 2.0 * SPACE_3);
    let left = screen.center().x - width / 2.0;
    let mut choice = Choice::None;
    Area::new(ui.scope_id().with("bank-rules-dialog"))
        .order(Order::Foreground)
        .fixed_pos(pos2(left, screen.top() + DIALOG_TOP))
        .show(&ctx, |ui| {
            Frame::new()
                .fill(t.surface)
                .stroke(Stroke::new(border_width(k), t.border_strong))
                .corner_radius(RADIUS_L)
                .shadow(theme::shadow_2(k))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    choice = contents(ui, dialog, tr);
                });
        });
    if choice == Choice::None && scrim_clicked && !dialog.busy {
        choice = Choice::Back;
    }
    choice
}

/// The heading, the list, the new rule's fields and the buttons.
fn contents(ui: &mut Ui, d: &mut RulesDialog, tr: &Tr) -> Choice {
    let t = tokens(ui);
    ui.horizontal(|ui| {
        icon::icon(ui, Icon::Check, t.text);
        ui.label(
            RichText::new(tr.t("bank.rules.title"))
                .font(bold_font(ui, 16.0))
                .color(t.text),
        );
    });
    ui.add_space(4.0);
    para(ui, &tr.t("bank.rules.intro"), TEXT_BODY, t.text_2);
    ui.add_space(10.0);
    list(ui, d, tr);
    ui.add_space(12.0);
    new_rule(ui, d, tr);
    ui.add_space(10.0);
    para(ui, &tr.t("bank.rules.order"), TEXT_META, t.text_3);
    if let Some(error) = &d.error {
        ui.add_space(6.0);
        para(ui, error, TEXT_META, t.bad);
    }
    ui.add_space(10.0);
    buttons(ui, tr)
}

/// The new rule's fields: the pattern, which lines, the ledger.
fn new_rule(ui: &mut Ui, d: &mut RulesDialog, tr: &Tr) {
    let t = tokens(ui);
    ui.label(
        RichText::new(tr.t("bank.rules.new"))
            .font(bold_font(ui, TEXT_BODY))
            .color(t.text),
    );
    ui.add_space(8.0);
    let pattern_label = tr.t("bank.rules.pattern");
    para(ui, &pattern_label, TEXT_META, t.text_2);
    let pattern = crate::ui::a11y::text_edit(
        ui,
        &pattern_label,
        crate::ui::form::line(&mut d.pattern)
            .hint_text(tr.t("bank.rules.pattern_hint"))
            .desired_width(f32::INFINITY),
    );
    if !d.focused {
        pattern.request_focus();
        d.focused = true;
    }
    para(ui, &tr.t("bank.rules.pattern_meta"), TEXT_META, t.text_3);
    ui.add_space(8.0);
    para(ui, &tr.t("bank.rules.applies"), TEXT_META, t.text_2);
    ui.horizontal(|ui| {
        for choice in RuleDirection::ALL {
            let style = if d.applies == choice {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            if button(ui, &choice.words(tr), None, style).clicked() {
                d.applies = choice;
            }
        }
    });
    ui.add_space(8.0);
    let ledger_label = tr.t("bank.rules.ledger");
    para(ui, &ledger_label, TEXT_META, t.text_2);
    let _ledger = crate::ui::a11y::text_edit(
        ui,
        &ledger_label,
        crate::ui::form::line(&mut d.ledger).desired_width(f32::INFINITY),
    );
    para(ui, &tr.t("bank.voucher.ledger_meta"), TEXT_META, t.text_3);
}

/// Add rule, Remove rule and Back, at the right.
fn buttons(ui: &mut Ui, tr: &Tr) -> Choice {
    let mut choice = Choice::None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(
                ui,
                &tr.t("bank.voucher.back"),
                Some("Esc"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                choice = Choice::Back;
            }
            if button(
                ui,
                &tr.t("bank.rules.remove"),
                Some("Alt+D"),
                ButtonKind::Secondary,
            )
            .clicked()
            {
                choice = Choice::Remove;
            }
            if button_icon(
                ui,
                None,
                &tr.t("bank.rules.add"),
                Some("Ctrl+A"),
                ButtonKind::Primary,
            )
            .clicked()
            {
                choice = Choice::Add;
            }
        });
    });
    choice
}

/// The saved rules, one row each; a click on a row's number selects it.
fn list(ui: &mut Ui, d: &mut RulesDialog, tr: &Tr) {
    let t = tokens(ui);
    if d.rows.is_empty() {
        let text = if d.busy {
            tr.t("bank.rules.loading")
        } else {
            tr.t("bank.rules.none")
        };
        para(ui, &text, TEXT_BODY, t.text_3);
        return;
    }
    let mut clicked = None;
    egui::Grid::new("bank-rules-list")
        .num_columns(4)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for head in [
                "bank.rules.number",
                "bank.rules.pattern",
                "bank.rules.applies",
                "bank.rules.ledger",
            ] {
                ui.label(
                    RichText::new(tr.t(head))
                        .font(bold_font(ui, TEXT_META))
                        .color(t.text_3),
                );
            }
            ui.end_row();
            for (i, r) in d.rows.iter().enumerate() {
                let ink = if i == d.selected { t.accent } else { t.text };
                let number = ui.selectable_label(
                    i == d.selected,
                    RichText::new(i.saturating_add(1).to_string()).color(ink),
                );
                if number.clicked() {
                    clicked = Some(i);
                }
                ui.label(
                    RichText::new(&r.pattern)
                        .monospace()
                        .size(TEXT_META)
                        .color(ink),
                );
                ui.label(
                    RichText::new(r.direction.words(tr))
                        .size(TEXT_BODY)
                        .color(ink),
                );
                ui.label(
                    RichText::new(ledger_words(r, tr))
                        .size(TEXT_BODY)
                        .color(ink),
                );
                ui.end_row();
            }
        });
    if let Some(i) = clicked {
        d.selected = i;
    }
}
