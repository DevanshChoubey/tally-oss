//! Round s29, UX review F-03 and F-04: the shared form keys and pick field
//! (`ui::form`, `ui::pick`) in the ledger form and in setup's company step.
//!
//! Provenance (behaviour, not figures; every expectation is `derived` from the rule cited):
//! - Enter moves to the next field, Shift+Enter to the previous (`design/mock-v2/index.html:1831`
//!   "Enter Next field", 1344 "Shift+Enter Previous").
//! - The review's F-03: the ledger form gives Name the keyboard when it opens; Under is the
//!   type-ahead; Tab never falls out of the form.
//! - The review's F-04: State matches its name and two-digit code ("27 Maharashtra"); Enter
//!   chooses; the first Esc closes the list and stays on the step; the stale error goes once the
//!   state is chosen; Enter on the last field continues.
//! - Accept on the last field of a master: see `design/PARITY-GAPS.md`, "UX review (s29)".

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Ui, Vec2};
use ledgerly_app::screens::masters::{MasterDraft, MastersScreen, line_ids};
use ledgerly_app::screens::setup::SetupScreen;
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Masters, NegativeStockPolicy, ReservedGroup,
};
use time::OffsetDateTime;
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

fn has_input(update: &TreeUpdate, label: &str) -> bool {
    update
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some(label) && matches!(n.role(), Role::TextInput))
}

// ---------------------------------------------------------------------------------------------
// Setup, company step (F-04)
// ---------------------------------------------------------------------------------------------

/// The setup wizard on its company step, Company name holding the keyboard.
fn company_step(ctx: &Context) -> (SetupScreen, AppCtx) {
    let mut screen = SetupScreen::with_clock(Clock::Fixed(OffsetDateTime::UNIX_EPOCH));
    let mut app = AppCtx::default();
    let mut body = |ui: &mut Ui| {
        let _ = screen.ui(ui, &mut app);
    };
    step(ctx, Vec::new(), &mut body);
    let update = key(ctx, Key::Enter, &mut body);
    assert!(
        has_input(&update, "Company name"),
        "Enter on Welcome opens the company step"
    );
    (screen, app)
}

#[test]
fn enter_on_the_company_name_moves_to_type() {
    let ctx = context();
    let (mut screen, mut app) = company_step(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = screen.ui(ui, &mut app);
    };
    let update = step(&ctx, Vec::new(), &mut body);
    assert_eq!(focused_label(&update), "Company name");
    typed(&ctx, "Asha Traders", &mut body);
    let update = key(&ctx, Key::Enter, &mut body);
    assert_eq!(
        focused_label(&update),
        "Type",
        "Enter moves on, it does not drop the keyboard"
    );
    assert!(
        has_input(&update, "Company name"),
        "still on the company step"
    );
}

/// From Company name, Enter to the State field (Name, Type, City, GSTIN, State).
fn to_state(ctx: &Context, body: &mut impl FnMut(&mut Ui)) -> TreeUpdate {
    typed(ctx, "Asha Traders", body);
    let mut update = key(ctx, Key::Enter, body);
    for _ in 0..3 {
        update = key(ctx, Key::Enter, body);
    }
    assert_eq!(
        focused_label(&update),
        "State",
        "Name, Type, City, GSTIN, then State"
    );
    update
}

#[test]
fn typing_27_in_state_and_enter_chooses_maharashtra() {
    let ctx = context();
    let (mut screen, mut app) = company_step(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = screen.ui(ui, &mut app);
    };
    to_state(&ctx, &mut body);
    let update = typed(&ctx, "27", &mut body);
    assert!(
        has_text(&update, "27 Maharashtra"),
        "the list offers 27 Maharashtra"
    );
    let update = key(&ctx, Key::Enter, &mut body);
    assert!(
        has_text(&update, "27 Maharashtra"),
        "the field holds the chosen state"
    );
    assert_ne!(
        focused_label(&update),
        "State",
        "choosing moves to the next field"
    );
    assert!(
        has_input(&update, "Company name"),
        "Enter chose; it did not submit the step"
    );
    let _ = StateCode::new(27).unwrap();
}

#[test]
fn mah_finds_maharashtra_by_name() {
    let ctx = context();
    let (mut screen, mut app) = company_step(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = screen.ui(ui, &mut app);
    };
    to_state(&ctx, &mut body);
    typed(&ctx, "Mah", &mut body);
    let update = key(&ctx, Key::Enter, &mut body);
    assert!(
        has_text(&update, "27 Maharashtra"),
        "Mah, Enter chooses Maharashtra"
    );
}

#[test]
fn the_first_esc_closes_the_state_list_and_stays_on_the_step() {
    let ctx = context();
    let (mut screen, mut app) = company_step(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = screen.ui(ui, &mut app);
    };
    to_state(&ctx, &mut body);
    typed(&ctx, "Ma", &mut body);
    let update = key(&ctx, Key::Escape, &mut body);
    let labels: Vec<String> = update
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect();
    assert!(
        has_input(&update, "Company name"),
        "Esc did not go back a step: {labels:?}"
    );
    assert_eq!(
        focused_label(&update),
        "State",
        "the keyboard stays in the field"
    );
}

#[test]
fn the_state_error_goes_once_a_state_is_chosen_and_enter_on_the_last_field_continues() {
    let ctx = context();
    let (mut screen, mut app) = company_step(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = screen.ui(ui, &mut app);
    };
    let update = to_state(&ctx, &mut body);
    let reason = "Choose the state the company is in.";
    assert!(!has_text(&update, reason));
    // Leave State empty and walk to the last field: Esc closes the list, Enter moves on through
    // Registration type, GST filing, Books begin and the file, and Enter on the file continues,
    // which is refused for the missing state.
    let mut update = key(&ctx, Key::Escape, &mut body);
    for _ in 0..5 {
        update = key(&ctx, Key::Enter, &mut body);
        if has_text(&update, reason) {
            break;
        }
    }
    assert!(
        has_text(&update, reason),
        "Enter on the last field tries to continue"
    );
    assert!(
        has_input(&update, "Company name"),
        "refused: still on the company step"
    );
    // Choose the state: the error goes at once.
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique("setup-state")));
    step(&ctx, Vec::new(), &mut body);
    typed(&ctx, "27", &mut body);
    let update = key(&ctx, Key::Enter, &mut body);
    assert!(!has_text(&update, reason), "the stale error is gone");
    // Enter to the last field and once more: the step continues.
    let mut update = update;
    for _ in 0..6 {
        update = key(&ctx, Key::Enter, &mut body);
        if !has_input(&update, "Company name") {
            break;
        }
    }
    assert!(
        !has_input(&update, "Company name"),
        "Enter on the last field continued"
    );
}

// ---------------------------------------------------------------------------------------------
// Ledger form (F-03)
// ---------------------------------------------------------------------------------------------

fn books() -> Books {
    let mut masters = Masters::default();
    for g in reserved_groups() {
        masters.groups.insert(g.id, g);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Form Keys Co".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn ledger_form(ctx: &Context) -> (MastersScreen, AppCtx) {
    let b = books();
    let mut s = MastersScreen::new();
    s.begin_create(&b).unwrap();
    let app = AppCtx {
        books: Some(b),
        ..AppCtx::default()
    };
    let _ = ctx;
    (s, app)
}

/// The last field of the ledger form's Enter walk, as the last frame drew it.
fn last_stop(ctx: &Context) -> egui::Id {
    let stops = ledgerly_app::ui::form::stops(ctx, egui::Id::unique("masters-form"));
    assert!(!line_ids(ctx).is_empty(), "the form has one-line fields");
    stops.last().unwrap().0
}

fn sundry_debtors() -> ledgerly_core::GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SundryDebtors))
        .unwrap()
        .id
}

#[test]
fn the_ledger_form_opens_with_name_holding_the_keyboard() {
    let ctx = context();
    let (mut s, mut app) = ledger_form(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = s.ui(ui, &mut app);
    };
    let update = step(&ctx, Vec::new(), &mut body);
    assert_eq!(focused(&update), Some((Role::TextInput, "Name".to_owned())));
}

#[test]
fn enter_from_name_reaches_under_and_typing_picks_the_group() {
    let ctx = context();
    let (mut s, mut app) = ledger_form(&ctx);
    {
        let mut body = |ui: &mut Ui| {
            let _ = s.ui(ui, &mut app);
        };
        step(&ctx, Vec::new(), &mut body);
        typed(&ctx, "Sharma Traders", &mut body);
        let update = key(&ctx, Key::Enter, &mut body);
        assert_eq!(
            focused(&update),
            Some((Role::ComboBox, "Under".to_owned())),
            "Enter from Name reaches Under, a type-ahead"
        );
        typed(&ctx, "sundry deb", &mut body);
        let update = key(&ctx, Key::Enter, &mut body);
        assert_ne!(focused_label(&update), "Under", "choosing moves on");
    }
    let Some(MasterDraft::Ledger(d)) = s.draft() else {
        panic!("no ledger form");
    };
    assert_eq!(d.name, "Sharma Traders");
    assert_eq!(d.group, Some(sundry_debtors()));
}

#[test]
fn tab_on_the_last_field_comes_back_to_the_first() {
    let ctx = context();
    let (mut s, mut app) = ledger_form(&ctx);
    let mut body = |ui: &mut Ui| {
        let _ = s.ui(ui, &mut app);
    };
    step(&ctx, Vec::new(), &mut body);
    let last = last_stop(&ctx);
    ctx.memory_mut(|m| m.request_focus(last));
    step(&ctx, Vec::new(), &mut body);
    let update = key(&ctx, Key::Tab, &mut body);
    assert_eq!(
        focused(&update),
        Some((Role::TextInput, "Name".to_owned())),
        "Tab stays in the form"
    );
}

#[test]
fn enter_on_the_last_field_asks_to_accept_and_esc_keeps_editing() {
    let ctx = context();
    let (mut s, mut app) = ledger_form(&ctx);
    {
        let mut body = |ui: &mut Ui| {
            let _ = s.ui(ui, &mut app);
        };
        step(&ctx, Vec::new(), &mut body);
        typed(&ctx, "Sharma Traders", &mut body);
        let last = last_stop(&ctx);
        ctx.memory_mut(|m| m.request_focus(last));
        step(&ctx, Vec::new(), &mut body);
        // The last field is a pick (Under): its list opens with the keyboard, the first Enter
        // chooses, the next is Enter on the last field.
        let mut update = key(&ctx, Key::Enter, &mut body);
        if !has_text(&update, "Accept?") {
            update = key(&ctx, Key::Enter, &mut body);
        }
        assert!(has_text(&update, "Accept?"), "Enter on the last field asks");
        let update = key(&ctx, Key::Escape, &mut body);
        assert!(!has_text(&update, "Accept?"), "Esc takes the question back");
    }
    assert!(
        s.is_form_open(),
        "Esc answered the question; the form stays open"
    );
}
