//! Scrolling a table that is wider than its place by keyboard (round s111).
//!
//! The shell reads the keys ([`crate::keymap::Action::ScrollLeft`] and `ScrollRight`) before
//! anything draws and calls [`ask`]; every table that scrolls sideways is drawn by [`table`], or
//! calls [`follow`] in its own scroll area, and moves in the same frame. No screen reads the keys.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::style::ScrollAnimation;
use egui::{Context, Id, ScrollArea, Ui};

/// A way across a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Towards the first column.
    Left,
    /// Towards the last column.
    Right,
}

/// The part of the visible width one press moves: a column cut by the edge is whole after it.
const PART: f32 = 0.75;

fn slot() -> Id {
    Id::unique("ledgerly-sideways")
}

/// Asks the wide tables drawn in this pass to scroll to `side`.
pub fn ask(ctx: &Context, side: Side) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(slot(), (pass, side)));
    ctx.request_repaint();
}

/// The side asked for in this pass, if any.
fn asked(ctx: &Context) -> Option<Side> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Side)>(slot()))
        .filter(|(at, _)| *at == pass)
        .map(|(_, side)| side)
}

/// Draws `add` in an area that scrolls sideways with the wheel, its bar and the keyboard.
pub fn table<R>(ui: &mut Ui, salt: impl egui::AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::horizontal()
        .id_salt(salt)
        .show(ui, |ui| {
            follow(ui);
            add(ui)
        })
        .inner
}

/// Called with the content of an area that scrolls sideways: moves it to the side asked for in
/// this pass. The area stops at its own edge.
pub fn follow(ui: &Ui) {
    let Some(side) = asked(ui.ctx()) else {
        return;
    };
    let step = ui.clip_rect().width() * PART;
    // The columns on the right come into sight when the content moves to the left.
    let across = match side {
        Side::Left => step,
        Side::Right => -step,
    };
    ui.scroll_with_delta_animation(egui::vec2(across, 0.0), ScrollAnimation::none());
}
