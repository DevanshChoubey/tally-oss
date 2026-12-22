//! Round s109: the refusals of a group company are shown in Hindi, worded from the kind the API
//! gives (a member's name and why), not from its English text.
//!
//! Provenance: derived. The Hindi sentences are the ones in `hi.toml` (`s109.group.*`, written in
//! this round, unsourced like the rest of the file); each expected value below is that sentence
//! with the member's name filled in by hand.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{Api, GroupCompany};
use ledgerly_app::i18n::{Catalog, Tr, set_current};
use ledgerly_app::screens::group_company::{GroupReportScreen, Shown};
use ledgerly_app::screens::start::StartScreen;
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::Clock;
use time::OffsetDateTime;

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// The texts a frame drew.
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
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

/// One frame of `screen` with `events`, and the texts it drew.
fn frame(screen: &mut dyn Screen, ctx: &Context, events: Vec<Event>) -> Vec<String> {
    let mut app = AppCtx::default();
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _stay = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    out.drop_without_applying_deltas();
    drawn
}

fn hindi() -> Tr {
    Catalog::builtin().unwrap().tr("hi")
}

/// Two member files and a saved group of them in `dir`: the group's file and the second member's.
fn saved_group(dir: &Path) -> (PathBuf, PathBuf) {
    let first = dir.join("first.ledgerly");
    let second = dir.join("second.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::create(&first, clock).unwrap());
    let own = ledgerly_api::peek_company(&first).unwrap();
    let other = ledgerly_model::Company {
        name: "Second Test Traders".to_owned(),
        ..own.clone()
    };
    drop(Api::create_company(&second, &other, clock).unwrap());
    let group = GroupCompany::new("Test Group", &[first, second.clone()], own.books_begin).unwrap();
    let file = dir.join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    group.save(&file).unwrap();
    (file, second)
}

/// [`saved_group`], with the second member's file then removed.
fn group_with_a_missing_member(dir: &Path) -> PathBuf {
    let (file, second) = saved_group(dir);
    std::fs::remove_file(&second).unwrap();
    file
}

/// Frames until the report job has answered.
fn settled(screen: &mut GroupReportScreen, ctx: &Context) -> Vec<String> {
    let start = Instant::now();
    loop {
        let drawn = frame(screen, ctx, Vec::new());
        if !screen.busy() && screen.shown().is_some() {
            return drawn;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the report did not come"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn new_ctx() -> Context {
    let ctx = Context::default();
    theme::apply(&ctx, ThemeKind::Light);
    ctx
}

#[test]
fn a_missing_member_is_refused_in_hindi_naming_it() {
    // derived: s109.group.member_fault is "{member}: {fault}।" and s109.group.fault.missing is
    // "इसकी कंपनी फ़ाइल नहीं मिल रही", so the refusal reads as the member's name, a colon, that
    // clause and a full stop.
    let data = tempfile::tempdir().unwrap();
    let file = group_with_a_missing_member(data.path());
    set_current(&hindi());
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    let drawn = settled(&mut screen, &ctx);
    // The words are in the language shown when they are asked for.
    let said = screen.refusal_words();
    set_current(&Tr::default());
    let expected = "Second Test Traders: इसकी कंपनी फ़ाइल नहीं मिल रही।";
    assert_eq!(said.as_deref(), Some(expected));
    assert!(
        drawn.iter().any(|text| text.contains(expected)),
        "the screen draws the refusal in Hindi: {drawn:?}"
    );
    match screen.shown() {
        Some(Shown::Refused(english)) => assert!(english.contains("Second Test Traders")),
        Some(Shown::Table { .. }) | None => panic!("a table is shown with a member missing"),
    }
}

#[test]
fn print_on_a_group_report_is_refused_in_hindi() {
    // derived: Ctrl+P asks for the PDF, which a group's reports do not have; the sentence is
    // s109.group.not_printed in hi.toml, written out here.
    let data = tempfile::tempdir().unwrap();
    let file = group_with_a_missing_member(data.path());
    set_current(&hindi());
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    let _first = settled(&mut screen, &ctx);
    let _asked = frame(&mut screen, &ctx, vec![press(Key::P, Modifiers::COMMAND)]);
    let start = Instant::now();
    while screen.notice_text().is_none() {
        let _wait = frame(&mut screen, &ctx, Vec::new());
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no answer to Ctrl+P"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let said = screen.notice_text();
    set_current(&Tr::default());
    assert_eq!(
        said.as_deref(),
        Some("समूह कंपनी की रिपोर्टें अभी छापी नहीं जा सकतीं। उसकी जगह CSV या Excel में निर्यात करें।")
    );
}

#[test]
fn the_tables_own_words_are_in_hindi_and_follow_the_language() {
    // derived: the first heading is "Particulars" and the totals row starts with "Total"; in hi.toml
    // these are "विवरण" (invoice.col.particulars) and "कुल" (lit.total). The table is made once; the
    // same answer drawn after the language goes back to English reads in English.
    let data = tempfile::tempdir().unwrap();
    let (file, _second) = saved_group(data.path());
    set_current(&hindi());
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    let _answered = settled(&mut screen, &ctx);
    let in_hindi = frame(&mut screen, &ctx, Vec::new());
    set_current(&Tr::default());
    let in_english = frame(&mut screen, &ctx, Vec::new());
    let has = |drawn: &[String], word: &str| drawn.iter().any(|text| text == word);
    for (hindi, english) in [("विवरण", "Particulars"), ("कुल", "Total")] {
        assert!(has(&in_hindi, hindi), "{hindi}: {in_hindi:?}");
        assert!(!has(&in_hindi, english), "{english}: {in_hindi:?}");
        assert!(has(&in_english, english), "{english}: {in_english:?}");
    }
}

#[test]
fn the_groups_read_off_the_window_thread_are_listed_in_hindi() {
    // derived: the line under a group is "Group company", which hi.toml has as "समूह कंपनी"
    // (s108.lit.group_company), then the members' names; it is made on a file job.
    let data = tempfile::tempdir().unwrap();
    let (_file, _second) = saved_group(data.path());
    set_current(&hindi());
    let ctx = new_ctx();
    let mut picker = StartScreen::new(data.path().to_path_buf(), Vec::new())
        .with_group_folder(Some(data.path().to_path_buf()));
    let start = Instant::now();
    let mut drawn = Vec::new();
    while picker.busy() || drawn.is_empty() {
        drawn = frame(&mut picker, &ctx, Vec::new());
        assert!(start.elapsed() < Duration::from_secs(30), "nothing listed");
        std::thread::sleep(Duration::from_millis(5));
    }
    set_current(&Tr::default());
    assert!(
        drawn.iter().any(|text| text.starts_with("समूह कंपनी · ")),
        "{drawn:?}"
    );
}
