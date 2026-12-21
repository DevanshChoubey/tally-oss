//! Round s110: Hindi stays on after a restart, is found by typing "hindi", and covers the words the
//! desktop test found in English.
//!
//! provenance: derived. The expected Hindi words are those of `assets/i18n/hi.toml`, written out by
//! hand; what is checked is that the screen uses them.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::epaint::ClippedShape;
use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_app::i18n::{self, Catalog};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::recent::{self, RecentCompany};
use ledgerly_app::screens::masters::MasterError;
use ledgerly_app::shell::{LANGUAGE_SETTING, Shell};

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Band(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn frame(ctx: &Context, shell: &mut Shell, events: Vec<Event>) -> Vec<String> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let shown = texts(&out.shapes);
    out.drop_without_applying_deltas();
    shown
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn hindi_is_found_by_its_english_name_and_is_still_on_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let start = || Shell::cold_start_with_recent(Some(dir.path().to_path_buf()));
    let ctx = Context::default();
    let mut shell = start();
    assert_eq!(shell.language(), "en");
    let _shown = frame(&ctx, &mut shell, Vec::new());
    let _shown = frame(&ctx, &mut shell, vec![press(Key::K, Modifiers::COMMAND)]);
    for _ in 0..3 {
        let _shown = frame(&ctx, &mut shell, Vec::new());
    }
    shell.palette_mut().set_query("hindi");
    let first = shell.palette().results().first().map(|e| e.target.clone());
    assert_eq!(
        first,
        Some(PaletteTarget::Setting(LANGUAGE_SETTING.to_owned()))
    );
    let _shown = frame(&ctx, &mut shell, vec![press(Key::Enter, Modifiers::NONE)]);
    let _shown = frame(&ctx, &mut shell, Vec::new());
    assert_eq!(shell.language(), "hi");
    drop(shell);
    assert_eq!(start().language(), "hi", "after a restart");
}

#[test]
fn the_company_list_and_the_held_bar_are_in_hindi() {
    let dir = tempfile::tempdir().unwrap();
    recent::record(
        dir.path(),
        RecentCompany {
            path: dir.path().join("a.ledgerly"),
            name: "Test Traders".to_owned(),
            detail: "Partnership firm \u{b7} Maharashtra".to_owned(),
            financial_year: "2026-27".to_owned(),
            last_opened: "22 Dec 2026".to_owned(),
        },
    )
    .unwrap();
    let mut shell = Shell::cold_start_with_recent(Some(dir.path().to_path_buf()));
    shell.set_language("hi");
    let hi = Catalog::builtin().unwrap().tr("hi");
    let ctx = Context::default();
    let _shown = frame(&ctx, &mut shell, Vec::new());
    let shown = frame(&ctx, &mut shell, Vec::new());
    // A state's name stays as the law's list has it (a recorded gap).
    let date = format!("22 {} 2026", hi.t("format.month.dec"));
    for wanted in ["भागीदारी फ़र्म \u{b7} Maharashtra", date.as_str()] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted}: {shown:?}");
    }
    let held = vec![Event::ModifiersChanged(Modifiers::CTRL)];
    let _shown = frame(&ctx, &mut shell, held.clone());
    let shown = frame(&ctx, &mut shell, held);
    assert!(shown.iter().any(|t| t == "Ctrl दबी है"), "{shown:?}");
    assert!(!shown.iter().any(|t| t.contains("Holding")), "{shown:?}");
}

#[test]
fn words_left_in_english_are_hindi() {
    let hi = Catalog::builtin().unwrap().tr("hi");
    assert_eq!(hi.lit("Debit Note"), "डेबिट नोट");
    assert_eq!(hi.lit("Other vouchers"), "अन्य वाउचर");
    // Alt+I and Alt+A of the day book are not the same word.
    assert_eq!(hi.lit("Insert"), "बीच में जोड़ें");
    assert_eq!(hi.lit("Add"), "जोड़ें");
    // An invoice is बीजक (the source is at the head of hi.toml), never a challan.
    assert_eq!(
        hi.tf("invoice.title_sales", &[("name", "बिक्री")]),
        "बिक्री बीजक"
    );
    i18n::set_current(&hi);
    let said = MasterError::NameEmpty {
        field: "Name".to_owned(),
    }
    .text();
    i18n::set_current(&i18n::Tr::default());
    assert_eq!(said, "नाम खाली है; कृपया भरें");
}

#[test]
fn an_invoice_has_one_word_in_hindi() {
    // provenance: derived. The head of `assets/i18n/hi.toml` settles बीजक; the same thing must not
    // be इनवॉइस on the next screen.
    let hi = include_str!("../assets/i18n/hi.toml");
    let other: Vec<&str> = hi
        .lines()
        .filter(|line| !line.starts_with('#') && line.contains("इनवॉइस"))
        .collect();
    assert!(other.is_empty(), "{other:?}");
}

#[test]
fn the_place_of_supply_note_is_in_hindi() {
    // provenance: derived. The place of supply note of a sale within Maharashtra, in Hindi.
    use ledgerly_app::screens::item_invoice::{InvoiceKind, place_note_parts};
    let mh = ledgerly_core::StateCode::new(27).unwrap();
    let hi = Catalog::builtin().unwrap().tr("hi");
    i18n::set_current(&hi);
    let parts = place_note_parts(InvoiceKind::Sales, &["CGST", "SGST"], mh, mh, None, "p");
    i18n::set_current(&i18n::Tr::default());
    let (lead, bold, _rest) = parts.unwrap();
    assert_eq!(lead, "आपूर्ति का स्थान और आपका राज्य दोनों Maharashtra (27) हैं। ");
    assert_eq!(hi.lit(bold), "कर CGST और SGST में बँटता है।");
}
