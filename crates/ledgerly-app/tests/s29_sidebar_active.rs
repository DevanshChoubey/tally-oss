//! Round s29, UX review F-34: the active sidebar row and a focused row must not look alike.
//!
//! The review found two rows highlighted at once in nearly the same tint, one focused and one the
//! active screen. Its recommendation, taken: the active row keeps the accent fill and gets a 3px
//! bar at its left in the accent colour; a focused row gets only the focus ring; hover keeps its
//! own fill. The mock carries it (`design/mock-v2/index.html`, `nav.side
//! button[aria-current="page"]`, `box-shadow:inset 3px 0 0 var(--accent)`).
//!
//! Provenance: look, `derived` from that recommendation and the mock rule.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::float_cmp,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::keymap_map::KeymapScreen;
use ledgerly_app::shell::Shell;
use ledgerly_app::theme::{ThemeKind, apply, tokens};

fn walk(
    shape: &egui::Shape,
    rects: &mut Vec<(Rect, egui::Color32)>,
    texts: &mut Vec<(String, Rect)>,
) {
    match shape {
        egui::Shape::Rect(r) => rects.push((r.rect, r.fill)),
        egui::Shape::Text(t) => texts.push((
            t.galley.text().to_owned(),
            Rect::from_min_size(t.pos, t.galley.size()),
        )),
        egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, rects, texts)),
        egui::Shape::Noop
        | egui::Shape::Circle(_)
        | egui::Shape::Ellipse(_)
        | egui::Shape::LineSegment { .. }
        | egui::Shape::Path(_)
        | egui::Shape::Band(_)
        | egui::Shape::Mesh(_)
        | egui::Shape::QuadraticBezier(_)
        | egui::Shape::CubicBezier(_)
        | egui::Shape::Callback(_) => {}
    }
}

#[test]
fn the_active_row_has_a_three_point_accent_bar_at_its_left() {
    let ctx = egui::Context::default();
    apply(&ctx, ThemeKind::Light);
    let accent = tokens(ThemeKind::Light).accent;
    let mut shell = Shell::new(Box::new(KeymapScreen::default()));
    let (mut rects, mut texts) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        rects.clear();
        texts.clear();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| shell.show(ui));
        for c in &out.shapes {
            walk(&c.shape, &mut rects, &mut texts);
        }
        out.drop_without_applying_deltas();
    }
    let (_, label) = texts
        .iter()
        // The sidebar's label sits right of its icon (row padding 10 + icon 16 + gap 10 from
        // the 8-point sidebar padding), so left of 208 and right of 30; the key bar's words start
        // at the window's left edge.
        .find(|(t, r)| t == "Keyboard map" && r.left() > 30.0 && r.left() < 208.0)
        .expect("the sidebar lists Keyboard map");
    let bars: Vec<&(Rect, egui::Color32)> = rects
        .iter()
        .filter(|(r, fill)| {
            *fill == accent
                && (r.width() - 3.0).abs() < 0.01
                && r.top() <= label.center().y
                && r.bottom() >= label.center().y
                && r.right() <= label.left()
        })
        .collect();
    assert_eq!(
        bars.len(),
        1,
        "accent bars on the Keyboard map row: {bars:?}"
    );
}
