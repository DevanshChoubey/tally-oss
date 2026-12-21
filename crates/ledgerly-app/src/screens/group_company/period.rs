//! The period field of a group's reports (mock `group.period`): Alt+F2 opens it, filled with the
//! period on screen. It is the same From and To field as the other reports have, and the dates are
//! typed the same way. Whether the dates can be had (before the group starts, before a member's
//! books) is the API's to say, and its refusal is shown in words by the report screen.

use egui::{Id, Key, Modifiers, RichText};
use ledgerly_core::{Date, Period, PeriodError};

use crate::i18n::lit;
use crate::screens::report_view::{PeriodTextError, parse_period_text};
use crate::screens::voucher_sheet::select_all;
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::card::card;
use crate::ui::form::line;
use crate::ui::note::{NoteKind, note};
use crate::ui::tokens;

/// `date` the way the fields take it: `DD-MM-YYYY`.
pub(super) fn typed_date(date: Date) -> String {
    format!(
        "{:02}-{:02}-{}",
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}

/// What the open field asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Edit {
    /// Use the dates typed.
    Apply,
    /// Close the field and keep the period.
    Cancel,
}

/// The open period field.
#[derive(Debug)]
pub(super) struct PeriodEdit {
    from: String,
    to: String,
    on_to: bool,
    focus_pending: bool,
    error: Option<String>,
}

impl PeriodEdit {
    /// A field filled with `current`, the first day and the last of the period on screen.
    pub(super) fn open(current: Option<(Date, Date)>) -> Self {
        let (from, to) = current.map_or_else(
            || (String::new(), String::new()),
            |(from, to)| (typed_date(from), typed_date(to)),
        );
        Self {
            from,
            to,
            on_to: false,
            focus_pending: true,
            error: None,
        }
    }

    /// Types the two dates (for a capture or a test that does not drive the text fields).
    pub(super) fn set(&mut self, from: &str, to: &str) {
        from.clone_into(&mut self.from);
        to.clone_into(&mut self.to);
    }

    /// The period typed, or what is wrong with the text, in the language on screen. The text is
    /// kept in the field either way.
    pub(super) fn period(&mut self) -> Option<Period> {
        match parse_period_text(&self.from, &self.to) {
            Ok(period) => {
                self.error = None;
                Some(period)
            }
            Err(
                PeriodTextError::NotADate { .. } | PeriodTextError::Period(PeriodError::OutOfRange),
            ) => {
                self.error = Some(lit("Type each date as DD-MM-YYYY."));
                None
            }
            Err(PeriodTextError::Period(PeriodError::Reversed { .. })) => {
                self.error = Some(lit("The start date is after the end date."));
                None
            }
        }
    }

    /// The words under the field when the dates typed are not a period.
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Enter applies, Esc cancels, Tab goes between the two dates. Every other key is the text
    /// field's, so the report's own keys do not fire while a date is typed.
    pub(super) fn keys(&mut self, input: &mut egui::InputState) -> Option<Edit> {
        if input.consume_key(Modifiers::NONE, Key::Escape) {
            return Some(Edit::Cancel);
        }
        if input.consume_key(Modifiers::NONE, Key::Enter) {
            return Some(Edit::Apply);
        }
        if input.consume_key(Modifiers::NONE, Key::Tab) {
            self.on_to = !self.on_to;
            self.focus_pending = true;
        }
        None
    }

    /// Draws the field and its two buttons; a click on a button is what it asks for.
    pub(super) fn draw(&mut self, ui: &mut egui::Ui) -> Option<Edit> {
        let t = tokens(ui);
        let mut asked = None;
        let mut wanted = None;
        card(ui, |ui| {
            ui.label(
                RichText::new(lit("Period (DD-MM-YYYY)"))
                    .size(TEXT_META)
                    .color(t.text_2),
            );
            if let Some(why) = &self.error {
                note(ui, NoteKind::Bad, why);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(lit("From")).size(TEXT_BODY).color(t.text));
                let (from_id, to_id) = (
                    Id::unique("group_period_from"),
                    Id::unique("group_period_to"),
                );
                if self.focus_pending {
                    // A date typed replaces the one the field was filled with.
                    select_all(ui.ctx(), from_id, self.from.chars().count());
                    select_all(ui.ctx(), to_id, self.to.chars().count());
                }
                let from = ui.add(
                    line(&mut self.from)
                        .id(from_id)
                        .desired_width(110.0),
                );
                ui.label(RichText::new(lit("To")).size(TEXT_BODY).color(t.text));
                let to = ui.add(
                    line(&mut self.to)
                        .id(to_id)
                        .desired_width(110.0),
                );
                if std::mem::take(&mut self.focus_pending) {
                    wanted = Some(if self.on_to { to } else { from });
                }
            });
            ui.horizontal(|ui| {
                if button(ui, &lit("Apply"), Some("Enter"), ButtonKind::Primary).clicked() {
                    asked = Some(Edit::Apply);
                }
                if button(ui, &lit("Cancel"), Some("Esc"), ButtonKind::Secondary).clicked() {
                    asked = Some(Edit::Cancel);
                }
            });
        });
        // egui also acts on the Tab press by itself: the widget drawn after the field that had the
        // keyboard takes it. After the To field that is Apply, so the keyboard is given last.
        if let Some(field) = wanted {
            field.request_focus();
        }
        asked
    }
}
