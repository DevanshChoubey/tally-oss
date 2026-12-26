//! Round s111: words on a 1024 window. The count of open bills is whole on the total line, the
//! hint for a ledger's card under a long table comes and goes with the card, and the line under a
//! report's title is in the app's language.
//!
//! provenance: derived. The window is 1024x700 points. The sample's customers have more than one
//! open bill, so the total line says "<n> open bills"; the figure itself is the engine's and is
//! read from the report asked for beside the screen. The sample's bank ledger has more vouchers
//! than the window has lines (`s110_figures_fit.rs`), and Shree Ganesh Traders has a handful.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(clippy::float_arithmetic, reason = "window positions, never money")]

use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Context, Event, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_api::{Api, Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams};
use ledgerly_app::i18n::Catalog;
use ledgerly_app::screens::cmp08::cmp08_screen;
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen, drill_subtitle};
use ledgerly_app::shell::{Shell, submit};
use ledgerly_app::worker::ApiWorker;
use ledgerly_core::{Clock, Period};
use ledgerly_model::Scenario;
use time::OffsetDateTime;
use time::macros::date;

const SIZE: (f32, f32) = (1024.0, 700.0);

/// A painted text, where it is, and whether it is whole.
struct Painted {
    text: String,
    rect: Rect,
    whole: bool,
}

fn walk(shape: &Shape, clip: Rect, out: &mut Vec<Painted>) {
    if let Shape::Vec(items) = shape {
        for s in items {
            walk(s, clip, out);
        }
    } else if let Shape::Text(t) = shape {
        let rect = t.visual_bounding_rect();
        out.push(Painted {
            text: t.galley.text().to_owned(),
            rect,
            whole: !t.galley.elided && clip.expand(0.5).contains_rect(rect),
        });
    }
}

fn frame(ctx: &Context, shell: &mut Shell, events: Vec<Event>) -> Vec<Painted> {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(SIZE.0, SIZE.1));
    let input = RawInput {
        screen_rect: Some(window),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        walk(
            &clipped.shape,
            clipped.clip_rect.intersect(window),
            &mut texts,
        );
    }
    out.drop_without_applying_deltas();
    texts
}

fn params(kind: ReportKind) -> ReportParams {
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 11 - 21));
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn sample(path: &Path) -> Api {
    ledgerly_sample::create(path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

/// The report `kind` in a shell, in the language `code`.
fn report_shell(ctx: &Context, api: Api, kind: ReportKind, code: &str) -> Shell {
    let source = ReportSource::worker(params(kind));
    let mut shell = Shell::new(Box::new(ReportViewScreen::worker(source).unwrap()));
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    shell.set_language(code);
    submit::note_changed();
    until(ctx, &mut shell, |shell, _| {
        shell.app_ctx_mut().books.is_some()
    });
    shell
}

/// Frames until `ready`, then a few more; the texts of the last.
fn until(
    ctx: &Context,
    shell: &mut Shell,
    ready: impl Fn(&mut Shell, &[Painted]) -> bool,
) -> Vec<Painted> {
    let start = Instant::now();
    loop {
        let texts = frame(ctx, shell, Vec::new());
        if ready(shell, &texts) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "it did not come");
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..4 {
        let _texts = frame(ctx, shell, Vec::new());
    }
    frame(ctx, shell, Vec::new())
}

fn ledger_shell(ctx: &Context, path: &Path, name: &str) -> Shell {
    let api = sample(path);
    let books = api.books().unwrap().value().unwrap();
    let ledger = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id;
    report_shell(ctx, api, ReportKind::LedgerVouchers(ledger), "en")
}

#[test]
fn the_count_of_open_bills_is_whole_on_a_1024_window() {
    let dir = tempfile::tempdir().unwrap();
    for (receivable, name) in [(true, "in"), (false, "out")] {
        let kind = ReportKind::Outstanding { receivable };
        let api = sample(&dir.path().join(format!("{name}.ledgerly")));
        let report = api.report(&params(kind.clone())).unwrap().value().unwrap();
        let count = report
            .totals
            .iter()
            .filter_map(|cell| {
                if let Cell::Text(text) = cell {
                    Some(text.clone())
                } else {
                    None
                }
            })
            .find(|text| text.ends_with(" open bills"))
            .unwrap();
        let ctx = Context::default();
        let mut shell = report_shell(&ctx, api, kind, "en");
        let texts = until(&ctx, &mut shell, |_, texts| {
            texts.iter().any(|p| p.text == "Total")
        });
        assert!(
            texts.iter().any(|p| p.text == count && p.whole),
            "{count} is whole: {:?}",
            texts
                .iter()
                .filter(|p| p.text.contains("open"))
                .map(|p| &p.text)
                .collect::<Vec<_>>()
        );
    }
}

const HINT: &str = "This ledger's card, with its open bills, is under the table. Scroll down or press Tab to reach it.";

#[test]
fn a_long_ledger_says_its_card_is_below_and_a_click_goes_there() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = dir.path().join("long.ledgerly");
    let mut shell = ledger_shell(&ctx, &path, "Saptagiri Commercial Bank A/c");
    let texts = until(&ctx, &mut shell, |_, texts| {
        texts.iter().any(|p| p.text == HINT)
    });
    let hint = texts.iter().find(|p| p.text == HINT).unwrap();
    assert!(hint.whole, "the hint is whole: {:?}", hint.rect);
    let at = hint.rect.center();
    for pressed in [true, false] {
        let click = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _texts = frame(&ctx, &mut shell, vec![Event::PointerMoved(at), click]);
    }
    // The page glides to the card.
    let texts = until(&ctx, &mut shell, |_, texts| {
        texts.iter().any(|p| p.text == "Alter ledger" && p.whole)
    });
    assert!(!texts.iter().any(|p| p.text == HINT), "the hint is gone");
}

#[test]
fn a_short_ledger_shows_its_card_and_no_hint() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = dir.path().join("short.ledgerly");
    let mut shell = ledger_shell(&ctx, &path, "Shree Ganesh Traders");
    let texts = until(&ctx, &mut shell, |_, texts| {
        texts.iter().any(|p| p.text == "Credit days")
    });
    assert!(!texts.iter().any(|p| p.text == HINT));
}

#[test]
fn the_line_under_a_drilled_report_is_in_hindi() {
    let tr = Catalog::builtin().unwrap().tr("hi");
    ledgerly_app::i18n::set_current(&tr);
    let line = drill_subtitle(date!(2026 - 11 - 21));
    assert!(!line.contains("Enter goes deeper"), "{line}");
    assert!(line.contains("Esc से ऊपर लौटें"), "{line}");
}

/// derived: the day book's columns ask for 133 + 100 + 100 + 160 + 130 + 107 + 175 = 905 points, and
/// a 1024 window leaves the page under 800, so Origin starts cut off and the key brings it in.
#[test]
fn the_day_books_last_column_is_reached_by_key_on_a_1024_window() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let api = sample(&dir.path().join("day.ledgerly"));
    let mut shell = report_shell(&ctx, api, ReportKind::DayBook, "en");
    let texts = until(&ctx, &mut shell, |_, texts| {
        texts.iter().any(|p| p.text == "Origin")
    });
    let origin = texts.iter().find(|p| p.text == "Origin").unwrap();
    assert!(!origin.whole, "it does not fit at first");
    let press = Event::Key {
        key: egui::Key::PageDown,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::ALT,
    };
    let _texts = frame(&ctx, &mut shell, vec![press]);
    until(&ctx, &mut shell, |_, texts| {
        texts.iter().any(|p| p.text == "Origin" && p.whole)
    });
}

/// derived: a row's words need at least a word's room. "supplies," alone is about 60 points wide,
/// so words wrapped by letters are narrower than 100 points and wrapped by words are wider.
#[test]
fn the_rows_of_cmp08_wrap_by_words_on_a_1024_window() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let path = dir.path().join("composition.ledgerly");
    let api = ledgerly_sample::composition::create_composition(&path, clock).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let screen = cmp08_screen(&books, date!(2026 - 11 - 21))
        .unwrap()
        .unwrap();
    let ctx = Context::default();
    let mut shell = Shell::new(Box::new(screen));
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    submit::note_changed();
    let texts = until(&ctx, &mut shell, |_, texts| {
        texts.iter().any(|p| p.text.contains("Outward supplies"))
    });
    let row = texts
        .iter()
        .find(|p| p.text.contains("Outward supplies"))
        .unwrap();
    assert!(row.rect.width() > 100.0, "{:?}", row.rect);
}
