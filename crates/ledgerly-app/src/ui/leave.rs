//! Esc on a form with something typed in it (round s110).
//!
//! The first Esc says that the form has changes and the second leaves it, in the words the masters'
//! forms use ("This form has changes. Press Esc again to discard them."). A form asks at the start
//! of its frame, before it reads its keys, so none of its own code changes.
//!
//! What counts is what the user typed, pasted or deleted in a field, not a comparison of drafts: a
//! form that fills itself is left with one Esc.

use egui::{Align2, Area, Context, Event, Frame, Id, ImeEvent, Key, Modifiers, Order, Ui, vec2};

use super::note::{NoteKind, note};

/// Whether an open form holds typed text, and whether Esc has been pressed on it once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Typed {
    typed: bool,
    asked: bool,
}

impl Typed {
    /// Takes this frame's Esc when the `open` form has typed text the user has not agreed to lose,
    /// and shows what the next Esc does. With no form open, nothing is held.
    ///
    /// Esc is left to a pick list that is open over the form.
    pub fn guard(&mut self, ui: &Ui, open: bool) {
        if !open {
            *self = Self::default();
            return;
        }
        let ctx = ui.ctx();
        if types(ctx) {
            *self = Self {
                typed: true,
                asked: false,
            };
        }
        let quiet = self.typed && !self.asked && !super::pick::focused_list_open(ctx);
        if quiet && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.asked = true;
        }
        if self.asked {
            say(ctx);
        }
    }

    /// The form's text is saved: Esc leaves it at once until something else is typed.
    pub fn saved(&mut self) {
        *self = Self::default();
    }

    /// Whether the next Esc leaves the form with its text lost.
    #[must_use]
    pub fn is_asking(&self) -> bool {
        self.asked
    }
}

/// Whether this frame changes the text of the field that has the keyboard. Hindi typed through an
/// input method arrives as its committed text.
fn types(ctx: &Context) -> bool {
    ctx.text_edit_focused()
        && ctx.input(|i| {
            let deletes = i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete);
            deletes
                || i.events.iter().any(|event| {
                    matches!(event, Event::Cut)
                        || matches!(
                            event,
                            Event::Text(t) | Event::Paste(t) | Event::Ime(ImeEvent::Commit(t))
                                if !t.is_empty()
                        )
                })
        })
}

/// The words over the foot of the page.
fn say(ctx: &Context) {
    Area::new(Id::unique("ledgerly-leave-form"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -48.0))
        .show(ctx, |ui| {
            Frame::new().show(ui, |ui| {
                ui.set_max_width(440.0);
                note(
                    ui,
                    NoteKind::Warn,
                    &crate::i18n::t("masters.notice.unsaved"),
                );
            });
        });
}
