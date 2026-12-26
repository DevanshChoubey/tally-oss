//! Drawing of the bank reconciliation screen (card S-F) with the Ledgerly component kit.
//!
//! The layout follows the mock v2 bank render (`design/mock-v2/index.html`, the `SCREENS.bank`
//! entry): a page head with its actions, two tabs, the statement lines in a table beside a card
//! for the focused line, and the reconciliation statement on its own tab. The drawing adds up
//! nothing and compares no amounts (rule C4): every figure is drawn as the state holds it.
//!
//! With the assistant on, a third tab lists only the lines it has a suggestion for, and the
//! focused one shows the proposal card (the mock's `bank.ai-suggestions`). The new-ledger
//! proposal (`bank.suggested-ledger`) has no app counterpart yet.

use egui::{FontId, Frame, Rect, Sense, Stroke, Ui, pos2, vec2};
use egui_extras::{Column, Size, StripBuilder, TableRow};

use super::import;
use super::{
    BankScreen, BrsRow, BrsRowKind, BrsVerdict, Flow, LineState, LineStatus, PAGE_TITLE, RuleHint,
    SettingsRequest, SuggestionView, Tab, brs_line_height, confidence_label_in, format_flow,
    format_line_date, kind_label_in, status_label_in,
};
use crate::i18n::Tr;
use crate::screens::ai_gate::settings_note;
use crate::screens::home::KpiView;
use crate::screens::wire::unsupported_text;
use crate::theme::{RADIUS_M, TEXT_BODY, TEXT_META, border_width, shadow_1};
use crate::ui::badge::{BadgeKind, badge};
use crate::ui::button::{ButtonKind, button, button_icon, style_combo};
use crate::ui::card::{card, card_flush};
use crate::ui::empty::empty_state_with_icon;
use crate::ui::format;
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note, note_with_icon};
use crate::ui::page_head::page_head;
use crate::ui::table::{self, CellPlace, RowState};
use crate::ui::tabs::tabs;
use crate::ui::{bold_font, kind, para, tokens};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::MatchKind;

/// The least width of the statement lines table.
const MIN_LINES_WIDTH: f32 = 420.0;
/// The width the table of statement lines needs for its columns side by side.
const LINES_NEED: f32 = 680.0;

/// Width of the card beside the statement lines.
const FOCUS_WIDTH: f32 = 260.0;

/// Height of a statement line: two lines of the narration, which wraps in its column as the
/// mock's does (index.html:1755).
const LINE_HEIGHT: f32 = 46.0;
/// The columns of the lines table; the narration takes the rest.
const DATE_WIDTH: f32 = 100.0;
const AMOUNT_WIDTH: f32 = 96.0;
const MATCH_WIDTH: f32 = 120.0;
const ACTION_WIDTH: f32 = 140.0;

/// One key or click the frame produced. Applied after the frame is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiEvent {
    /// The AI-off note's AI and privacy button was clicked.
    OpenSettings,
    /// Focus a statement line by its index.
    Focus(usize),
    /// Accept the suggestion on a statement line by its index.
    Accept(usize),
    /// Set a statement line aside, or put it back, by its index.
    Skip(usize),
    /// Show a tab.
    Tab(Tab),
    /// Choose or take back a voucher for the manual match.
    Choose(VoucherId),
    /// Confirm the manual match.
    ConfirmManual,
    /// Open or close the manual match panel.
    ToggleManual,
    /// Pick a statement file and import it.
    Import,
    /// Choose the file layout the import reads.
    Layout(&'static str),
    /// Go to the chooser of bank accounts.
    ChangeAccount,
}

/// A key the screen handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyCmd {
    Accept,
    Skip,
    Down,
    Up,
    Manual,
    Statement,
    Toggle,
    CloseManual,
    Import,
    ChangeAccount,
    Export,
    /// Alt+C: a voucher from the focused line (round s32), or from each marked line (round s104).
    CreateVoucher,
    /// Space: mark the focused line for a voucher, or take its mark off (round s104).
    Mark,
    /// Alt+R: the saved bank rules (round s48).
    Rules,
    /// A: the AI suggestions tab, or back to all lines.
    AiTab,
    /// Y on an assistant's suggestion: accept it.
    AiAccept,
    /// N on an assistant's suggestion: reject it.
    AiReject,
}

/// Which of the assistant's keys this frame may take.
#[derive(Debug, Clone, Copy)]
struct AiKeys {
    /// A switches the AI suggestions tab (the assistant is on and the manual panel is closed).
    tab: bool,
    /// Y and N decide the focused line's suggestion (it is the assistant's and still waits).
    decide: bool,
}

/// Reads this frame's keys. Esc is left to the shell unless the manual panel is open.
fn read_keys(ui: &Ui, manual_open: bool, statement_tab: bool, ai: AiKeys) -> Vec<KeyCmd> {
    let mut out = Vec::new();
    ui.input_mut(|i| {
        let none = egui::Modifiers::NONE;
        // Before the bare C below: a key with no modifiers also matches C pressed with Alt.
        if !manual_open && i.consume_key(egui::Modifiers::ALT, egui::Key::R) {
            out.push(KeyCmd::Rules);
        }
        if !manual_open && i.consume_key(egui::Modifiers::ALT, egui::Key::C) {
            out.push(KeyCmd::CreateVoucher);
        }
        if !manual_open && i.consume_key(none, egui::Key::Space) {
            out.push(KeyCmd::Mark);
        }
        if ai.tab && i.consume_key(none, egui::Key::A) {
            out.push(KeyCmd::AiTab);
        }
        if ai.decide && i.consume_key(none, egui::Key::Y) {
            out.push(KeyCmd::AiAccept);
        }
        if ai.decide && i.consume_key(none, egui::Key::N) {
            out.push(KeyCmd::AiReject);
        }
        if i.consume_key(none, egui::Key::Enter) {
            out.push(KeyCmd::Accept);
        }
        if i.consume_key(none, egui::Key::S) {
            out.push(KeyCmd::Skip);
        }
        if i.consume_key(none, egui::Key::J) || i.consume_key(none, egui::Key::ArrowDown) {
            out.push(KeyCmd::Down);
        }
        if i.consume_key(none, egui::Key::K) || i.consume_key(none, egui::Key::ArrowUp) {
            out.push(KeyCmd::Up);
        }
        if i.consume_key(none, egui::Key::M) {
            out.push(KeyCmd::Manual);
        }
        if i.consume_key(none, egui::Key::B) {
            out.push(KeyCmd::Statement);
        }
        if manual_open && i.consume_key(none, egui::Key::Space) {
            out.push(KeyCmd::Toggle);
        }
        if manual_open && i.consume_key(none, egui::Key::Escape) {
            out.push(KeyCmd::CloseManual);
        }
        if i.consume_key(egui::Modifiers::COMMAND, egui::Key::O) {
            out.push(KeyCmd::Import);
        }
        if statement_tab && i.consume_key(egui::Modifiers::COMMAND, egui::Key::E) {
            out.push(KeyCmd::Export);
        }
        if !manual_open && i.consume_key(none, egui::Key::C) {
            out.push(KeyCmd::ChangeAccount);
        }
    });
    out
}

/// The badge kind of a suggestion's match kind. A suggestion is never drawn as a figure.
fn suggestion_badge(kind: MatchKind) -> BadgeKind {
    match kind {
        MatchKind::Exact => BadgeKind::Ok,
        MatchKind::Rule => BadgeKind::Neutral,
        MatchKind::AiSuggested => BadgeKind::Ai,
        MatchKind::Manual => BadgeKind::Accent,
    }
}

/// The match badge of a statement line: the status when it is not waiting, else the kind of the
/// suggestion on it, else "Unmatched" (mock `KIND_B.Unmatched`).
fn match_badge(
    line: &LineState,
    suggestion: Option<&SuggestionView>,
    rule: Option<&RuleHint>,
    tr: &Tr,
) -> (BadgeKind, String) {
    match line.status {
        LineStatus::Matched | LineStatus::InBooks => {
            (BadgeKind::Ok, status_label_in(line.status, tr))
        }
        LineStatus::Skipped => (BadgeKind::Neutral, status_label_in(line.status, tr)),
        LineStatus::Pending => match (suggestion, rule) {
            (Some(s), _) => (suggestion_badge(s.kind), kind_label_in(s.kind, tr)),
            (None, Some(_)) => (
                suggestion_badge(MatchKind::Rule),
                kind_label_in(MatchKind::Rule, tr),
            ),
            (None, None) => (BadgeKind::Warn, status_label_in(line.status, tr)),
        },
    }
}

/// What a screen reader says for a statement line: its cells as drawn, in column order, with the
/// empty ones left out.
fn line_name(cells: &[&str]) -> String {
    crate::ui::a11y::join(cells)
}

/// The action column of a statement line.
fn action_text(
    line: &LineState,
    suggestion: Option<&SuggestionView>,
    rule: Option<&RuleHint>,
    in_books: Option<&super::InBooks>,
    tr: &Tr,
) -> String {
    let named = |key: &str| match in_books {
        Some(found) => tr.tf(key, &[("voucher", found.voucher.as_str())]),
        None => tr.t("bank.action.by_hand"),
    };
    match line.status {
        LineStatus::InBooks => named("bank.in_books.action"),
        LineStatus::Matched => tr.t("bank.action.matched_by_you"),
        LineStatus::Skipped => tr.t("bank.action.set_aside"),
        LineStatus::Pending => match (suggestion, rule) {
            (Some(s), _) => tr.tf(
                "bank.action.matches",
                &[("voucher", s.voucher_label.as_str())],
            ),
            (None, Some(hint)) => super::rules::action_words(hint, line.view.flow, tr),
            (None, None) => named("bank.in_books.action_maybe"),
        },
    }
}

/// A column's heading in the mock's table (`table.t th`).
fn head_cell(row: &mut TableRow<'_, '_>, label: &str, place: CellPlace) {
    row.col(|ui| {
        let rect = ui.max_rect();
        let font = bold_font(ui, TEXT_META);
        table::paint_cell_text(ui, rect, 1.0, label, font, tokens(ui).text_3, place);
        table::paint_cell_rule(ui, rect);
    });
}

/// A cell of one line of text with the rule under it; `muted` for secondary text.
fn text_cell(ui: &mut Ui, text: &str, muted: bool, place: CellPlace) {
    let t = tokens(ui);
    let ink = if muted { t.text_2 } else { t.text };
    let rect = ui.max_rect();
    table::paint_cell_text(
        ui,
        rect,
        1.0,
        text,
        FontId::proportional(TEXT_BODY),
        ink,
        place,
    );
    table::paint_cell_rule(ui, rect);
}

impl BankScreen {
    /// Draws the whole screen for one frame, and applies the keys and clicks it produced.
    pub(super) fn draw(&mut self, ui: &mut Ui) {
        let dialog_open = self.voucher.is_some() || self.rules.is_some() || self.multi.is_some();
        if self.rules.is_some() {
            self.rules_keys(ui);
        } else if self.multi.is_some() {
            self.multi_keys(ui);
        } else if self.voucher.is_some() {
            self.voucher_keys(ui);
        }
        self.draw_screen(ui, dialog_open);
        self.draw_voucher(ui);
        self.draw_multi(ui);
        self.draw_rules(ui);
        self.draw_said(ui.ctx());
    }

    /// The keys of the voucher dialog: Ctrl+A saves, Esc goes back. Every other key is left to
    /// the dialog's fields, so typing a letter there moves nothing behind it.
    fn voucher_keys(&mut self, ui: &Ui) {
        let (save, back) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if save {
            self.save_voucher();
        } else if back {
            self.close_voucher_dialog();
        }
    }

    /// The keys of the dialog for several lines: Ctrl+A saves, Esc goes back. Every other key is
    /// left to the dialog's fields.
    fn multi_keys(&mut self, ui: &Ui) {
        let (save, back) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::A),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if save {
            self.save_multi();
        } else if back {
            self.close_multi_dialog();
        }
    }

    /// Draws the dialog for several lines when it is open, and applies its buttons.
    fn draw_multi(&mut self, ui: &Ui) {
        let tr = self.tr.clone();
        let Some(dialog) = self.multi.as_mut() else {
            return;
        };
        match super::multi::draw(ui, dialog, &tr) {
            super::make::DialogChoice::None => {}
            super::make::DialogChoice::Save => self.save_multi(),
            super::make::DialogChoice::Back => self.close_multi_dialog(),
        }
    }

    /// Draws the voucher dialog when it is open, and applies its buttons.
    fn draw_voucher(&mut self, ui: &Ui) {
        let tr = self.tr.clone();
        let bank = self.ledger_name.clone();
        let Some(dialog) = self.voucher.as_mut() else {
            return;
        };
        match super::make::draw(ui, dialog, &bank, &tr) {
            super::make::DialogChoice::None => {}
            super::make::DialogChoice::Save => self.save_voucher(),
            super::make::DialogChoice::Back => self.close_voucher_dialog(),
        }
    }

    /// Draws the screen behind any dialog; `dialog_open` keeps its keys from running.
    fn draw_screen(&mut self, ui: &mut Ui, dialog_open: bool) {
        let ai = AiKeys {
            tab: self.offers_ai() && !self.manual_open,
            decide: self.lists_lines() && !self.manual_open && self.focused_ai().is_some(),
        };
        if !dialog_open {
            for cmd in read_keys(ui, self.manual_open, self.tab() == Tab::Statement, ai) {
                self.run_key(cmd);
            }
        }
        let mut events = Vec::new();
        self.draw_head(ui, &mut events);
        if let Some(text) = &self.details_note {
            note(ui, NoteKind::Warn, text);
        }
        // index.html:1738: a file that does not add up shows the head and the working, nothing
        // else: the statement the screen held before is not shown beside a refusal.
        if let Some(working) = self.import_working().copied() {
            draw_balance_refusal(ui, &working, &self.tr);
            return;
        }
        // index.html:1737: with no statement the mock shows the head and one card, no tab strip.
        if !self.shows_empty_state() {
            if self.lists_lines() && self.line_count() > 0 {
                crate::screens::home::draw::plain_tiles(ui, &self.tiles());
            }
            self.draw_tabs(ui, &mut events);
        }
        if let Some(text) = self.import_notice() {
            note(
                ui,
                NoteKind::Bad,
                &self.tr.tf("bank.notice.not_imported", &[("text", text)]),
            );
        }
        if let Some(text) = self.export_notice() {
            let bad = text.contains("was not written");
            note(ui, if bad { NoteKind::Bad } else { NoteKind::Info }, text);
        }
        match self.tab() {
            Tab::Matching | Tab::Suggestions => self.draw_matching(ui, &mut events),
            Tab::Statement => self.draw_statement(ui),
        }
        if let Some(err) = self.last_error() {
            note(
                ui,
                NoteKind::Bad,
                &self
                    .tr
                    .tf("bank.notice.error", &[("text", &err.to_string())]),
            );
        }
        if let Some(text) = self.notice() {
            note(
                ui,
                NoteKind::Bad,
                &self.tr.tf("bank.notice.error", &[("text", text)]),
            );
        }
        for event in events {
            self.run_event(event);
        }
    }

    /// Applies a key: the same action the matching button or click would take.
    fn run_key(&mut self, cmd: KeyCmd) {
        match cmd {
            KeyCmd::Accept => {
                if self.lists_lines() {
                    let _ = if self.is_manual_open() {
                        self.confirm_manual()
                    } else {
                        self.accept_focused()
                    };
                }
            }
            KeyCmd::Skip => {
                if self.lists_lines() && !self.is_manual_open() {
                    let _ = self.skip_focused();
                }
            }
            // Moving the focus is for the Matching tab only: the Statement tab shows no focus, so
            // a move there would change which line Enter accepts without the user seeing it.
            KeyCmd::Down => {
                if self.lists_lines() {
                    if self.is_manual_open() {
                        self.move_manual_cursor(1);
                    } else {
                        self.focus_next();
                    }
                }
            }
            KeyCmd::Up => {
                if self.lists_lines() {
                    if self.is_manual_open() {
                        self.move_manual_cursor(-1);
                    } else {
                        self.focus_prev();
                    }
                }
            }
            KeyCmd::Manual => {
                if self.lists_lines() {
                    self.toggle_manual();
                }
            }
            KeyCmd::Statement => {
                let next = match self.tab() {
                    Tab::Matching | Tab::Suggestions => Tab::Statement,
                    Tab::Statement => Tab::Matching,
                };
                self.set_tab(next);
            }
            KeyCmd::AiTab => {
                let next = match self.tab() {
                    Tab::Suggestions => Tab::Matching,
                    Tab::Matching | Tab::Statement => Tab::Suggestions,
                };
                self.set_tab(next);
            }
            KeyCmd::AiAccept => {
                let _ = self.accept_focused();
            }
            KeyCmd::AiReject => {
                let _ = self.skip_focused();
            }
            KeyCmd::Toggle => {
                if let Some(id) = self.manual_cursor_voucher() {
                    let _ = self.toggle_voucher(id);
                }
            }
            KeyCmd::CloseManual => self.close_manual(),
            KeyCmd::Import => self.choose_statement_file(),
            KeyCmd::Export => self.choose_export_file(),
            KeyCmd::ChangeAccount => self.switch_requested = true,
            KeyCmd::CreateVoucher => {
                if self.lists_lines() {
                    self.open_for_vouchers();
                }
            }
            KeyCmd::Mark => {
                if self.lists_lines() {
                    let _ = self.toggle_mark();
                }
            }
            KeyCmd::Rules => self.open_rules(),
        }
    }

    /// Alt+C: the dialog for the marked lines, or for the focused line when none is marked.
    fn open_for_vouchers(&mut self) {
        let _ = if self.marked.is_empty() {
            self.open_voucher_dialog()
        } else {
            self.open_multi_dialog()
        };
    }

    /// Applies one event from this frame.
    fn run_event(&mut self, event: UiEvent) {
        let last = self.line_count().saturating_sub(1);
        match event {
            UiEvent::Focus(i) => self.set_focus(i.min(last)),
            UiEvent::Accept(i) => {
                self.set_focus(i.min(last));
                let _ = self.accept_focused();
            }
            UiEvent::Skip(i) => {
                self.set_focus(i.min(last));
                let _ = self.skip_focused();
            }
            UiEvent::Tab(tab) => self.set_tab(tab),
            UiEvent::Choose(id) => {
                let _ = self.toggle_voucher(id);
            }
            UiEvent::ConfirmManual => {
                let _ = self.confirm_manual();
            }
            UiEvent::ToggleManual => self.toggle_manual(),
            UiEvent::Import => self.choose_statement_file(),
            UiEvent::Layout(id) => self.set_import_layout(id),
            UiEvent::ChangeAccount => self.switch_requested = true,
            UiEvent::OpenSettings => self.settings_requested = Some(SettingsRequest::Open),
        }
    }

    /// Page head: the title, the ledger under it, and the two actions. Right-to-left layout puts
    /// the first action at the far right, so the reconciliation statement is added first.
    fn draw_head(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        let sub = self.subtitle_text();
        page_head(ui, &crate::i18n::lit(PAGE_TITLE), Some(&sub), |ui| {
            if button(
                ui,
                &self.tr.t("bank.key.statement"),
                None,
                ButtonKind::Secondary,
            )
            .clicked()
            {
                events.push(UiEvent::Tab(Tab::Statement));
            }
            if self.is_worker()
                && button_icon(
                    ui,
                    Some(Icon::Upload),
                    &self.tr.t("bank.key.import"),
                    Some("Ctrl+O"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                events.push(UiEvent::Import);
            }
            if self.can_switch
                && button(
                    ui,
                    &self.tr.t("bank.change_account"),
                    Some("C"),
                    ButtonKind::Secondary,
                )
                .clicked()
            {
                events.push(UiEvent::ChangeAccount);
            }
        });
    }

    /// Whether the screen is on its empty state: worker mode, the lines tab, nothing loaded and
    /// nothing loading. The reconciliation statement tab always keeps its strip, so the user can
    /// get back from it.
    fn shows_empty_state(&self) -> bool {
        self.is_worker()
            && self.tab() == Tab::Matching
            && self.line_count() == 0
            && !self.is_loading()
    }

    /// The two tabs. The first is the statement lines, the second the reconciliation statement.
    fn draw_tabs(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        let all_lines = self.tr.t("bank.key.all_lines");
        let suggestions = self.tr.t("bank.key.ai_suggestions");
        let statement = self.tr.t("bank.key.statement");
        // The AI suggestions tab is offered only while the assistant is on (the mock's tab strip).
        let mut shown = vec![(Tab::Matching, all_lines.as_str())];
        if self.offers_ai() {
            shown.push((Tab::Suggestions, suggestions.as_str()));
        }
        shown.push((Tab::Statement, statement.as_str()));
        let names: Vec<&str> = shown.iter().map(|(_, name)| *name).collect();
        let selected = shown
            .iter()
            .position(|(tab, _)| *tab == self.tab())
            .unwrap_or_default();
        let response = tabs(ui, &names, selected);
        if let Some((tab, _)) = response.clicked.and_then(|i| shown.get(i)) {
            events.push(UiEvent::Tab(*tab));
        }
    }

    /// Whether the tab lists statement lines (all of them, or the assistant's).
    fn lists_lines(&self) -> bool {
        matches!(self.tab(), Tab::Matching | Tab::Suggestions)
    }

    /// The focused line's suggestion when it is the assistant's and the line still waits.
    fn focused_ai(&self) -> Option<&SuggestionView> {
        let line = self.line_at(self.focus_index())?;
        if line.status != LineStatus::Pending {
            return None;
        }
        self.suggestion_for(line.view.line_no)
            .filter(|s| s.kind == MatchKind::AiSuggested)
    }

    /// The four tiles over the statement's lines: the statement's closing balance and the books on
    /// that day, both the engine's, the lines matched, and the lines nothing is suggested for.
    fn tiles(&self) -> Vec<KpiView> {
        let lines = || (0..self.line_count()).filter_map(|i| self.line_at(i));
        let figure = |kind: BrsRowKind| match self.brs() {
            Outcome::Value(view) => view.rows.iter().find(|r| r.kind == kind).map(|r| r.amount),
            Outcome::Unsupported(_) => None,
        };
        // In worker mode both are on the day the statement closes, its own closing balance beside the
        // books on that day; a host that hands in a reconciliation statement has only that.
        let (as_of, statement, books) = if self.is_worker() {
            let held = self.balances.as_ref();
            (
                held.and_then(|b| b.on),
                held.map(|b| b.statement),
                held.and_then(|b| b.books),
            )
        } else {
            let on = match self.brs() {
                Outcome::Value(view) => Some(view.as_of),
                Outcome::Unsupported(_) => None,
            };
            (on, figure(BrsRowKind::Statement), figure(BrsRowKind::Books))
        };
        let as_of = as_of.map_or_else(String::new, |on| format::date_in(on, &self.tr));
        let balance = |label: &str, amount: Option<ledgerly_core::Paise>| KpiView {
            label: self.tr.t(label),
            value_text: amount.map_or_else(
                || format::EMPTY.to_owned(),
                |a| crate::screens::home::value_text(&Outcome::Value(a)),
            ),
            footnote_text: as_of.clone(),
            supported: amount.is_some(),
        };
        let matched = lines()
            .filter(|l| matches!(l.status, LineStatus::Matched | LineStatus::InBooks))
            .count();
        let waiting = || lines().filter(|l| l.status == LineStatus::Pending);
        let suggested = waiting()
            .filter(|l| self.suggestion_for(l.view.line_no).is_some())
            .count();
        let by_hand = waiting().count().saturating_sub(suggested);
        let count = |label: &str, value: String, foot: String| KpiView {
            label: self.tr.t(label),
            value_text: value,
            footnote_text: foot,
            supported: true,
        };
        let total = self.line_count().to_string();
        vec![
            balance("bank.tile.statement", statement),
            balance("bank.tile.books", books),
            count(
                "bank.tile.matched",
                self.tr.tf(
                    "bank.tile.of",
                    &[("count", &matched.to_string()), ("total", &total)],
                ),
                self.tr
                    .tf("bank.tile.suggested", &[("count", &suggested.to_string())]),
            ),
            count(
                "bank.tile.waiting",
                by_hand.to_string(),
                self.tr.t("bank.tile.by_hand"),
            ),
        ]
    }

    /// The matching tab. With no statement loaded it shows the empty state and never a count.
    fn draw_matching(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        if self.line_count() == 0 {
            if self.is_loading() {
                // The statement is on its way: a table skeleton of its lines (s28).
                use crate::ui::skeleton::{Col, loading, table};
                let cols = [
                    Col::text(1.0, 0.7),
                    Col::text(3.0, 0.55),
                    Col::figure(1.0, 0.7),
                    Col::figure(1.0, 0.7),
                    Col::text(1.0, 0.6),
                ];
                table(ui, &loading(&self.tr.t("bank.page_title")), &cols, 8);
            } else {
                self.draw_no_statement(ui, events);
            }
            return;
        }
        // Two columns from the width the page has: the table takes what the card beside it leaves.
        // (A strip let the table's own minimum push the card past the window's right edge.)
        let gap = 12.0;
        let left = (ui.available_width() - FOCUS_WIDTH - gap).max(MIN_LINES_WIDTH);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                vec2(left, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    // Its columns need more than a 1024 window leaves beside the card: the table
                    // scrolls sideways there and the card stays whole (round s111).
                    if left < LINES_NEED {
                        crate::ui::sideways::table(ui, "bank-lines-wide", |ui| {
                            ui.set_width(LINES_NEED);
                            self.draw_lines(ui, events);
                        });
                    } else {
                        self.draw_lines(ui, events);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                vec2(FOCUS_WIDTH, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(FOCUS_WIDTH);
                    self.draw_focus(ui, events);
                },
            );
        });
    }

    /// The empty state of worker mode: no statement is stored for this ledger. It offers the
    /// import, with the file layout the import reads.
    fn draw_no_statement(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        if !self.is_worker() {
            return;
        }
        card(ui, |ui| {
            if empty_state_with_icon(
                ui,
                Some(Icon::Bank),
                &self.tr.t("bank.no_statement.title"),
                &self.tr.t("bank.no_statement.sentence"),
                Some((Some(Icon::Upload), &self.tr.t("bank.key.import"), "Ctrl+O")),
            ) {
                events.push(UiEvent::Import);
            }
            let current = self.import_layout();
            ui.horizontal(|ui| {
                ui.weak(self.tr.t("bank.layout.label"));
                style_combo(ui);
                egui::ComboBox::from_id_salt("bank-import-layout")
                    .selected_text(import::layout_label_in(current, &self.tr))
                    .show_ui(ui, |ui| {
                        for (id, key) in import::LAYOUTS {
                            if ui.selectable_label(id == current, self.tr.t(key)).clicked() {
                                events.push(UiEvent::Layout(id));
                            }
                        }
                    });
            });
        });
    }

    /// The statement lines as a table, one row per line, the focused row selected.
    fn draw_lines(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        // The narration takes the width the other five columns and the gaps between the columns
        // leave. (A remainder column let the table run wider than the cell it is drawn in.)
        let date = self.tr.t("bank.col.date");
        let narration = self.tr.t("bank.col.narration");
        let withdrawal = self.tr.t("bank.col.withdrawal");
        let deposit = self.tr.t("bank.col.deposit");
        let match_col = self.tr.t("bank.col.match");
        let action = self.tr.t("bank.col.action");
        card_flush(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let fixed = DATE_WIDTH + 2.0 * AMOUNT_WIDTH + MATCH_WIDTH + ACTION_WIDTH;
            let narration_w = (ui.available_width() - fixed).max(120.0);
            table::builder(ui)
                .sense(Sense::click())
                .column(Column::exact(DATE_WIDTH))
                .column(Column::exact(narration_w))
                .column(Column::exact(AMOUNT_WIDTH))
                .column(Column::exact(AMOUNT_WIDTH))
                .column(Column::exact(MATCH_WIDTH))
                .column(Column::exact(ACTION_WIDTH))
                .header(table::T_HEAD_HEIGHT, |mut row| {
                    head_cell(&mut row, &date, CellPlace::Left(table::CELL_PAD_X));
                    head_cell(&mut row, &narration, CellPlace::Left(table::CELL_PAD_X));
                    head_cell(&mut row, &withdrawal, CellPlace::Right);
                    head_cell(&mut row, &deposit, CellPlace::Right);
                    head_cell(&mut row, &match_col, CellPlace::Left(table::CELL_PAD_X));
                    head_cell(&mut row, &action, CellPlace::Left(table::CELL_PAD_X));
                })
                .body(|body| {
                    let shown = self.shown_lines();
                    body.rows(LINE_HEIGHT, shown.len(), |mut row| {
                        if let Some(&i) = shown.get(row.index()) {
                            self.draw_line(&mut row, i, events);
                        }
                    });
                });
        });
    }

    /// One statement line.
    fn draw_line(&self, row: &mut TableRow<'_, '_>, i: usize, events: &mut Vec<UiEvent>) {
        let Some(line) = self.line_at(i) else {
            return;
        };
        let suggestion = self.suggestion_for(line.view.line_no);
        let rule = self.rule_hint(line.view.line_no);
        let selected = i == self.focus_index();
        row.set_selected(selected);
        let amount = format::amount(line.view.amount);
        let (withdrawal, deposit) = match line.view.flow {
            Flow::Out => (amount.as_str(), ""),
            Flow::In => ("", amount.as_str()),
        };
        let (kind, text) = match_badge(line, suggestion, rule, &self.tr);
        let date = format_line_date(line.view.date);
        let action =
            if line.status == LineStatus::Pending && self.marked.contains(&line.view.line_no) {
                self.tr.t("bank.multi.marked")
            } else {
                action_text(
                    line,
                    suggestion,
                    rule,
                    self.in_books(line.view.line_no),
                    &self.tr,
                )
            };
        let pad = CellPlace::Left(table::CELL_PAD_X);
        let gap = crate::theme::SPACE_1;
        row.col(|ui| {
            text_cell(ui, &date, false, pad);
            if selected {
                let mut bar = ui.max_rect();
                bar.set_width(table::SELECTED_BAR);
                ui.painter().rect_filled(bar, 0.0, tokens(ui).accent);
            }
        });
        row.col(|ui| {
            table::paint_cell_rule(ui, ui.max_rect());
            let t = tokens(ui);
            ui.add_space(table::CELL_PAD_X);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&line.view.description)
                        .size(TEXT_META)
                        .color(t.text),
                )
                .wrap(),
            );
        });
        row.col(|ui| text_cell(ui, withdrawal, false, CellPlace::Right));
        row.col(|ui| text_cell(ui, deposit, false, CellPlace::Right));
        row.col(|ui| {
            table::paint_cell_rule(ui, ui.max_rect());
            ui.add_space(table::CELL_PAD_X);
            ui.spacing_mut().item_spacing.x = gap;
            badge(ui, kind, &text);
        });
        row.col(|ui| text_cell(ui, &action, true, pad));
        let name = line_name(&[
            date.as_str(),
            line.view.description.as_str(),
            withdrawal,
            deposit,
            text.as_str(),
            action.as_str(),
        ]);
        row.response()
            .widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Row, true, &name));
        if row.response().clicked() {
            events.push(UiEvent::Focus(i));
        }
    }

    /// The card beside the table: the focused line, its suggestion and the actions on it.
    fn draw_focus(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        // With AI off the side is the mock's note, not a card (index.html:1830); the manual match
        // panel still opens as a card, since matching by hand needs no AI.
        if self.ai_tier == Some(crate::AiTier::Off) && !self.is_manual_open() {
            if settings_note(
                ui,
                NoteKind::Info,
                Icon::Off,
                &self.tr.t("bank.ai_off_note"),
                true,
                &self.tr,
            ) {
                events.push(UiEvent::OpenSettings);
            }
            return;
        }
        if self.tab() == Tab::Suggestions && self.shown_lines().is_empty() {
            card(ui, |ui| {
                ui.label(crate::i18n::lit(
                    "The assistant has no suggestion for the lines the matcher left.",
                ));
            });
            return;
        }
        if !self.is_manual_open()
            && let Some(s) = self.focused_ai()
        {
            self.draw_ai_card(ui, events, s);
            return;
        }
        card(ui, |ui| {
            let Some(line) = self.line_at(self.focus_index()) else {
                return;
            };
            ui.strong(line.view.description.as_str());
            ui.weak(format!(
                "{} · {}",
                format_line_date(line.view.date),
                format_flow(line.view.amount, line.view.flow)
            ));
            ui.add_space(8.0);
            match line.status {
                LineStatus::Pending => self.draw_pending(ui, events, self.focus_index()),
                LineStatus::InBooks => {
                    if let Some(found) = self.in_books(line.view.line_no) {
                        ui.label(self.tr.tf(
                            "bank.in_books.certain",
                            &[("voucher", found.voucher.as_str())],
                        ));
                    }
                }
                LineStatus::Matched | LineStatus::Skipped => {
                    ui.label(status_label_in(line.status, &self.tr));
                }
            }
            if self.is_manual_open() {
                ui.separator();
                self.draw_manual(ui, events);
            }
        });
    }

    /// The actions for a waiting line: accept its suggestion, match it by hand, or set it aside.
    fn draw_pending(&self, ui: &mut Ui, events: &mut Vec<UiEvent>, index: usize) {
        let Some(line) = self.line_at(index) else {
            return;
        };
        if let Some(s) = self.suggestion_for(line.view.line_no) {
            let together = s.lines.len() > 1 || s.vouchers.len() > 1;
            let kind = kind_label_in(s.kind, &self.tr);
            let match_word = self.tr.t(if together {
                "bank.match.together"
            } else {
                "bank.match.single"
            });
            let confidence = confidence_label_in(s.confidence, &self.tr);
            let match_button = self.tr.t("bank.key.match");
            let skip = self.tr.t("bank.key.skip");
            ui.horizontal(|ui| {
                badge(ui, suggestion_badge(s.kind), &kind);
            });
            ui.label(format!("{match_word}{}", s.voucher_label));
            ui.weak(self.tr.tf(
                "bank.pending.confidence",
                &[
                    ("reason", s.reason.as_str()),
                    ("level", confidence.as_str()),
                ],
            ));
            ui.horizontal(|ui| {
                if button(ui, &match_button, Some("Enter"), ButtonKind::Primary).clicked() {
                    events.push(UiEvent::Accept(index));
                }
                if button(ui, &skip, Some("S"), ButtonKind::Secondary).clicked() {
                    events.push(UiEvent::Skip(index));
                }
            });
        } else if let Some(hint) = self.rule_hint(line.view.line_no) {
            ui.horizontal(|ui| {
                badge(
                    ui,
                    suggestion_badge(MatchKind::Rule),
                    &kind_label_in(MatchKind::Rule, &self.tr),
                );
            });
            ui.label(super::rules::action_words(hint, line.view.flow, &self.tr));
            ui.weak(self.tr.t("bank.rules.never_posts"));
        } else {
            ui.weak(match self.in_books(line.view.line_no) {
                Some(found) => self.tr.tf(
                    "bank.in_books.unclear",
                    &[("voucher", found.voucher.as_str())],
                ),
                None => self.tr.t("bank.pending.no_suggestion"),
            });
            let by_hand = self.tr.t("bank.key.match_by_hand");
            let skip = self.tr.t("bank.key.skip");
            ui.horizontal(|ui| {
                if button(ui, &by_hand, Some("M"), ButtonKind::Secondary).clicked() {
                    events.push(UiEvent::ToggleManual);
                }
                if button(ui, &skip, Some("S"), ButtonKind::Secondary).clicked() {
                    events.push(UiEvent::Skip(index));
                }
            });
        }
    }

    /// The assistant's suggestion on the focused line as a proposal card (the mock's
    /// `bank.ai-suggestions` side). The figures and the checks are the engine's; the provider
    /// named only the voucher, and its reason is not shown. Y or Ctrl+A accepts, N or Alt+D
    /// rejects.
    fn draw_ai_card(&self, ui: &mut Ui, events: &mut Vec<UiEvent>, s: &SuggestionView) {
        let index = self.focus_index();
        let Some(line) = self.line_at(index) else {
            return;
        };
        let facts = self.ai_facts.get(&line.view.line_no);
        let voucher = facts.map_or_else(|| s.voucher_label.clone(), |f| f.number.clone());
        let why = self.tr.t("bank.ai.why");
        let (accept, reject) = (crate::i18n::lit("Accept match"), crate::i18n::lit("Reject"));
        let edit = String::new();
        let place = match self.ai_tier {
            Some(crate::AiTier::Cloud) => crate::i18n::lit("Your cloud provider"),
            Some(crate::AiTier::Local | crate::AiTier::Off) | None => {
                crate::i18n::lit("This computer")
            }
        };
        let level = match s.confidence {
            super::Confidence::High => crate::ui::conf::Confidence::High,
            super::Confidence::Medium => crate::ui::conf::Confidence::Medium,
            super::Confidence::Low => crate::ui::conf::Confidence::Low,
        };
        let keys_free = !ui.ctx().egui_wants_keyboard_input();
        let action = crate::ui::prop::Prop::new(&why)
            .labels(&accept, &edit, &reject)
            .without_edit()
            .handles_keys(keys_free)
            .show(
                ui,
                |ui| {
                    ui.label(egui::RichText::new(crate::i18n::lit("Bank match")).strong());
                    ui.label(
                        egui::RichText::new(crate::i18n::lit("suggested by bank matching"))
                            .size(crate::theme::TEXT_META),
                    );
                    ui.end_row();
                    let _ = crate::ui::chip::chip(ui, &line.view.description);
                    // Rows of their own: chips do not wrap inside a row (see the 2B card).
                    ui.end_row();
                    let _ = crate::ui::chip::chip(ui, &place);
                    let _ = crate::ui::conf::conf(ui, level, &self.tr);
                },
                |ui| ai_body(ui, &self.tr, &voucher, &s.reason, facts, line.view.line_no),
                |ui| ai_checks(ui, &self.tr, &voucher, facts),
            );
        match action {
            Some(crate::ui::prop::PropAction::Accept) => events.push(UiEvent::Accept(index)),
            Some(crate::ui::prop::PropAction::Reject) => events.push(UiEvent::Skip(index)),
            Some(crate::ui::prop::PropAction::Edit) | None => {}
        }
    }

    /// The manual match panel: the open vouchers as choices, then the confirm button.
    fn draw_manual(&self, ui: &mut Ui, events: &mut Vec<UiEvent>) {
        ui.strong(self.tr.t("bank.manual.title"));
        ui.weak(self.tr.t("bank.manual.help"));
        let candidates = self.manual_candidates();
        if candidates.is_empty() {
            ui.label(self.tr.t("bank.manual.all_matched"));
        }
        for (j, v) in candidates.iter().enumerate() {
            let mut chosen = self.is_voucher_chosen(v.voucher);
            let text = format!(
                "{}{}  {}  {}",
                if j == self.manual_cursor_index() {
                    "> "
                } else {
                    "  "
                },
                format_line_date(v.date),
                v.label,
                format_flow(v.amount, v.flow),
            );
            if ui.checkbox(&mut chosen, text).changed() {
                events.push(UiEvent::Choose(v.voucher));
            }
        }
        let by_hand = self.tr.t("bank.key.match_by_hand");
        if button(ui, &by_hand, Some("Enter"), ButtonKind::Primary).clicked() {
            events.push(UiEvent::ConfirmManual);
        }
    }

    /// The reconciliation statement tab: the engine's rows as given, or the reason it is missing.
    fn draw_statement(&self, ui: &mut Ui) {
        match self.brs() {
            Outcome::Value(view) => {
                ui.strong(self.tr.tf(
                    "bank.statement.as_of",
                    &[("date", format_line_date(view.as_of).as_str())],
                ));
                let verdict = super::brs_verdict(view);
                let note_text = self.brs_note();
                if verdict == BrsVerdict::Unknown {
                    statement_lines(ui, &view.rows);
                    if let Some(text) = note_text {
                        note(ui, NoteKind::Info, text);
                    }
                } else {
                    // The mock's `.g-main` row (index.html:1819): the statement over a card that
                    // says whether the engine's difference is nil.
                    #[expect(clippy::float_arithmetic, reason = "the grid's fractions of the row")]
                    let (left, right) = {
                        let room = (ui.available_width() - GRID_GAP).max(0.0);
                        let right = (room * (MAIN_PARTS - MAIN_LEFT_PARTS) / MAIN_PARTS)
                            .max(VERDICT_MIN.min(room));
                        (room - right, right)
                    };
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        StripBuilder::new(ui)
                            .size(Size::exact(left))
                            .size(Size::exact(GRID_GAP))
                            .size(Size::exact(right))
                            .horizontal(|mut strip| {
                                strip.cell(|col| {
                                    statement_lines(col, &view.rows);
                                    if let Some(text) = note_text {
                                        note(col, NoteKind::Info, text);
                                    }
                                });
                                strip.empty();
                                strip.cell(|col| draw_verdict(col, verdict, &self.tr));
                            });
                    });
                }
            }
            Outcome::Unsupported(u) => {
                note(ui, NoteKind::Info, &unsupported_text(u));
            }
        }
    }
}

impl BankScreen {
    /// Asks where to save the reconciliation statement and writes it there (Ctrl+E on the
    /// statement tab). Cancelling writes nothing. Host mode has no export.
    pub(super) fn choose_export_file(&mut self) {
        if !self.is_worker() {
            return;
        }
        if let Some(path) = crate::ui::dialogs::save_file(
            &self.tr.t("bank.export.dialog_title"),
            Some("bank-reconciliation-statement.csv"),
            &[
                ("CSV", &["csv"]),
                (&self.tr.t("bank.export.excel"), &["xlsx"]),
            ],
        ) {
            self.export_statement_to(path);
        }
    }

    /// Asks the user for a statement file and queues it for the import. The file is read here,
    /// on the UI thread; the engine parses and checks it on the worker. A cancelled dialog does
    /// nothing. Host mode has no import.
    pub(super) fn choose_statement_file(&mut self) {
        if !self.is_worker() {
            return;
        }
        match import::pick_file(self.import_layout(), &self.tr) {
            Ok(Some(picked)) => {
                self.set_import_layout(picked.layout);
                self.queue_import(picked.bytes, picked.layout);
            }
            Ok(None) => {}
            Err(text) => self.import_notice = Some(text),
        }
    }
}

/// Width of the refusal's working table (`max-width:520px`, index.html:1738).
const REFUSAL_TABLE_WIDTH: f32 = 520.0;

/// The refusal for a file that does not add up (the mock's `bank.import-error`): a red note with
/// the working, every figure from the engine's [`ledgerly_api::BalanceRefusal`].
fn draw_balance_refusal(ui: &mut Ui, working: &ledgerly_api::BalanceRefusal, tr: &Tr) {
    note_with_icon(ui, NoteKind::Bad, Icon::Alert, |ui, ink| {
        ui.label(
            egui::RichText::new(tr.t("bank.refusal.title"))
                .font(bold_font(ui, crate::theme::TEXT_META))
                .color(ink),
        );
        ui.add_space(8.0);
        refusal_table(ui, working, ink, tr);
        ui.add_space(8.0);
        para(
            ui,
            &tr.t("bank.refusal.advice"),
            crate::theme::TEXT_META,
            ink,
        );
    });
}

/// How a row of the refusal's working looks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WorkingRow {
    /// A plain line.
    Plain,
    /// The computed closing balance, with the total rules.
    Total,
    /// The difference, in bold.
    Strong,
}

/// The working's rows, from the engine's figures: label, amount, look, and whether the label
/// carries the engine tag.
fn refusal_rows(
    w: &ledgerly_api::BalanceRefusal,
    tr: &Tr,
) -> Vec<(String, String, WorkingRow, bool)> {
    vec![
        (
            tr.t("bank.refusal.opening"),
            format::amount(w.opening),
            WorkingRow::Plain,
            false,
        ),
        (
            tr.tf("bank.refusal.lines_net", &[("n", &w.lines.to_string())]),
            format::amount(w.lines_net),
            WorkingRow::Plain,
            true,
        ),
        (
            tr.t("bank.refusal.computed"),
            format::amount(w.computed_closing),
            WorkingRow::Total,
            false,
        ),
        (
            tr.t("bank.refusal.stated"),
            format::amount(w.stated_closing),
            WorkingRow::Plain,
            false,
        ),
        (
            tr.t("bank.refusal.difference"),
            format::amount(w.difference),
            WorkingRow::Strong,
            false,
        ),
    ]
}

/// The working as a `table.t` in the note's ink: rules in the border colour, the computed line
/// with the total's rules.
fn refusal_table(ui: &mut Ui, w: &ledgerly_api::BalanceRefusal, ink: egui::Color32, tr: &Tr) {
    let width = ui.available_width().min(REFUSAL_TABLE_WIDTH);
    for (label, amount, look, engine) in refusal_rows(w, tr) {
        let height = match look {
            WorkingRow::Total => table::T_TOTAL_HEIGHT,
            WorkingRow::Plain | WorkingRow::Strong => table::T_ROW_HEIGHT,
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let (rule, bold) = match look {
            WorkingRow::Plain => {
                table::paint_cell_rule(ui, rect);
                (1.0, false)
            }
            WorkingRow::Total => {
                table::paint_total_rules(ui, rect);
                (3.0, true)
            }
            WorkingRow::Strong => {
                table::paint_cell_rule(ui, rect);
                (1.0, true)
            }
        };
        let font = if bold {
            bold_font(ui, TEXT_BODY)
        } else {
            FontId::proportional(TEXT_BODY)
        };
        table::paint_cell_text(
            ui,
            rect,
            rule,
            &label,
            font.clone(),
            ink,
            CellPlace::Left(table::CELL_PAD_X),
        );
        if engine {
            table::paint_engine_tag(ui, rect, &label, &font);
        }
        table::paint_cell_text(ui, rect, rule, &amount, font, ink, CellPlace::Right);
    }
}

/// Width of the amount column of the reconciliation statement (as the balance sheet's).
const BRS_AMOUNT_WIDTH: f32 = 200.0;

/// The reconciliation statement's lines in a card, drawn to the mock's `table.t` (index.html
/// lines 1741-1745): no heading line, each row styled by its [`BrsRowKind`].
fn statement_lines(ui: &mut Ui, rows: &[BrsRow]) {
    let t = tokens(ui);
    let k = kind(ui);
    Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(border_width(k), t.border))
        .corner_radius(RADIUS_M)
        .shadow(shadow_1(k))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            for row in rows {
                let height = statement_line_height(ui, row, width);
                let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                paint_statement_line(ui, rect, row);
            }
        });
}

/// The height of statement line `row` when the line is `width` wide: its usual height, or taller
/// when the label does not fit beside the amount column on one line and wraps onto more.
fn statement_line_height(ui: &Ui, row: &BrsRow, width: f32) -> f32 {
    let usual = brs_line_height(row.kind);
    let galley = statement_label_galley(ui, row, width);
    (galley.size().y + 2.0 * LABEL_PAD_Y).max(usual)
}

/// Vertical padding above and below a wrapped statement label.
const LABEL_PAD_Y: f32 = 8.0;

/// The depth a statement line's label is indented to.
fn statement_depth(kind: BrsRowKind) -> u8 {
    match kind {
        BrsRowKind::Uncleared => 1,
        BrsRowKind::Item => 2,
        BrsRowKind::Books
        | BrsRowKind::Expected
        | BrsRowKind::Statement
        | BrsRowKind::Difference => 0,
    }
}

/// The font of a statement line: bold for the books, expected and difference lines.
fn statement_font(ui: &Ui, kind: BrsRowKind) -> FontId {
    match kind {
        BrsRowKind::Books | BrsRowKind::Expected | BrsRowKind::Difference => {
            bold_font(ui, TEXT_BODY)
        }
        BrsRowKind::Uncleared | BrsRowKind::Item | BrsRowKind::Statement => {
            FontId::proportional(TEXT_BODY)
        }
    }
}

/// The label of `row` laid out to wrap before the amount column, in a line `width` wide.
fn statement_label_galley(ui: &Ui, row: &BrsRow, width: f32) -> std::sync::Arc<egui::Galley> {
    let room = (width - BRS_AMOUNT_WIDTH - table::indent(statement_depth(row.kind))).max(40.0);
    ui.painter().layout(
        crate::i18n::lit(&row.label),
        statement_font(ui, row.kind),
        tokens(ui).text,
        room,
    )
}

/// One line of the reconciliation statement: its fill and rules, the label and the amount.
fn paint_statement_line(ui: &Ui, rect: Rect, row: &BrsRow) {
    let t = tokens(ui);
    let plain = RowState {
        selected: false,
        hovered: false,
        sub: false,
    };
    let (rule, bold, depth) = match row.kind {
        BrsRowKind::Books => {
            table::paint_row(ui, rect, RowState { sub: true, ..plain });
            (1.0, true, 0)
        }
        BrsRowKind::Uncleared => {
            table::paint_row(ui, rect, plain);
            (1.0, false, 1)
        }
        BrsRowKind::Expected => {
            table::paint_total_rules(ui, rect);
            (3.0, true, 0)
        }
        BrsRowKind::Item => {
            table::paint_row(ui, rect, plain);
            (1.0, false, 2)
        }
        BrsRowKind::Statement => {
            table::paint_row(ui, rect, plain);
            (1.0, false, 0)
        }
        BrsRowKind::Difference => {
            table::paint_row(ui, rect, plain);
            (1.0, true, 0)
        }
    };
    let font = if bold {
        bold_font(ui, TEXT_BODY)
    } else {
        FontId::proportional(TEXT_BODY)
    };
    // The label wraps before the amount column; its lines are centred in the row.
    let galley = statement_label_galley(ui, row, rect.width());
    let y = rect.top() + (rect.height() - rule - galley.size().y) / 2.0;
    ui.painter().with_clip_rect(rect).galley(
        pos2(rect.left() + table::indent(depth), y),
        galley,
        t.text,
    );
    table::paint_cell_text(
        ui,
        rect,
        rule,
        &format::amount(row.amount),
        font,
        t.text,
        CellPlace::Right,
    );
}

/// Gap between the statement and its card (the mock's grid gap).
const GRID_GAP: f32 = 16.0;
/// The mock's `.g-main` columns, `minmax(0,1.55fr) minmax(320px,1fr)`.
const MAIN_LEFT_PARTS: f32 = 1.55;
/// The two columns' parts together.
const MAIN_PARTS: f32 = 2.55;
/// The card's least width.
const VERDICT_MIN: f32 = 320.0;

/// The card beside the statement: Reconciled with a check, or Not yet reconciled, and one
/// sentence. The words say only what the engine's Difference line says.
fn draw_verdict(ui: &mut Ui, verdict: BrsVerdict, tr: &Tr) {
    let t = tokens(ui);
    let (title, glyph, text) = match verdict {
        BrsVerdict::Reconciled => (
            tr.t("bank.verdict.ok_title"),
            Some(Icon::Check),
            tr.t("bank.verdict.ok_text"),
        ),
        BrsVerdict::NotYet | BrsVerdict::Unknown => (
            tr.t("bank.verdict.not_title"),
            None,
            tr.t("bank.verdict.not_text"),
        ),
    };
    card(ui, |ui| {
        ui.set_min_width(ui.available_width());
        crate::ui::mock_table::panel_title(ui, glyph, &title);
        para(ui, &text, TEXT_BODY, t.text_2);
    });
}

/// The body of the assistant's card: what it matches, the engine's reason and the two amounts.
fn ai_body(
    ui: &mut Ui,
    tr: &Tr,
    voucher: &str,
    reason: &str,
    facts: Option<&super::AiFacts>,
    line_no: u32,
) {
    let t = tokens(ui);
    ui.label(egui::RichText::new(tr.tf("bank.ai.matches", &[("voucher", voucher)])).strong());
    para(ui, reason, crate::theme::TEXT_META, t.text_2);
    let Some(f) = facts else {
        return;
    };
    let amount = format::amount(f.amount);
    let voucher_row = match f.voucher_date {
        Some(date) => format!("{voucher} ({})", format::date(date)),
        None => voucher.to_owned(),
    };
    egui::Grid::new(("bank-ai-figures", line_no))
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(egui::RichText::new(crate::i18n::lit("Bank line")).color(t.text_2));
            ui.label(&amount);
            ui.end_row();
            ui.label(egui::RichText::new(voucher_row).color(t.text_2));
            ui.label(&amount);
            ui.end_row();
        });
}

/// The engine's checks on the assistant's card.
fn ai_checks(ui: &mut Ui, tr: &Tr, voucher: &str, facts: Option<&super::AiFacts>) {
    let t = tokens(ui);
    let mut lines = vec![
        tr.t("bank.ai.check.equal"),
        tr.tf("bank.ai.check.unmatched", &[("voucher", voucher)]),
    ];
    if let Some(f) = facts {
        lines.push(tr.tf(
            "bank.ai.check.days",
            &[("days", f.days_apart.to_string().as_str())],
        ));
    }
    for text in lines {
        ui.horizontal_wrapped(|ui| {
            crate::ui::icon::icon(ui, Icon::Check, t.ok);
            ui.label(
                egui::RichText::new(text)
                    .size(crate::theme::TEXT_META)
                    .color(t.ok),
            );
        });
    }
}

#[cfg(test)]
mod a11y_names {
    use super::*;

    #[test]
    fn a_long_uncleared_line_wraps_and_grows_the_row_instead_of_running_under_the_amount() {
        // derived: the mock shows "... Kaveri Packaging Pvt Ltd . cheque 004512" whole. In a
        // statement 400 points wide the label has 400 - 200 (amount column) - 16 (indent)
        // = 184 points, far less than the 70-odd characters need at body size, so the label
        // wraps onto two or more lines and the row is taller than the usual 34 points.
        let ctx = egui::Context::default();
        let row = BrsRow {
            label:
                "12 Nov 2026 \u{b7} PY/0321 \u{b7} Kaveri Packaging Pvt Ltd \u{b7} cheque 004512"
                    .to_owned(),
            amount: ledgerly_core::Paise::new(1_250_000),
            kind: BrsRowKind::Item,
        };
        let usual = crate::screens::bank::brs_line_height(row.kind);
        let mut taller = false;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            taller = statement_line_height(ui, &row, 400.0) > usual;
        })
        .drop_without_applying_deltas();
        assert!(taller, "the long label must wrap and make the row taller");
        let short = BrsRow {
            label: "Cheque 1".to_owned(),
            ..row
        };
        let mut same = false;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            same = (statement_line_height(ui, &short, 400.0) - usual).abs() < f32::EPSILON;
        })
        .drop_without_applying_deltas();
        assert!(same, "a short label keeps the usual height");
    }

    #[test]
    fn a_statement_line_reads_its_cells_and_leaves_out_the_empty_ones() {
        // derived: the columns are Date, Narration, Withdrawal, Deposit, Match, Action; a
        // withdrawal leaves Deposit empty, and an empty cell is not spoken.
        let name = line_name(&[
            "03-11-2026",
            "NEFT RAMESH",
            "1,200.00",
            "",
            "Not matched",
            "Set aside",
        ]);
        assert_eq!(
            name,
            "03-11-2026, NEFT RAMESH, 1,200.00, Not matched, Set aside"
        );
    }
}
