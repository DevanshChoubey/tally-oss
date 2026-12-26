//! Round s112: the bill photo screen for a registered company: what it asks, the item rows, both
//! figures on a mismatch, a bill or a file met before, confirming from the keyboard, choosing and
//! dropping a file, and the purchase form.
//!
//! provenance: derived. 10,000.00 at 18 per cent within Karnataka is CGST 900.00 and SGST 900.00
//! (CGST Act s.9), 11,800.00 in all; 17 November and 30 days is 17 December 2026.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s112_fixture/mod.rs"]
mod s112_fixture;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Accepted, Api, DraftField, FixedAnswers, NEEDS_REVIEW_PERMILLE, OcrLine, OcrOutput,
};
use ledgerly_app::screens::purchase_bill::PurchaseBillScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Outcome;
use s112_fixture::*;
use sha2::{Digest, Sha256};
use time::macros::date;

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut hex, b| {
            use std::fmt::Write as _;
            write!(hex, "{b:02x}").unwrap();
            hex
        })
}

/// A stand-in photo of its own colour, so each file has its own hash.
fn png(dir: &Path, name: &str, shade: u8) -> (PathBuf, Vec<u8>) {
    let path = dir.join(name);
    let img = image::RgbImage::from_pixel(56, 76, image::Rgb([250, 247, shade]));
    img.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    (path, bytes)
}

fn recorded(bytes: &[u8], confidence: u16, lines: &[&str]) -> OcrOutput {
    OcrOutput {
        doc_hash: hex(bytes),
        lines: lines
            .iter()
            .zip(1_u32..)
            .map(|(text, n)| OcrLine {
                tilt_permille: None,
                page: 1,
                text: (*text).to_owned(),
                bbox: [3, n * 5, 40, 2],
                confidence_permille: confidence,
            })
            .collect(),
    }
}

fn local(total: &str) -> Vec<String> {
    vec![
        "Supplier: Tungabhadra Electricals".to_owned(),
        format!("GSTIN: {}", gstin_of(LOCAL_GSTIN)),
        "Invoice No: TE/118".to_owned(),
        "Date: 17/11/2026".to_owned(),
        "Taxable Value 10,000.00".to_owned(),
        "CGST @ 9% 900.00".to_owned(),
        "SGST @ 9% 900.00".to_owned(),
        format!("Total {total}"),
    ]
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// An OCR reader whose models are not installed.
#[derive(Debug)]
struct NoModels;

impl ledgerly_api::BillOcr for NoModels {
    fn info(&self) -> ledgerly_api::ProviderInfo {
        ledgerly_api::ProviderInfo {
            name: "ocrs".to_owned(),
            version: "1".to_owned(),
            place: ledgerly_api::ProviderPlace::ThisComputer,
        }
    }
    fn status(&self) -> ledgerly_api::ProviderStatus {
        ledgerly_api::ProviderStatus::NotInstalled {
            reason: "the OCR model files are not there".to_owned(),
        }
    }
    fn read_png(
        &self,
        _png: &[u8],
        _sha256: &str,
        _cancel: &ledgerly_core::CancelToken,
    ) -> Result<OcrOutput, ledgerly_api::AssistError> {
        panic!("no picture is read without the models")
    }
}

struct Harness {
    width: f32,
    height: f32,
    ctx: egui::Context,
    screen: PurchaseBillScreen,
    app: AppCtx,
    pushed: Option<Box<dyn Screen>>,
    _dir: tempfile::TempDir,
}

fn walk(shape: &Shape, out: &mut String) {
    if let Shape::Text(text) = shape {
        out.push_str(text.galley.text());
        out.push('\n');
    } else if let Shape::Vec(shapes) = shape {
        for shape in shapes {
            walk(shape, out);
        }
    }
}

fn drawn(shapes: &[ClippedShape]) -> String {
    let mut out = String::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// The middle of the text `name`, when `shape` draws it.
fn text_at(shape: &Shape, name: &str) -> Option<egui::Pos2> {
    if let Shape::Text(text) = shape {
        (text.galley.text() == name).then(|| text.visual_bounding_rect().center())
    } else if let Shape::Vec(shapes) = shape {
        shapes.iter().find_map(|s| text_at(s, name))
    } else {
        None
    }
}

/// How many pictures `shape` draws: the bill's page and the cut-outs beside the values.
fn pictures(shape: &Shape) -> usize {
    if let Shape::Rect(rect) = shape {
        usize::from(rect.brush.is_some())
    } else if let Shape::Vec(shapes) = shape {
        shapes.iter().map(pictures).sum()
    } else {
        0
    }
}

impl Harness {
    fn pictures(&mut self) -> usize {
        let shapes = self.shapes(RawInput::default());
        shapes.iter().map(|s| pictures(&s.shape)).sum()
    }

    fn new(dir: tempfile::TempDir, api: Api) -> Self {
        ledgerly_app::release::set_ai_enabled(true);
        ledgerly_app::shell::navigate::set_clock_override(date!(2026 - 11 - 21), 15);
        let books = ok(api.books());
        Self {
            width: 1280.0,
            height: 1400.0,
            ctx: egui::Context::default(),
            screen: PurchaseBillScreen::default(),
            app: AppCtx {
                books: Some(books),
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            pushed: None,
            _dir: dir,
        }
    }

    fn run(&mut self, input: RawInput) -> String {
        drawn(&self.shapes(input))
    }

    fn shapes(&mut self, input: RawInput) -> Vec<ClippedShape> {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(self.width, self.height),
            )),
            ..input
        };
        let out = self.ctx.run_ui(input, |ui| {
            if let ScreenAction::Push(screen) = self.screen.ui(ui, &mut self.app) {
                self.pushed = Some(screen);
            }
        });
        let shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
        shapes
    }

    fn frame(&mut self) -> String {
        self.run(RawInput::default())
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) -> String {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.run(RawInput {
            events: vec![event(true), event(false)],
            ..RawInput::default()
        })
    }

    /// Clicks the words `name` where they are drawn.
    fn click(&mut self, name: &str) {
        let out = self.shapes(RawInput::default());
        let at = out
            .iter()
            .find_map(|s| text_at(&s.shape, name))
            .unwrap_or_else(|| panic!("{name:?} is not drawn"));
        for pressed in [true, false] {
            let press = Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let _ = self.run(RawInput {
                events: vec![Event::PointerMoved(at), press],
                ..RawInput::default()
            });
        }
    }

    fn settle(&mut self, wanted: &str) -> String {
        let mut text = String::new();
        for _ in 0..1500 {
            text = self.frame();
            if text.contains(wanted) {
                return text;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("never drew {wanted:?}; last frame:\n{text}");
    }

    fn scroll(&mut self, by: f32) {
        // Over the card, in every window the tests use.
        let middle = egui::pos2(600.0, 400.0);
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, by),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        let _ = self.run(RawInput {
            events: vec![Event::PointerMoved(middle), wheel],
            ..RawInput::default()
        });
        let _ = self.frame();
    }

    fn read(&mut self, path: &Path) {
        self.read_in(path, "Read a bill");
    }

    fn read_in(&mut self, path: &Path, title: &str) {
        let _ = self.settle(title);
        let _ = self.run(RawInput {
            events: vec![Event::Text(path.display().to_string())],
            ..RawInput::default()
        });
        let _ = self.key(Key::Enter, Modifiers::NONE);
    }

    /// Types `text` in the box called `name`, found by its accessible name, and leaves it.
    fn type_in(&mut self, id: egui::Id, text: &str) {
        self.ctx.memory_mut(|m| m.request_focus(id));
        let _ = self.frame();
        let _ = self.run(RawInput {
            events: vec![Event::Text(text.to_owned())],
            ..RawInput::default()
        });
        let _ = self.key(Key::Enter, Modifiers::NONE);
    }

    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&mut Api) -> T + Send + 'static) -> T {
        let mut ticket = self.app.api.as_ref().unwrap().run(f);
        for _ in 0..1500 {
            if let Poll::Ready(v) = ticket.poll() {
                return v;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("no answer")
    }

    fn voucher_count(&self) -> usize {
        self.ask(|api| ok(api.books()).vouchers.len())
    }

    /// Confirms every value of the only draft that waits, as each Confirm button does.
    fn confirm_all(&mut self) {
        let waiting = self.ask(|api| {
            let drafts = api.ai_drafts().unwrap();
            let ledgerly_api::Proposal::VoucherDraft(draft) = &drafts[0].proposal else {
                panic!("a voucher draft")
            };
            ledgerly_api::needs_review(draft)
        });
        assert_ne!(waiting, [], "nothing waits");
        for field in waiting {
            self.screen.confirm_field(field);
        }
    }

    /// The box for the place of supply of the only draft.
    fn place(&mut self, text: &str) {
        let id = self.ask(|api| api.ai_drafts().unwrap()[0].id.0);
        self.type_in(egui::Id::unique(("bill-place", id)), text);
    }
}

/// The screen on a company whose reader knows the bill printed with `lines`.
fn on_bill(confidence: u16, lines: &[String]) -> (Harness, PathBuf) {
    let (dir, mut api) = books(true);
    let (path, bytes) = png(dir.path(), "bill.png", 240);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let known = FixedAnswers::new().with_document(recorded(&bytes, confidence, &lines));
    api.attach_assistant(Box::new(known));
    (Harness::new(dir, api), path)
}

#[test]
fn a_local_bill_is_asked_its_place_shown_whole_and_posted_from_the_keyboard() {
    let (mut h, path) = on_bill(940, &local("11,800.00"));
    h.read(&path);
    let text = h.settle("Give the place of supply");
    assert!(text.contains("Supplier's ledger"), "{text}");
    h.place("29");
    let _ = h.settle("Choose the purchase or expense ledger");
    h.screen.choose_ledger(0, PURCHASES);
    let text = h.settle("Every figure read from the bill is the engine's.");
    assert!(text.contains("29 Karnataka"), "{text}");
    assert!(
        text.contains("Opens bill TE/118 on the supplier for 11,800.00, due 17 Dec 2026."),
        "{text}"
    );
    assert_eq!(h.voucher_count(), 0, "nothing is posted before Accept");
    let _ = h.key(Key::A, Modifiers::COMMAND | Modifiers::CTRL);
    let _ = h.settle("posted.");
    assert_eq!(h.voucher_count(), 1);
}

#[test]
fn a_total_that_differs_shows_both_figures_and_accept_does_nothing() {
    let (mut h, path) = on_bill(940, &local("11,900.00"));
    h.read(&path);
    // The reader marks figures that cannot agree; the person looks at them first.
    let _ = h.settle("need review");
    h.confirm_all();
    let _ = h.settle("Give the place of supply");
    h.place("29");
    h.screen.choose_ledger(0, PURCHASES);
    let text = h.settle("On the bill");
    assert!(text.contains("11,900.00"), "{text}");
    assert!(text.contains("11,800.00"), "{text}");
    let _ = h.key(Key::A, Modifiers::COMMAND | Modifiers::CTRL);
    let _ = h.frame();
    assert_eq!(h.voucher_count(), 0);
}

#[test]
fn every_value_is_confirmed_with_space_alone() {
    // The Confirm button of the first value has the keyboard when the draft comes up, and each
    // confirmation hands it to the next one.
    let (mut h, path) = on_bill(NEEDS_REVIEW_PERMILLE, &local("11,800.00"));
    h.read(&path);
    let _ = h.settle("need review");
    for _ in 0..40 {
        let _ = h.key(Key::Space, Modifiers::NONE);
        for _ in 0..8 {
            let _ = h.frame();
            std::thread::sleep(Duration::from_millis(1));
        }
        if !h.frame().contains("Confirm") {
            break;
        }
    }
    let text = h.settle("Give the place of supply");
    assert!(!text.contains("needs review"), "{text}");
    assert!(text.contains("you confirmed"), "{text}");
}

#[test]
fn a_file_is_chosen_in_the_dialog_or_dropped_and_two_at_once_are_not_read() {
    let (mut h, path) = on_bill(940, &local("11,800.00"));
    let _ = h.settle("Read a bill");
    let drop = |paths: &[&Path]| RawInput {
        dropped_files: paths
            .iter()
            .map(|p| Arc::new(Dropped(p.to_path_buf())) as _)
            .collect(),
        ..RawInput::default()
    };
    let _ = h.run(drop(&[&path, &path]));
    let _ = h.settle("Drop one bill at a time.");
    assert_eq!(h.ask(|api| api.ai_activity().unwrap().len()), 0);
    let _ = h.run(drop(&[&path]));
    let _ = h.settle("Give the place of supply");

    let (mut h, path) = on_bill(940, &local("11,800.00"));
    let _ = h.settle("Read a bill");
    ledgerly_app::ui::dialogs::script_open_file(path);
    let _ = h.key(Key::O, Modifiers::COMMAND | Modifiers::CTRL);
    let _ = h.settle("Give the place of supply");
}

#[test]
fn a_file_read_before_opens_its_draft_and_a_bill_met_before_is_named() {
    let (mut h, path) = on_bill(940, &local("11,800.00"));
    h.read(&path);
    let _ = h.settle("Give the place of supply");
    let _ = h.key(
        Key::O,
        Modifiers::COMMAND | Modifiers::CTRL | Modifiers::ALT,
    );
    h.read(&path);
    let text = h.settle("This file was read before.");
    assert!(text.contains("waits in the review queue"), "{text}");
    let _ = h.key(Key::Enter, Modifiers::NONE);
    let _ = h.settle("Give the place of supply");
    assert_eq!(h.ask(|api| api.ai_drafts().unwrap().len()), 1);

    // Another photo of a bill that is posted: named, and blocked.
    let (dir, mut api) = books(true);
    let lines = local("11,800.00");
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (id, _) = read_bill(&mut api, &lines);
    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    let (path, bytes) = png(dir.path(), "second.png", 200);
    let known = FixedAnswers::new().with_document(recorded(&bytes, 940, &lines));
    api.attach_assistant(Box::new(known));
    let mut h = Harness::new(dir, api);
    h.read(&path);
    let text = h.settle("This may be a bill you have already entered.");
    assert!(text.contains(v.number.as_deref().unwrap()), "{text}");
}

#[test]
fn enter_opens_the_purchase_form_and_a_bill_saved_there_is_shown_as_posted() {
    let (mut h, path) = on_bill(940, &local("11,800.00"));
    h.read(&path);
    let _ = h.settle("Give the place of supply");
    let id = h.ask(|api| api.ai_drafts().unwrap()[0].id);
    let _ = h.key(Key::Enter, Modifiers::NONE);
    assert!(h.pushed.is_some(), "the purchase form opens");
    // The form was closed without saving: the draft is still here.
    let _ = h.settle("Give the place of supply");
    // Opened again, and saved there this time.
    let _ = h.key(Key::Enter, Modifiers::NONE);
    h.ask(move |api| {
        let draft = api.ai_draft(id).unwrap();
        let ledgerly_api::Proposal::VoucherDraft(draft) = draft.proposal else {
            panic!("a voucher draft")
        };
        let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
        let voucher = voucher_of(&check.outcome).clone();
        ok(api.post_from_draft(id, voucher, None, false));
    });
    let _ = h.settle("posted.");
}

#[test]
fn a_supplier_not_in_the_books_is_created_from_the_bill() {
    let mut bill = local("11,800.00");
    bill[0] = "Supplier: Sharavathi Cables".to_owned();
    bill[1] = format!("GSTIN: {}", gstin_of("29QRSTU4321V1Z"));
    let (mut h, path) = on_bill(940, &bill);
    h.read(&path);
    let _ = h.settle("New supplier");
    let _ = h.key(Key::C, Modifiers::ALT);
    let text = h.settle("Sharavathi Cables");
    assert!(text.contains("Sundry Creditors"), "{text}");
    assert!(text.contains(gstin_of("29QRSTU4321V1Z").as_str()), "{text}");
    assert!(text.contains("Karnataka"), "{text}");
}

/// A PDF of two pages: its words are shown where they stand, read without the assistant's OCR, and
/// each page can be turned to. Amounts by hand: 9% of 10,000.00 is 900.00, twice.
#[test]
fn a_pdf_shows_its_words_and_its_pages_are_turned() {
    // Written by hand with the lines of `local`: four on the first page and four on the second.
    let pdf = include_bytes!("fixtures/s112-two-pages.pdf");
    let (dir, mut api) = books(true);
    let path = dir.path().join("bill.pdf");
    std::fs::write(&path, pdf).unwrap();
    api.attach_assistant(Box::new(FixedAnswers::new()));
    let mut h = Harness::new(dir, api);
    h.read(&path);
    let text = h.settle("Give the place of supply");
    assert!(text.contains("bill.pdf, 2 pages"), "{text}");
    assert!(text.contains("Page 1 of 2"), "{text}");
    assert!(text.contains("Invoice No: TE/118"), "{text}");
    assert!(!text.contains("CGST @ 9% 900.00"), "{text}");
    h.click("Next page");
    let text = h.settle("Page 2 of 2");
    assert!(text.contains("CGST @ 9% 900.00"), "{text}");
    assert!(!text.contains("Invoice No: TE/118"), "{text}");
    h.place("29");
    h.screen.choose_ledger(0, PURCHASES);
    let _ = h.settle("Every figure read from the bill is the engine's.");
}

#[test]
fn a_jpeg_photo_is_read_and_a_file_that_is_no_bill_is_refused_unlogged() {
    let (dir, mut api) = books(true);
    let path = dir.path().join("bill.jpg");
    image::RgbImage::from_pixel(56, 76, image::Rgb([250, 247, 240]))
        .save(&path)
        .unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let lines = local("11,800.00");
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let known = FixedAnswers::new().with_document(recorded(&bytes, 940, &lines));
    api.attach_assistant(Box::new(known));
    let other = dir.path().join("notes.txt");
    std::fs::write(&other, "no bill").unwrap();
    let mut h = Harness::new(dir, api);
    h.read(&other);
    let _ = h.settle("the file is not a PNG or JPEG photo or a PDF.");
    assert_eq!(h.ask(|api| api.ai_activity().unwrap().len()), 0);
    h.click("Choose another file");
    h.read(&path);
    let _ = h.settle("Give the place of supply");
}

/// The bar says that Enter opens the purchase form, and Space confirms. A Confirm button has the
/// keyboard as soon as the draft comes up, so Enter must not pass a value nobody looked at.
#[test]
fn enter_opens_the_form_and_confirms_nothing_while_a_confirm_button_has_the_keyboard() {
    let (mut h, path) = on_bill(NEEDS_REVIEW_PERMILLE, &local("11,800.00"));
    h.read(&path);
    let _ = h.settle("need review");
    let _ = h.frame();
    let _ = h.key(Key::Enter, Modifiers::NONE);
    assert!(h.pushed.is_some(), "the purchase form opens");
    let text = h.settle("need review");
    assert!(!text.contains("you confirmed"), "{text}");
}

/// Space held down repeats: it confirms the one value it was pressed on, not those after it.
#[test]
fn space_held_down_confirms_one_value() {
    let (mut h, path) = on_bill(NEEDS_REVIEW_PERMILLE, &local("11,800.00"));
    h.read(&path);
    let _ = h.settle("need review");
    let _ = h.frame();
    for _ in 0..30 {
        let _ = h.run(RawInput {
            events: vec![Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..RawInput::default()
        });
        std::thread::sleep(Duration::from_millis(2));
    }
    let text = h.settle("you confirmed");
    assert_eq!(text.matches("you confirmed").count(), 1, "{text}");
}

/// Each value that waits has its place on the picture beside it, until it is confirmed. By hand:
/// the supplier, its GSTIN, the number and the date; the amounts of the value, the two taxes and
/// the supplier's line, and its name there; the printed total. That is ten, and the page itself.
#[test]
fn a_value_to_confirm_has_its_place_on_the_picture_beside_it() {
    let (mut h, path) = on_bill(NEEDS_REVIEW_PERMILLE, &local("11,800.00"));
    h.read(&path);
    let _ = h.settle("need review");
    assert_eq!(h.pictures(), 11);
    let _ = h.key(Key::Space, Modifiers::NONE);
    let _ = h.settle("you confirmed");
    assert_eq!(h.pictures(), 10);
    // Values read surely are not asked about.
    let (mut sure, path) = on_bill(940, &local("11,800.00"));
    sure.read(&path);
    let _ = sure.settle("Give the place of supply");
    assert_eq!(sure.pictures(), 1);
}

#[test]
fn a_bill_of_which_little_was_read_goes_to_the_purchase_form_with_enter() {
    let lines = ["Date: 17/11/2026".to_owned(), "Total 11,800.00".to_owned()];
    let (mut h, path) = on_bill(NEEDS_REVIEW_PERMILLE, &lines);
    h.read(&path);
    let text = h.settle("Little was read from this bill.");
    assert!(text.contains("A bill in Hindi has to be typed"), "{text}");
    let _ = h.key(Key::Enter, Modifiers::NONE);
    let _ = h.frame();
    assert!(h.pushed.is_some(), "the purchase form opens");
}

#[test]
fn two_figures_that_differ_ask_to_look_at_the_bill_first() {
    let (mut h, path) = on_bill(940, &local("11,900.00"));
    h.read(&path);
    // The reader marks figures that cannot agree; the person looks at them first.
    let _ = h.settle("need review");
    h.confirm_all();
    let _ = h.settle("Give the place of supply");
    h.place("29");
    h.screen.choose_ledger(0, PURCHASES);
    let text = h.settle("Compare each amount with the bill first");
    assert!(text.contains("freight or packing"), "{text}");
}

// ---- round s112, the closing list ----------------------------------------------------------------

/// Without the models a PDF of words is read, a photo is not, and a PDF with a picture among its
/// pages is refused whole, with the page named.
#[test]
fn without_the_models_only_a_pdf_of_words_is_read_and_a_picture_page_is_named() {
    let (dir, mut api) = books(true);
    api.attach_bill_ocr(Arc::new(NoModels));
    let words = dir.path().join("words.pdf");
    std::fs::write(&words, include_bytes!("fixtures/s112-two-pages.pdf")).unwrap();
    let mixed = dir.path().join("mixed.pdf");
    let bytes = include_bytes!("../../ledgerly-api/tests/fixtures/s112-text-and-picture.pdf");
    std::fs::write(&mixed, bytes).unwrap();
    let (photo, _) = png(dir.path(), "photo.png", 200);
    let mut h = Harness::new(dir, api);
    let text = h.settle("Read a bill");
    assert!(text.contains("is read without the OCR models"), "{text}");
    h.read(&mixed);
    let _ = h.settle("pages 2 are pictures");
    h.screen = PurchaseBillScreen::default();
    h.read(&photo);
    let _ = h.settle("photo.png is a picture.");
    assert_eq!(h.ask(|api| api.ai_drafts().unwrap().len()), 0);
    h.screen = PurchaseBillScreen::default();
    h.read(&words);
    let _ = h.settle("Draft purchase voucher");
}

/// The values of a PDF's own words are confirmed together, once each was in sight beside its place;
/// the supplier's GSTIN, the number and the date are not among them.
#[test]
fn a_pdfs_values_are_confirmed_together_but_never_the_number_the_date_or_the_supplier() {
    let (mut h, path) = rows_in_a_pdf();
    h.height = 760.0;
    h.read(&path);
    let _ = h.settle("Draft purchase voucher");
    // The card is longer than the window; what counts as seen is tested beside the cut-outs.
    for _ in 0..40 {
        h.scroll(-60.0);
    }
    let _ = h.settle("values read from the PDF's own words");
    let button = {
        let text = h.frame();
        let line = text.lines().find(|l| l.contains("the PDF's own words"));
        line.unwrap().to_owned()
    };
    let review = |h: &Harness| {
        h.ask(|api| {
            let ledgerly_api::Proposal::VoucherDraft(draft) = &api.ai_drafts().unwrap()[0].proposal
            else {
                panic!("a voucher draft")
            };
            ledgerly_api::needs_review(draft)
        })
    };
    let alone = review(&h)
        .into_iter()
        .filter(|f| {
            matches!(
                f,
                DraftField::PartyName
                    | DraftField::SupplierGstin
                    | DraftField::InvoiceNumber
                    | DraftField::Date
            )
        })
        .count();
    h.click(&button);
    h.height = 3000.0;
    let text = h.settle("you confirmed");
    // What is left to confirm is what must be confirmed alone, and the printed place.
    let left = text.matches("\u{2713} Confirm").count();
    assert_eq!(left, alone + 1, "{text}");
}

/// The office suite's PDF of the reader's fixtures, whose rows wait for the person.
fn rows_in_a_pdf() -> (Harness, PathBuf) {
    let (dir, mut api) = books(true);
    api.attach_assistant(Box::new(FixedAnswers::new()));
    let path = dir.path().join("bill.pdf");
    let bytes = include_bytes!("../../ledgerly-assist/tests/fixtures/pdf/bill-office.pdf");
    std::fs::write(&path, bytes).unwrap();
    (Harness::new(dir, api), path)
}

/// No state runs past the window's edge, in either language, at the width the screen has in a
/// window 1366, 1024 and 800 points wide.
#[test]
fn the_card_keeps_inside_the_window_in_english_and_hindi() {
    let doubt = local("11,900.00");
    for language in ["en", "hi"] {
        let tr = ledgerly_app::i18n::Catalog::builtin().unwrap().tr(language);
        for width in [1110.0, 768.0, 692.0] {
            // The third bill is a PDF with item rows and a supplier the books do not have.
            for confidence in [Some(NEEDS_REVIEW_PERMILLE), Some(940), None] {
                let (mut h, path) = confidence.map_or_else(rows_in_a_pdf, |c| on_bill(c, &doubt));
                h.width = width;
                ledgerly_app::i18n::set_current(&tr);
                h.app.tr = tr.clone();
                h.read_in(&path, &tr.lit("Read a bill"));
                let _ = h.settle(&tr.lit("Draft purchase voucher"));
                for _ in 0..3 {
                    let _ = h.frame();
                }
                let edge = h
                    .shapes(RawInput::default())
                    .iter()
                    .filter(|s| !matches!(s.shape, Shape::Noop))
                    .map(|s| s.shape.visual_bounding_rect().right())
                    .filter(|right| right.is_finite())
                    .fold(0.0, f32::max);
                assert!(
                    edge <= width + 1.0,
                    "{language} at {width}, confidence {confidence:?}: drawn to {edge}: {:?}",
                    h.shapes(RawInput::default())
                        .iter()
                        .filter(|s| s.shape.visual_bounding_rect().right() > width + 1.0)
                        .map(|s| {
                            let mut words = String::new();
                            walk(&s.shape, &mut words);
                            (words, s.shape.visual_bounding_rect())
                        })
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    ledgerly_app::i18n::set_current(&ledgerly_app::i18n::Tr::default());
}

/// Rows seen and not read are counted for the person, and no line speaks of rows that are not
/// there; a bill with no table says that none was found.
#[test]
fn rows_that_were_not_read_are_counted_and_never_spoken_of_as_there() {
    let mut lines = local("11,800.00");
    lines.insert(4, "Description HSN Qty Rate Amount".to_owned());
    lines.insert(5, "LED Lamp 9W 940511 100 pcs 100.00 10,000.00".to_owned());
    let (mut h, path) = on_bill(NEEDS_REVIEW_PERMILLE, &lines);
    h.read(&path);
    let text = h.settle("Draft purchase voucher");
    assert!(!text.contains("The item rows above"), "{text}");
    assert!(
        text.contains("item rows and 0 were read") || text.contains("No table of items was found"),
        "{text}"
    );
}

/// What the bill should print and was not read stands as an empty line: a label the reader does not
/// know leaves no other sign. The supplier is in Karnataka, so in Karnataka the tax is in two heads
/// and in Maharashtra in one.
#[test]
fn every_value_that_was_not_read_stands_as_not_read() {
    let gstin = format!("GSTIN: {}", gstin_of(LOCAL_GSTIN));
    let (mut h, path) = on_bill(940, std::slice::from_ref(&gstin));
    h.read(&path);
    let text = h.settle("Not read on the bill");
    // By hand: the supplier's name, the number, the date, the value, the tax, the total, the
    // printed tax.
    assert_eq!(text.matches("Not read\n").count(), 7, "{text}");
    assert!(text.contains("CGST, SGST / IGST"), "{text}");
    assert!(text.contains("No table of items was found"), "{text}");
    h.place("29");
    let _ = h.settle("SGST\nNot read");
    let (mut h, path) = on_bill(940, &[gstin]);
    h.read(&path);
    let _ = h.settle("Not read on the bill");
    h.place("27");
    let _ = h.settle("IGST\nNot read");
}
