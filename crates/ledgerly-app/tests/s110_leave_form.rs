//! Round s110: Esc on a form with typed text asks before the text is lost.
//!
//! provenance: derived. The rule is the one the masters' forms and the vouchers already have: the
//! first Esc says the form has changes, the second leaves. A form nothing was typed in is left at
//! once.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, Event, Key, Modifiers, RawInput};
use ledgerly_app::ui::leave::Typed;

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// One frame of a form with one field that keeps the keyboard; whether the form's own code saw Esc.
fn frame(
    ctx: &Context,
    typed: &mut Typed,
    text: &mut String,
    open: bool,
    events: Vec<Event>,
) -> bool {
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let mut left = false;
    let out = ctx.run_ui(input, |ui| {
        typed.guard(ui, open);
        left |= ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        ui.text_edit_singleline(text).request_focus();
    });
    out.drop_without_applying_deltas();
    left
}

#[test]
fn the_first_esc_asks_and_the_second_leaves() {
    let ctx = Context::default();
    let (mut typed, mut text) = (Typed::default(), String::new());
    let _settled = frame(&ctx, &mut typed, &mut text, true, Vec::new());
    let _settled = frame(&ctx, &mut typed, &mut text, true, Vec::new());
    let word = vec![Event::Text("Rent".to_owned())];
    let _typed = frame(&ctx, &mut typed, &mut text, true, word);
    assert_eq!(text, "Rent");
    assert!(!frame(
        &ctx,
        &mut typed,
        &mut text,
        true,
        vec![press(Key::Escape)]
    ));
    assert!(typed.is_asking());
    // Typing on takes the question back.
    let more = vec![Event::Text("s".to_owned())];
    let _typed = frame(&ctx, &mut typed, &mut text, true, more);
    assert!(!typed.is_asking());
    assert!(!frame(
        &ctx,
        &mut typed,
        &mut text,
        true,
        vec![press(Key::Escape)]
    ));
    assert!(frame(
        &ctx,
        &mut typed,
        &mut text,
        true,
        vec![press(Key::Escape)]
    ));
}

#[test]
fn a_form_with_nothing_typed_or_all_saved_is_left_at_once() {
    let ctx = Context::default();
    let (mut typed, mut text) = (Typed::default(), String::new());
    let _settled = frame(&ctx, &mut typed, &mut text, true, Vec::new());
    assert!(frame(
        &ctx,
        &mut typed,
        &mut text,
        true,
        vec![press(Key::Escape)]
    ));
    let _settled = frame(&ctx, &mut typed, &mut text, true, Vec::new());
    let word = vec![Event::Text("Rent".to_owned())];
    let _typed = frame(&ctx, &mut typed, &mut text, true, word);
    typed.saved();
    assert!(frame(
        &ctx,
        &mut typed,
        &mut text,
        true,
        vec![press(Key::Escape)]
    ));
}

#[test]
fn text_from_an_input_method_is_typed_text() {
    // provenance: derived. Hindi typed through an input method comes as one committed text.
    let ctx = Context::default();
    let (mut typed, mut text) = (Typed::default(), String::new());
    let _settled = frame(&ctx, &mut typed, &mut text, true, Vec::new());
    let _settled = frame(&ctx, &mut typed, &mut text, true, Vec::new());
    let word = vec![Event::Ime(egui::ImeEvent::Commit("किराया".to_owned()))];
    let _typed = frame(&ctx, &mut typed, &mut text, true, word);
    assert!(!frame(
        &ctx,
        &mut typed,
        &mut text,
        true,
        vec![press(Key::Escape)]
    ));
    assert!(typed.is_asking());
}
