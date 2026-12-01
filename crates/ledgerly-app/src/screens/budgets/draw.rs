//! Drawing the budgets screen to the mock's `SCREENS['budgets']`: the budgets, the lines of the
//! budget on the cursor and the open form.

use egui::{RichText, Ui};

use crate::i18n::{t, tf};
use crate::screens::home::draw::title;
use crate::screens::voucher_sheet::FIELD_HEIGHT;
use crate::theme::{TEXT_BODY, TEXT_INPUT, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card_flush;
use crate::ui::icon::Icon;
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::{a11y, para_text, tokens};

use super::parse::amount_text;
use super::{BUDGET_COLUMNS, BudgetForm, BudgetsState, Form, LineForm, LineRow};

/// The left of the page: the budgets, or the note saying there are none. Returns the row
/// clicked, when one was.
pub(super) fn draw_left(ui: &mut Ui, state: &BudgetsState, selected: usize) -> Option<usize> {
    let rows = match state {
        BudgetsState::Loading => {
            // The list is on its way: lines to come, never a count (s28).
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("budgets.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
            return None;
        }
        BudgetsState::Failed(why) => {
            icon_note(ui, NoteKind::Bad, &tf("budgets.failed", &[("why", why)]));
            return None;
        }
        BudgetsState::Ready(rows) => rows,
    };
    if rows.is_empty() {
        icon_note(ui, NoteKind::Warn, &t("budgets.empty"));
        return None;
    }
    let mut clicked = None;
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let head = [
            t("budgets.col.budget"),
            t("budgets.col.under"),
            t("budgets.col.from"),
            t("budgets.col.to"),
            t("budgets.col.lines"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let cells = rows
            .iter()
            .map(|b| {
                vec![
                    mock_table::text_owned(b.name.clone()),
                    mock_table::text_owned(b.under.clone().unwrap_or_else(|| t("budgets.primary"))),
                    mock_table::text_owned(crate::ui::format::date(b.period.from())),
                    mock_table::text_owned(crate::ui::format::date(b.period.to())),
                    mock_table::text_owned(b.lines.len().to_string()),
                ]
            })
            .collect();
        let (_, lines) =
            mock_table::table_rows(ui, &BUDGET_COLUMNS, Some(&head), cells, Some(selected));
        for (at, (line, b)) in lines.iter().zip(rows).enumerate() {
            let response = ui.interact(
                *line,
                ui.make_persistent_id(("budget-row", at)),
                egui::Sense::click(),
            );
            a11y::name(ui, &response, egui::Role::Row, &b.name);
            if response.clicked() {
                clicked = Some(at);
            }
        }
    });
    clicked
}

/// The lines of the budget on the cursor, then the screen's keys as keycaps.
pub(super) fn draw_lines(ui: &mut Ui, state: &BudgetsState, selected: usize) {
    let budget = match state {
        BudgetsState::Ready(rows) => rows.get(selected),
        BudgetsState::Loading | BudgetsState::Failed(_) => None,
    };
    match budget {
        Some(b) => title(ui, &tf("budgets.lines.title", &[("name", &b.name)])),
        None => title(ui, &t("budgets.lines.none_title")),
    }
    let lines: &[LineRow] = budget.map_or(&[], |b| &b.lines);
    if budget.is_some() && lines.is_empty() {
        let tk = tokens(ui);
        ui.label(
            RichText::new(t("budgets.lines.empty"))
                .size(TEXT_META)
                .color(tk.text_3),
        );
    } else if !lines.is_empty() {
        let head = [
            t("budgets.col.master"),
            t("budgets.col.how"),
            t("budgets.col.amount"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let rows = lines
            .iter()
            .map(|l| {
                vec![
                    mock_table::text_owned(l.master.clone()),
                    mock_table::muted_owned(l.how.clone()),
                    mock_table::text_owned(amount_text(l.amount)),
                ]
            })
            .collect();
        mock_table::table(
            ui,
            &[Width::Rest, Width::Fixed(150.0), Width::Fixed(120.0)],
            Some(&head),
            rows,
        );
    }
    ui.add_space(8.0);
    let keys = [
        ("Enter", "budgets.key.open"),
        ("T", "budgets.key.trial"),
        ("Alt+C", "budgets.key.new"),
        ("Alt+L", "budgets.key.line"),
        ("Alt+D", "budgets.key.remove"),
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

/// A note over the whole width with the mock's icon at its left.
pub(super) fn icon_note(ui: &mut Ui, kind: NoteKind, text: &str) {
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

/// One labelled single-line field with a hint under it.
fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, focus: bool) {
    let tk = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(tk.text_2));
    let edit = egui::TextEdit::singleline(text)
        .font(egui::FontId::proportional(TEXT_INPUT))
        .align(egui::Align2::LEFT_CENTER)
        .min_size(egui::vec2(0.0, FIELD_HEIGHT))
        .desired_width(ui.available_width());
    let response = a11y::text_edit(ui, label, edit);
    if focus {
        response.request_focus();
    }
    ui.label(RichText::new(hint).size(TEXT_META).color(tk.text_3));
    ui.add_space(10.0);
}

/// The open form; returns whether Save and Close were clicked.
pub(super) fn draw_form(
    ui: &mut Ui,
    form: &mut Form,
    error: Option<&str>,
    focus: bool,
) -> (bool, bool) {
    match form {
        Form::Budget(f) => budget_fields(ui, f, focus),
        Form::Line(f) => line_fields(ui, f, focus),
    }
    if let Some(error) = error {
        icon_note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let (mut save, mut close) = (false, false);
    ui.horizontal(|ui| {
        save = button(
            ui,
            &t("budgets.btn.save"),
            Some("Ctrl+A"),
            ButtonKind::Primary,
        )
        .clicked();
        close = button(
            ui,
            &t("budgets.btn.close"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked();
    });
    (save, close)
}

/// The new budget form's fields.
fn budget_fields(ui: &mut Ui, f: &mut BudgetForm, focus: bool) {
    title(ui, &t("budgets.form.title"));
    field(
        ui,
        &t("budgets.form.name"),
        &mut f.name,
        &t("budgets.hint.name"),
        focus,
    );
    field(
        ui,
        &t("budgets.form.under"),
        &mut f.under,
        &t("budgets.hint.under"),
        false,
    );
    ui.columns(2, |cols| {
        if let [left, right] = cols {
            field(
                left,
                &t("budgets.form.from"),
                &mut f.from,
                &t("budgets.hint.date"),
                false,
            );
            field(
                right,
                &t("budgets.form.to"),
                &mut f.to,
                &t("budgets.hint.date"),
                false,
            );
        }
    });
}

/// The budget line form's fields.
fn line_fields(ui: &mut Ui, f: &mut LineForm, focus: bool) {
    title(ui, &t("budgets.line.title"));
    field(
        ui,
        &t("budgets.line.budget"),
        &mut f.budget,
        &t("budgets.hint.budget"),
        false,
    );
    field(
        ui,
        &t("budgets.line.master"),
        &mut f.master,
        &t("budgets.hint.master"),
        focus,
    );
    field(
        ui,
        &t("budgets.line.how"),
        &mut f.how,
        &t("budgets.hint.how"),
        false,
    );
    ui.columns(2, |cols| {
        if let [left, right] = cols {
            field(
                left,
                &t("budgets.line.amount"),
                &mut f.amount,
                &t("budgets.hint.amount"),
                false,
            );
            field(
                right,
                &t("budgets.line.side"),
                &mut f.side,
                &t("budgets.hint.side"),
                false,
            );
        }
    });
}
