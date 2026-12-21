//! Round s110: the Sales Register and the Purchase Register open by month, Enter opens the month's
//! vouchers, Enter again a voucher, and Ctrl+E writes the register to a file.
//!
//! Provenance (`derived`): the layout is from
//! <https://help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/>, read
//! 2026-12-21 ("The report displays a month-wise view of sales transactions", "Drill down from the
//! sales register to view the sales vouchers recorded for that month"). The figures are the
//! sample company's own vouchers (crates/ledgerly-sample/assets/godavari.toml), added by hand: its
//! sales dated September 2026 are SI/0372 of 1,20,000.00 and SI/0381 of 96,250.00, together
//! 2,16,250.00; its only purchase of that month is PB/0118 of 2,14,300.00. Its year starts on
//! 1 April 2026, so September is the sixth month.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{ColumnSpec, ReportKind};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::screens::report_view::{ReportViewScreen, cell_text};
use ledgerly_app::shell::navigate::{menu_entries, open_target, report_screen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Clock;
use ledgerly_model::BaseVoucherKind;
use time::OffsetDateTime;
use time::macros::date;

const SEPTEMBER: usize = 5;

/// The sample company, its context and one egui context: the focus of a screen lives in it.
struct Desk {
    app: AppCtx,
    ctx: egui::Context,
}

impl Desk {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("s110_registers_{name}.ledgerly"));
        let _removed = std::fs::remove_file(&path);
        let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
        let books = api.books().unwrap().value().unwrap().clone();
        Desk {
            app: AppCtx {
                books: Some(books),
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            ctx: egui::Context::default(),
        }
    }

    /// One frame of `screen` with `key` pressed: what it does and the texts it paints.
    fn frame(
        &mut self,
        screen: &mut dyn Screen,
        key: Option<(Key, Modifiers)>,
    ) -> (ScreenAction, Vec<String>) {
        let events = key
            .map(|(key, modifiers)| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            })
            .into_iter()
            .collect();
        let input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..RawInput::default()
        };
        let mut action = ScreenAction::Stay;
        let app = &mut self.app;
        let output = self.ctx.run_ui(input, |ui| action = screen.ui(ui, app));
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
        output.drop_without_applying_deltas();
        (action, texts)
    }

    /// Frames of `screen` until it paints `wanted`.
    fn until(&mut self, screen: &mut dyn Screen, wanted: &str) -> Vec<String> {
        let start = Instant::now();
        loop {
            let (_stay, texts) = self.frame(screen, None);
            if texts.iter().any(|t| t == wanted) {
                return texts;
            }
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "{wanted:?} never came: {texts:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn register(&mut self, kind: BaseVoucherKind) -> ReportViewScreen {
        let mut screen =
            report_screen(ReportKind::Register(kind), self.app.books.as_ref().unwrap()).unwrap();
        let _texts = self.until(&mut screen, "Sep 2026");
        screen
    }
}

fn collect(shape: &Shape, out: &mut Vec<String>) {
    match shape {
        Shape::Text(t) => out.push(t.galley.text().to_owned()),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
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

fn pushed(action: ScreenAction) -> Box<dyn Screen> {
    match action {
        ScreenAction::Push(screen) => screen,
        ScreenAction::Stay | ScreenAction::Replace(_) | ScreenAction::Pop => {
            panic!("Enter opens a screen")
        }
    }
}

fn has(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|t| t == wanted)
}

#[test]
fn both_registers_are_in_the_menu_and_the_palette_opens_them() {
    let desk = Desk::new("menu");
    for (key, title) in [
        ("sales-register", "Sales register"),
        ("purchase-register", "Purchase register"),
    ] {
        let target = PaletteTarget::Report(key.to_owned());
        let row = menu_entries().into_iter().find(|e| e.target == target);
        assert_eq!(row.unwrap().title, title);
        let screen = open_target(&target, &desk.app).unwrap();
        assert_eq!(screen.title(&ledgerly_app::i18n::Tr::default()), title);
    }
}

#[test]
fn the_sales_register_opens_by_month_and_enter_walks_to_the_voucher() {
    let mut desk = Desk::new("sales");
    let mut screen = desk.register(BaseVoucherKind::Sales);
    // The month's line: two vouchers, none cancelled, 2,16,250.00 (see the header).
    let september = screen.report().rows.get(SEPTEMBER).unwrap();
    assert_eq!(september.label, "Sep 2026");
    let cells: Vec<String> = september.cells.iter().map(cell_text).collect();
    assert_eq!(cells, ["2", "0", "2,16,250.00 Dr"]);

    screen.select(SEPTEMBER);
    let params = screen.selected_drill_params().unwrap().unwrap();
    assert_eq!(params.period.from(), date!(2026 - 09 - 01));
    assert_eq!(params.period.to(), date!(2026 - 09 - 30));
    assert_eq!(params.columns, ColumnSpec::Single);

    let (action, texts) = desk.frame(&mut screen, Some((Key::Enter, Modifiers::NONE)));
    // A voucher's total has no side, so the screen writes none.
    assert!(has(&texts, "2,16,250.00"), "{texts:?}");
    let mut month = pushed(action);
    let texts = desk.until(month.as_mut(), "SI/0372");
    for wanted in ["SI/0381", "1,20,000.00", "96,250.00", "2,16,250.00"] {
        assert!(has(&texts, wanted), "{wanted}: {texts:?}");
    }
    assert!(!has(&texts, "SI/0390"), "an October sale: {texts:?}");

    let (action, _texts) = desk.frame(month.as_mut(), Some((Key::Enter, Modifiers::NONE)));
    let mut voucher = pushed(action);
    // The report hands the voucher to its entry screen, as the Day Book does (round s32).
    match desk.frame(voucher.as_mut(), None).0 {
        ScreenAction::Replace(entry) => assert_eq!(
            entry.title(&ledgerly_app::i18n::Tr::default()),
            "Sales alteration SI/0372"
        ),
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("the voucher opens for alteration")
        }
    }
}

#[test]
fn the_purchase_register_lists_purchases_only() {
    let mut desk = Desk::new("purchase");
    let screen = desk.register(BaseVoucherKind::Purchase);
    let cells: Vec<String> = screen
        .report()
        .rows
        .get(SEPTEMBER)
        .unwrap()
        .cells
        .iter()
        .map(cell_text)
        .collect();
    assert_eq!(cells, ["1", "0", "2,14,300.00 Dr"]);
}

#[test]
fn ctrl_e_writes_the_register() {
    let mut desk = Desk::new("export");
    let mut screen = desk.register(BaseVoucherKind::Sales);
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s110_sales_register.csv");
    let _removed = std::fs::remove_file(&file);
    let target = file.clone();
    screen.set_export_picker(Box::new(move |_suggested| Some(target.clone())));
    let _stay = desk.frame(&mut screen, Some((Key::E, Modifiers::COMMAND)));
    let start = Instant::now();
    while screen.is_exporting() || !file.exists() {
        let _stay = desk.frame(&mut screen, None);
        assert!(start.elapsed() < Duration::from_secs(30), "no file");
        std::thread::sleep(Duration::from_millis(5));
    }
    let text = std::fs::read_to_string(&file).unwrap();
    let line = text.lines().find(|l| l.contains("Sep 2026")).unwrap();
    assert!(line.contains("216250.00"), "{line}");
}
