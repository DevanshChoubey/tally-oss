//! The company another computer keeps (round s30): asks that computer every few seconds for what
//! was saved there, and says on every screen when it does not answer (mock `home.host-lost`).

use std::time::Duration;

use egui::{Key, Modifiers, RichText};
use ledgerly_api::{Api, ApiError};

use crate::AppCtx;
use crate::i18n::{t, tf};
use crate::screens::lan::clock_text;
use crate::theme::TEXT_META;
use crate::ui::button::{ButtonKind, button};
use crate::ui::icon::Icon;
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::{a11y, bold_font, para_text};
use crate::worker::{Poll, Ticket};

/// Seconds between two questions while the other computer answers, and while it does not.
const EVERY: f64 = 2.0;
const EVERY_LOST: f64 = 10.0;

/// What the last questions brought.
#[derive(Debug, Default)]
pub(super) struct Watch {
    asked: Option<Ticket<bool>>,
    /// When to ask again, in egui's time.
    next: f64,
    /// The time of the last answer, as the banner says it.
    answered: Option<String>,
    /// The company the fields above are about.
    epoch: u64,
}

/// Takes what the other computer saved. Whether it answered.
fn ask(api: &mut Api) -> bool {
    match api.catch_up() {
        Ok(changed) => {
            if changed {
                super::submit::note_changed();
            }
            true
        }
        // Nobody is signed in here: the keeper gives nothing until someone does, and it answered.
        Err(ApiError::SignInRequired) => true,
        Err(e) => {
            if !matches!(e, ApiError::Shared(_)) {
                tracing::warn!(error = %e, "the newest books could not be read");
            }
            false
        }
    }
}

impl Watch {
    /// Runs each frame, before the shell looks for changed books.
    pub(super) fn tick(&mut self, ctx: &egui::Context, app: &mut AppCtx) {
        let epoch = app.company_epoch();
        if self.epoch != epoch {
            *self = Self {
                epoch,
                ..Self::default()
            };
        }
        if app.shared.is_some() {
            // What the other computers save shows here too.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let (Some(joined), Some(worker)) = (app.joined.as_mut(), app.api.as_ref()) else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if let Some(ticket) = self.asked.as_mut() {
            match ticket.poll() {
                Poll::Ready(true) => {
                    self.answered = Some(clock_text(time::OffsetDateTime::now_utc()));
                    joined.lost = None;
                    self.wait(now + EVERY);
                }
                Poll::Ready(false) => {
                    if joined.lost.is_none() {
                        let opened = || clock_text(time::OffsetDateTime::now_utc());
                        joined.lost = Some(self.answered.clone().unwrap_or_else(opened));
                    }
                    self.wait(now + EVERY_LOST);
                }
                Poll::Pending | Poll::Taken => {}
                Poll::Lost => self.wait(now + EVERY_LOST),
            }
        } else if now >= self.next {
            self.asked = Some(worker.run(ask));
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn wait(&mut self, until: f64) {
        self.asked = None;
        self.next = until;
    }

    /// Asks again at once ("Connect again").
    pub(super) fn now(&mut self) {
        self.next = 0.0;
    }
}

/// "The computer that keeps this company does not answer", on top of every screen. Whether the
/// user asked to connect again.
pub(super) fn banner(ui: &mut egui::Ui, time: &str) -> bool {
    let mut again = false;
    let response = note_with_icon(ui, NoteKind::Bad, Icon::Alert, |ui, ink| {
        let row = egui::vec2(ui.available_width(), crate::ui::button::BUTTON_HEIGHT);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(row, layout, |ui| {
            again = button(
                ui,
                &t("lan.lost.again"),
                Some("Alt+R"),
                ButtonKind::Secondary,
            )
            .clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let bold = bold_font(ui, TEXT_META);
                    ui.label(RichText::new(t("lan.lost.title")).font(bold).color(ink));
                    let text = tf("lan.lost.text", &[("time", time)]);
                    ui.label(para_text(&text, TEXT_META, ink));
                });
            });
        });
    });
    a11y::name(ui, &response, egui::Role::Alert, &t("lan.lost.title"));
    ui.add_space(12.0);
    again
}

/// Alt+R, when the screen did not take it for itself.
pub(super) fn again_key(ui: &egui::Ui) -> bool {
    ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::R))
}
