//! Round s30: the mouse wheel scrolls a type-ahead list. The highlighted entry is brought into
//! view when the highlight moves (UX review F-06, "Up and Down move the highlight, which always
//! scrolls into view"), not on every frame, which held the list at the highlight and undid every
//! turn of the wheel (found when the capture of `masters.create-ledger` could not reach "Sundry
//! Debtors" in the Under list).
//!
//! Provenance: `derived` from the rule above; no figure is involved.

#![allow(
    clippy::unwrap_used,
    clippy::float_arithmetic,
    reason = "test code: rule B2 lets tests unwrap; positions are in points"
)]

use egui::{Event, Id, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::voucher_sheet::type_ahead;

/// The field the list hangs under.
const FIELD: Rect = Rect {
    min: Pos2::new(100.0, 100.0),
    max: Pos2::new(500.0, 132.0),
};

fn entries() -> Vec<String> {
    (1..=30).map(|n| format!("Group {n:02}")).collect()
}

/// One frame of the list with entry 0 highlighted. Gives the entry clicked and the list's rect.
fn frame(ctx: &egui::Context, time: f64, events: Vec<Event>) -> (Option<usize>, Rect) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        time: Some(time),
        focused: true,
        events,
        ..RawInput::default()
    };
    let mut out = (None, Rect::NOTHING);
    ctx.run_ui(input, |ui| {
        let (rect, clicked) = type_ahead(ui, Id::unique("under"), FIELD, "Groups", &entries(), 0);
        out = (clicked, rect);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn the_wheel_scrolls_the_list_past_the_highlighted_entry() {
    let ctx = egui::Context::default();
    let (_, list) = frame(&ctx, 0.0, Vec::new());
    let over = list.center();
    let mut time = 0.0;
    for _ in 0..40 {
        time += 0.05;
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -150.0),
            phase: egui::TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, time, vec![Event::PointerMoved(over), wheel]);
    }
    for _ in 0..20 {
        time += 0.1;
        frame(&ctx, time, vec![Event::PointerMoved(over)]);
    }
    // A click on the row just under the caption: an entry well down the list, not the first.
    let row = Pos2::new(list.center().x, list.top() + 6.0 + 18.0 + 15.0);
    let press = |pressed| Event::PointerButton {
        pos: row,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(
        &ctx,
        time + 0.1,
        vec![Event::PointerMoved(row), press(true)],
    );
    let (clicked, _) = frame(&ctx, time + 0.2, vec![press(false)]);
    let clicked = clicked.unwrap();
    assert!(clicked > 10, "the click landed on entry {clicked}");
}
