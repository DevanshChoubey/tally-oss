//! Round s111: the bank line's "make voucher" dialog with its TDS questions open keeps its buttons
//! in the smallest window the app allows, Tab reaches every control in view, and the natures of payment are in
//! the language of the screen.
//!
//! provenance: derived. The smallest window is 800 by 520 points (`shell::run`), so a button drawn below
//! 520 cannot be seen or clicked; new text on screen is in English and Hindi (the project's rule).

#![allow(
    clippy::float_arithmetic,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_app::i18n::{Catalog, Tr};
use ledgerly_app::screens::bank::BankScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Outcome};
use time::OffsetDateTime;
use time::macros::date;

const WINDOW: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(800.0, 520.0),
};

struct Page {
    ctx: egui::Context,
    app: AppCtx,
    screen: BankScreen,
    /// Seconds passed, so that scrolling moves on.
    now: f64,
}

/// Every text painted and where the part of it that is not clipped away is.
type Painted = Vec<(String, Rect)>;

fn walk(shape: &Shape, clip: Rect, out: &mut Painted) {
    match shape {
        Shape::Text(t) => out.push((
            t.galley.text().to_owned(),
            t.visual_bounding_rect().intersect(clip),
        )),
        Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
        Shape::Noop
        | Shape::Circle(_)
        | Shape::Ellipse(_)
        | Shape::LineSegment { .. }
        | Shape::Path(_)
        | Shape::Rect(_)
        | Shape::Mesh(_)
        | Shape::QuadraticBezier(_)
        | Shape::CubicBezier(_)
        | Shape::Band(_)
        | Shape::Callback(_) => {}
    }
}

impl Page {
    fn frame(&mut self, events: Vec<Event>) -> Painted {
        self.now += 0.1;
        let input = RawInput {
            events,
            screen_rect: Some(WINDOW),
            time: Some(self.now),
            focused: true,
            ..RawInput::default()
        };
        let (screen, app) = (&mut self.screen, &mut self.app);
        let out = self.ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = screen.ui(ui, app);
        });
        let mut painted = Vec::new();
        for clipped in &out.shapes {
            walk(&clipped.shape, clipped.clip_rect, &mut painted);
        }
        out.drop_without_applying_deltas();
        painted
    }

    fn settled(&mut self) -> Painted {
        for _ in 0..10 {
            self.frame(Vec::new());
        }
        self.frame(Vec::new())
    }
}

/// The dialog on the sample company's first unexplained payment, its TDS questions open with the
/// GST of the amount asked too.
fn dialog(dir: &tempfile::TempDir, tr: &Tr) -> Page {
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name.starts_with("Saptagiri"))
        .unwrap();
    let screen = BankScreen::worker(&bank.name, bank.id, date!(2026 - 11 - 21));
    let worker = ApiWorker::spawn(api).unwrap();
    let mut page = Page {
        ctx: egui::Context::default(),
        app: AppCtx {
            api: Some(worker),
            tr: tr.clone(),
            ..AppCtx::default()
        },
        screen,
        now: 0.0,
    };
    ledgerly_app::i18n::set_current(tr);
    for _ in 0..2000 {
        page.frame(Vec::new());
        if !page.screen.is_loading() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let paid_to = tr.t("bank.voucher.paid_to");
    for _ in 0..40 {
        if page.screen.open_voucher_dialog().is_ok() {
            if page.settled().iter().any(|(t, _)| *t == paid_to) {
                page.screen
                    .set_voucher_tds(TdsNature::Contractor, "50000", "ADV-1");
                page.screen.set_voucher_tds_gst("");
                page.settled();
                return page;
            }
            page.screen.close_voucher_dialog();
        }
        page.screen.focus_next();
    }
    panic!("no payment line can make a voucher")
}

fn languages() -> [Tr; 2] {
    let catalog = Catalog::builtin().unwrap();
    ["en", "hi"].map(|code| catalog.tr(code))
}

#[test]
fn save_and_back_stay_in_the_window_with_every_question_open() {
    for tr in languages() {
        let dir = tempfile::tempdir().unwrap();
        let mut page = dialog(&dir, &tr);
        // A refusal adds its line: no GST is typed.
        page.screen.set_voucher_ledger("Staff welfare");
        page.screen.save_voucher();
        assert_eq!(
            page.screen.voucher_error(),
            Some(tr.t("voucher.advtds.gst_missing").as_str())
        );
        let painted = page.settled();
        for key in ["bank.voucher.save", "bank.voucher.back"] {
            let word = tr.t(key);
            assert!(
                painted
                    .iter()
                    .any(|(t, r)| *t == word && r.is_positive() && WINDOW.contains_rect(*r)),
                "{}: {word} is not in the window: {:?}",
                tr.code(),
                painted
                    .iter()
                    .filter(|(t, _)| *t == word)
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn tab_shows_each_control_it_reaches() {
    let tr = Catalog::builtin().unwrap().tr("en");
    let dir = tempfile::tempdir().unwrap();
    let mut page = dialog(&dir, &tr);
    let mut reached = std::collections::BTreeSet::new();
    for _ in 0..20 {
        let tab = |pressed| Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        page.frame(vec![tab(true), tab(false)]);
        page.settled();
        let id = page
            .ctx
            .memory(egui::Memory::focused)
            .unwrap_or_else(|| panic!("nothing has the keyboard after {}", reached.len()));
        let shown = page.ctx.read_response(id).unwrap();
        assert!(
            shown.interact_rect.height() >= 10.0
                && shown.interact_rect.expand2(vec2(0.0, -4.0)).is_positive()
                && WINDOW.contains(shown.interact_rect.center()),
            "a control that has the keyboard is out of view: {:?}",
            shown.interact_rect
        );
        reached.insert(id.value());
    }
    // Paid to, narration, the box, the amount, the reference, six natures, the GST box and its
    // amount, Save and Back.
    assert!(reached.len() >= 15, "{} controls", reached.len());
}

#[test]
fn the_natures_are_in_the_language_of_the_screen() {
    let [_, hindi] = languages();
    let dir = tempfile::tempdir().unwrap();
    let painted = dialog(&dir, &hindi).settled();
    for nature in TdsNature::ALL {
        assert!(
            !painted.iter().any(|(t, _)| t == nature.label()),
            "{} is in English",
            nature.label()
        );
        assert_ne!(hindi.lit(nature.label()), nature.label());
    }
}
