//! S52: the foot box's total row never draws its amount over a long label.
//!
//! Found in the round s52 capture of `contra.alter-forex`: the contra's foot box names the
//! credited account, "Saptagiri Commercial Bank A/c after", and in the box's 340 points the label,
//! the engine tag and the amount 5,67,640.00 ran into each other. The mock's `.taxrow` keeps each
//! label and amount apart; an amount that has no room beside the label goes under it.
//!
//! Provenance: derived from the mock's tax box (`.taxbox .taxrow`, label left, amount right,
//! never overlapping) and the capture named above.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::accesskit::{Node, Role, TreeUpdate};
use egui::{Context, Pos2, RawInput, Rect, Ui, UiBuilder, Vec2};
use ledgerly_app::screens::voucher_sheet::{FOOT_BOX_WIDTH, Total, taxbox};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::ui::prov::ProvKind;

fn tree(mut body: impl FnMut(&mut Ui)) -> TreeUpdate {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, ThemeKind::Light);
    let mut last = None;
    for _ in 0..3 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(input, &mut body);
        last = out.platform_output.accesskit_update.take();
        out.drop_without_applying_deltas();
    }
    last.expect("AccessKit is enabled")
}

fn label<'a>(update: &'a TreeUpdate, text: &str) -> &'a Node {
    update
        .nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.role() == Role::Label && n.value().or(n.label()) == Some(text))
        .unwrap_or_else(|| panic!("no label {text:?}"))
}

#[test]
fn a_long_total_label_and_its_amount_do_not_overlap() {
    let update = tree(|ui| {
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(FOOT_BOX_WIDTH, 400.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        taxbox(
            &mut child,
            &[("Transfer".to_owned(), "41,500.00".to_owned())],
            Some(&Total {
                label: "Saptagiri Commercial Bank A/c after",
                value: "5,67,640.00",
                tag: Some(ProvKind::Engine),
                bad: false,
            }),
        );
    });
    let a = label(&update, "Saptagiri Commercial Bank A/c after")
        .bounds()
        .unwrap();
    let b = label(&update, "5,67,640.00").bounds().unwrap();
    let apart = a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0;
    assert!(apart, "label {a:?} and amount {b:?} overlap");
    // And the amount stays in the box: inside its right edge, on the line under the label at
    // most (one line is under 30 points at this size).
    let row = label(&update, "41,500.00").bounds().unwrap();
    assert!(
        f64::from(10.0 + FOOT_BOX_WIDTH) >= b.x1,
        "amount {b:?} past the box (row {row:?})"
    );
    assert!(b.y0 - a.y1 < 30.0, "amount {b:?} far below the label {a:?}");
}
