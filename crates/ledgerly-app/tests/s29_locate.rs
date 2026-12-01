//! Round s29, UX review F-12: a sidebar click goes to the screen's place.
//!
//! The review opened several screens from the sidebar and found a 7-level breadcrumb: each click
//! kept every screen under it. Its recommendation: a sidebar click replaces the stack with the
//! screen's path (Home › screen); only a drill-down pushes. The palette keeps Tally's Go To
//! (opens on top, Esc returns) and Switch To (replaces): see `design/PARITY-GAPS.md`, "UX review
//! (s29)".
//!
//! Provenance: behaviour `derived` from that recommendation.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_app::shell::ScreenStack;
use ledgerly_app::{AppCtx, Screen, ScreenAction};

struct Leaf(&'static str);

impl Screen for Leaf {
    fn title(&self, _tr: &ledgerly_app::i18n::Tr) -> String {
        self.0.to_owned()
    }
    fn ui(&mut self, _ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        ScreenAction::Stay
    }
}

fn leaf(name: &'static str) -> Box<dyn Screen> {
    Box::new(Leaf(name))
}

fn trail(s: &ScreenStack) -> Vec<String> {
    s.breadcrumbs(&ledgerly_app::i18n::Tr::default())
}

#[test]
fn a_sidebar_click_leaves_home_and_the_screen_clicked() {
    let mut s = ScreenStack::new(leaf("Home"));
    s.push(leaf("Day Book"));
    s.push(leaf("Voucher"));
    s.locate(leaf("Masters"), false);
    assert_eq!(trail(&s), ["Home", "Masters"]);
    s.locate(leaf("GST Returns"), false);
    assert_eq!(trail(&s), ["Home", "GST Returns"]);
}

#[test]
fn clicking_home_leaves_only_home() {
    let mut s = ScreenStack::new(leaf("Home"));
    s.push(leaf("Masters"));
    s.locate(leaf("Home"), true);
    assert_eq!(trail(&s), ["Home"]);
}
