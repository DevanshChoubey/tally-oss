//! Round s110: a form keeps the keyboard, and what is typed, when a message comes or goes over it.
//!
//! The tester (test-screens.md, item 11) saw the keyboard lost in the master forms each time the
//! message band appeared: Enter on "Accept?" did nothing, an HSN typed after making a unit with
//! Alt+C was lost, and so was a GSTIN typed after ticking Party details. The fields took their ids
//! from what was drawn above them, so the band gave each a new id.
//!
//! Provenance (behaviour, not figures): `derived` from the rule that a message changes nothing in
//! the form under it, and from the product's Alt+C, which puts the new master in the field it was
//! made for (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Ui, Vec2};
use ledgerly_app::screens::masters::{MasterDraft, MasterKind, MastersScreen};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::ui::form::stops;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{CompanyId, StateCode};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{Address, Books, Company, EntityKind, Features, Masters, NegativeStockPolicy};
use time::macros::date;

fn context() -> Context {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, ThemeKind::Light);
    ctx
}

fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    }
}

fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// One frame with `events`, then two settling frames; the last frame's tree.
fn step(ctx: &Context, events: Vec<Event>, body: &mut impl FnMut(&mut Ui)) -> TreeUpdate {
    let out = ctx.run_ui(input(events), &mut *body);
    out.drop_without_applying_deltas();
    let mut last = None;
    for _ in 0..2 {
        let mut out = ctx.run_ui(input(Vec::new()), &mut *body);
        last = out.platform_output.accesskit_update.take();
        out.drop_without_applying_deltas();
    }
    last.expect("AccessKit is enabled")
}

fn key(ctx: &Context, k: Key, body: &mut impl FnMut(&mut Ui)) -> TreeUpdate {
    step(ctx, vec![key_event(k, Modifiers::NONE)], body)
}

fn typed(ctx: &Context, text: &str, body: &mut impl FnMut(&mut Ui)) -> TreeUpdate {
    step(ctx, vec![Event::Text(text.to_owned())], body)
}

fn focused(update: &TreeUpdate) -> Option<(Role, String)> {
    let focus: NodeId = update.focus;
    update
        .nodes
        .iter()
        .find(|(id, _)| *id == focus)
        .and_then(|(_, node): &(NodeId, Node)| Some((node.role(), node.label()?.to_owned())))
}

fn focused_label(update: &TreeUpdate) -> String {
    focused(update).map_or_default(|(_, l)| l)
}

fn has_text(update: &TreeUpdate, needle: &str) -> bool {
    update.nodes.iter().any(|(_, n)| {
        n.label().is_some_and(|l| l.contains(needle))
            || n.value().is_some_and(|v| v.contains(needle))
    })
}

fn books() -> Books {
    let mut masters = Masters::default();
    for g in reserved_groups() {
        masters.groups.insert(g.id, g);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Form Focus Co".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features {
                inventory: true,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn form(kind: MasterKind) -> (MastersScreen, AppCtx) {
    let b = books();
    let mut s = MastersScreen::with_kind(kind);
    s.begin_create(&b).unwrap();
    let app = AppCtx {
        books: Some(b),
        ..AppCtx::default()
    };
    (s, app)
}

fn ctrl_a(ctx: &Context, body: &mut impl FnMut(&mut Ui)) -> TreeUpdate {
    let held = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    step(ctx, vec![key_event(Key::A, held)], body)
}

/// Enter until the field named `label` has the keyboard.
fn walk_to(ctx: &Context, label: &str, body: &mut impl FnMut(&mut Ui)) {
    let mut update = step(ctx, Vec::new(), body);
    for _ in 0..12 {
        if focused_label(&update) == label {
            return;
        }
        update = key(ctx, Key::Enter, body);
    }
    panic!("Enter never reached {label}");
}

#[test]
fn a_refused_save_leaves_the_keyboard_in_the_field() {
    let ctx = context();
    let (mut s, mut app) = form(MasterKind::Ledger);
    {
        let mut body = |ui: &mut Ui| {
            let _ = s.ui(ui, &mut app);
        };
        step(&ctx, Vec::new(), &mut body);
        typed(&ctx, "Sharma", &mut body);
        // No group chosen: the save is refused and the band appears over the form.
        let update = ctrl_a(&ctx, &mut body);
        assert_eq!(focused_label(&update), "Name");
    }
    assert!(s.error_text().is_some(), "the save was refused");
    typed(&ctx, " Traders", &mut |ui: &mut Ui| {
        let _ = s.ui(ui, &mut app);
    });
    // The error was about the form as it was: it goes, and the band with it.
    assert_eq!(s.error_text(), None);
    let Some(MasterDraft::Ledger(d)) = s.draft() else {
        panic!("no ledger form");
    };
    assert_eq!(d.name, "Sharma Traders", "what was typed after is not lost");
}

#[test]
fn enter_on_the_accept_question_saves() {
    let ctx = context();
    let (mut s, mut app) = form(MasterKind::Unit);
    {
        let mut body = |ui: &mut Ui| {
            let _ = s.ui(ui, &mut app);
        };
        step(&ctx, Vec::new(), &mut body);
        typed(&ctx, "NOS", &mut body);
        let last = stops(&ctx, egui::Id::unique("masters-form"))
            .last()
            .unwrap()
            .0;
        ctx.memory_mut(|m| m.request_focus(last));
        step(&ctx, Vec::new(), &mut body);
        let mut update = key(&ctx, Key::Enter, &mut body);
        for _ in 0..2 {
            if !has_text(&update, "Accept?") {
                update = key(&ctx, Key::Enter, &mut body);
            }
        }
        assert!(has_text(&update, "Accept?"));
        key(&ctx, Key::Enter, &mut body);
    }
    // Accepted, or refused with a reason; either way the Enter did something.
    assert!(
        !s.is_form_open() || s.error_text().is_some(),
        "Enter on the question was lost"
    );
}

#[test]
fn ticking_party_details_puts_the_keyboard_in_the_gstin() {
    let ctx = context();
    let (mut s, mut app) = form(MasterKind::Ledger);
    {
        let mut body = |ui: &mut Ui| {
            let _ = s.ui(ui, &mut app);
        };
        walk_to(&ctx, "Party details", &mut body);
        let update = key(&ctx, Key::Space, &mut body);
        assert_eq!(focused_label(&update), "GSTIN");
        typed(&ctx, "27", &mut body);
    }
    let Some(MasterDraft::Ledger(d)) = s.draft() else {
        panic!("no ledger form");
    };
    assert_eq!(d.party.as_ref().unwrap().gstin, "27");
}

#[test]
fn after_a_unit_made_with_alt_c_the_item_form_has_the_keyboard_again() {
    let ctx = context();
    let (mut s, mut app) = form(MasterKind::StockItem);
    {
        let mut body = |ui: &mut Ui| {
            let _ = s.ui(ui, &mut app);
        };
        step(&ctx, Vec::new(), &mut body);
        typed(&ctx, "Brake Disc", &mut body);
        walk_to(&ctx, "Unit", &mut body);
        step(&ctx, vec![key_event(Key::C, Modifiers::ALT)], &mut body);
        // Esc in the empty unit form: back to the item, in the field it was left from.
        let update = key(&ctx, Key::Escape, &mut body);
        assert_eq!(focused_label(&update), "Unit");
        let update = key(&ctx, Key::Enter, &mut body);
        assert_eq!(
            focused_label(&update),
            "Valuation",
            "the list is closed, so Enter is the form's"
        );
    }
    assert!(matches!(s.draft(), Some(MasterDraft::StockItem(_))));
}

#[test]
fn a_field_has_the_same_id_whatever_is_drawn_above_it() {
    let ctx = context();
    let mut text = String::new();
    let mut twice = String::new();
    let mut ids = Vec::new();
    for band in [false, true, false] {
        let out = ctx.run_ui(input(Vec::new()), |ui| {
            if band {
                ui.label("a message");
            }
            let a =
                ledgerly_app::ui::a11y::text_edit(ui, "HSN", egui::TextEdit::singleline(&mut text));
            let b = ledgerly_app::ui::a11y::text_edit(
                ui,
                "HSN",
                egui::TextEdit::singleline(&mut twice),
            );
            ids.push((a.id, b.id));
        });
        out.drop_without_applying_deltas();
    }
    let first = *ids.first().unwrap();
    assert_ne!(first.0, first.1, "two fields of one name have two ids");
    assert!(ids.iter().all(|i| *i == first));
}
