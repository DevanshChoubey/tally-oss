//! Round s110: at the window sizes people use, a figure is shown whole or not at all. A cut figure
//! reads as another figure ("Invoice total 5"), which is worse than none.
//!
//! provenance: derived. The windows are 1024x700, 1280x800 and 1366x768 points. A figure is whole
//! when its text is not shortened and lies, left to right, inside both the window and the part of
//! the page it is drawn in. The amounts looked for are worked out by hand beside each test.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(
    clippy::float_arithmetic,
    reason = "frame times and window positions, never money"
)]

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_api::{
    AnalysisKind, AuditReportKind, Cell, ColumnSpec, Detail, ForexReport, ReportFilter, ReportKind,
    ReportParams,
};
use ledgerly_api::{Api, Bucket as ApiBucket, Command, GroupCompany, GroupMember, Gstr1Section};
use ledgerly_app::i18n::{self, Catalog, Tr};
use ledgerly_app::screens::group_company::GroupReportScreen;
use ledgerly_app::screens::gst::{Bucket, ExceptionItem, Feed, GstScreen, GstTab};
use ledgerly_app::screens::home::{HomeData, HomeScreen};
use ledgerly_app::screens::item_invoice::{Field, InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen};
use ledgerly_app::shell::{Shell, submit};
use ledgerly_app::ui::format;
use ledgerly_app::ui::table::is_figure;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Date, FinancialYear, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Scenario};
use time::OffsetDateTime;
use time::macros::{date, datetime};

const WINDOWS: [(f32, f32); 3] = [(1024.0, 700.0), (1280.0, 800.0), (1366.0, 768.0)];

/// A painted text.
struct Painted {
    text: String,
    rect: Rect,
    /// The part of the window it can be seen in.
    shown: Rect,
    /// Whether it was shortened to fit.
    short: bool,
}

impl Painted {
    /// Whether all of it can be read, left to right.
    fn whole(&self) -> bool {
        !self.short
            && self.rect.min.x >= self.shown.min.x - 0.5
            && self.rect.max.x <= self.shown.max.x + 0.5
    }
}

fn painted(shapes: &[ClippedShape], window: Rect) -> Vec<Painted> {
    fn walk(shape: &Shape, shown: Rect, out: &mut Vec<Painted>) {
        match shape {
            Shape::Vec(items) => items.iter().for_each(|s| walk(s, shown, out)),
            Shape::Text(t) => out.push(Painted {
                text: t.galley.text().to_owned(),
                rect: t.visual_bounding_rect(),
                shown,
                short: t.galley.elided,
            }),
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
        walk(
            &clipped.shape,
            clipped.clip_rect.intersect(window),
            &mut out,
        );
    }
    out.retain(|p| p.rect.is_finite() && !p.text.trim().is_empty());
    out
}

fn frame(ctx: &Context, shell: &mut Shell, size: (f32, f32)) -> Vec<Painted> {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
    let input = RawInput {
        screen_rect: Some(window),
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let texts = painted(&out.shapes, window);
    out.drop_without_applying_deltas();
    texts
}

/// Frames until `ready`, then a few more for the layout to settle; the texts of the last.
fn settled(
    ctx: &Context,
    shell: &mut Shell,
    size: (f32, f32),
    what: &str,
    ready: impl Fn(&[Painted]) -> bool,
) -> Vec<Painted> {
    let start = Instant::now();
    while !ready(&frame(ctx, shell, size)) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{size:?}: {what} did not come"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..4 {
        let _texts = frame(ctx, shell, size);
    }
    frame(ctx, shell, size)
}

fn assert_figures_whole(texts: &[Painted], size: (f32, f32)) {
    let cut: Vec<String> = texts
        .iter()
        .filter(|p| is_figure(&p.text) && !p.whole())
        .map(|p| format!("{:?} at {:?} in {:?}", p.text, p.rect, p.shown))
        .collect();
    assert_eq!(cut, Vec::<String>::new(), "{size:?}: figures are cut");
}

fn assert_shown(texts: &[Painted], size: (f32, f32), wanted: &str) {
    assert!(
        texts.iter().any(|p| p.text == wanted && p.whole()),
        "{size:?}: {wanted:?} is shown whole"
    );
}

fn sample(path: &Path) -> Api {
    ledgerly_sample::create(path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

/// A shell on `root` with the company of `api` open and its books read.
fn shell_over(ctx: &Context, api: Api, root: Box<dyn Screen>) -> Shell {
    let mut shell = Shell::new(root);
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    submit::note_changed();
    let start = Instant::now();
    while shell.app_ctx_mut().books.is_none() {
        let _texts = frame(ctx, &mut shell, WINDOWS[0]);
        assert!(start.elapsed() < Duration::from_secs(30), "books arrive");
        std::thread::sleep(Duration::from_millis(5));
    }
    shell
}

// ---- a group's Trial Balance ----------------------------------------------------------------------

#[test]
fn a_groups_trial_balance_shows_its_credit_column() {
    // derived: the report has the columns Debit and Credit; both headings, the row of buttons and
    // every figure are inside the window.
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.ledgerly");
    let second = dir.path().join("second.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(sample(&first));
    let own = ledgerly_api::peek_company(&first).unwrap();
    let other = ledgerly_model::Company {
        name: "Second Test Traders".to_owned(),
        ..own
    };
    drop(Api::create_company(&second, &other, clock).unwrap());
    let group = GroupCompany {
        name: "Test Group".to_owned(),
        members: [first, second]
            .iter()
            .map(|path| GroupMember {
                name: ledgerly_api::peek_company(path).unwrap().name,
                path: path.clone(),
            })
            .collect(),
        from: date!(2026 - 04 - 01),
    };
    let file = dir
        .path()
        .join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    group.save(&file).unwrap();
    for size in WINDOWS {
        let ctx = Context::default();
        let screen = GroupReportScreen::new(file.clone(), dir.path().to_path_buf(), None);
        let mut shell = Shell::new(Box::new(screen));
        let texts = settled(&ctx, &mut shell, size, "the report", |texts| {
            texts.iter().any(|p| p.text == "Particulars")
        });
        for wanted in ["Particulars", "Debit", "Credit"] {
            assert_shown(&texts, size, wanted);
        }
        assert!(
            texts.iter().filter(|p| is_figure(&p.text)).count() > 4,
            "{size:?}: the rows have figures"
        );
        assert_figures_whole(&texts, size);
        let over: Vec<&str> = texts
            .iter()
            .filter(|p| p.rect.max.x > size.0 + 0.5)
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(over, Vec::<&str>::new(), "{size:?}: past the right edge");
    }
}

// ---- the sales invoice ----------------------------------------------------------------------------

#[test]
fn an_invoice_shows_its_amounts_and_its_total_whole() {
    // derived in s54_invoice_alter_balance.rs from the sample: SI/0412 is 25 x 3,850.00 =
    // 96,250.00 and 67 x 505.00 = 33,835.00; with 9% and 9% on 1,30,085.00 and the round off its
    // total is 1,53,500.00.
    let dir = tempfile::tempdir().unwrap();
    for (n, size) in WINDOWS.into_iter().enumerate() {
        let api = sample(&dir.path().join(format!("{n}.ledgerly")));
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("the sample's books are read")
        };
        let id = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some("SI/0412"))
            .unwrap()
            .id;
        let year = FinancialYear::april(2026).unwrap();
        let Ok(Outcome::Value(screen)) = ItemInvoiceScreen::alter(&books, id, year) else {
            panic!("SI/0412 opens for alteration")
        };
        let ctx = Context::default();
        let mut shell = shell_over(&ctx, api, Box::new(screen));
        let total = |p: &Painted| p.text.trim_start_matches('\u{20B9}').trim() == "1,53,500.00";
        let texts = settled(&ctx, &mut shell, size, "the invoice's total", |texts| {
            texts.iter().any(total)
        });
        assert!(
            texts.iter().any(|p| total(p) && p.whole()),
            "{size:?}: the invoice total is whole"
        );
        for wanted in ["96,250.00", "33,835.00", "Amount"] {
            assert_shown(&texts, size, wanted);
        }
        assert_figures_whole(&texts, size);
    }
}

/// Frames with the pointer put along `line`, from its left edge to 60 points past its right;
/// whether one of them shows `wanted`.
fn told_by_pointer(
    ctx: &Context,
    shell: &mut Shell,
    size: (f32, f32),
    line: Rect,
    wanted: &str,
) -> bool {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
    let mut x = line.min.x + 4.0;
    while x < line.max.x + 60.0 {
        // The pointer rests there a moment: a tooltip waits until it is still.
        for step in 0..12 {
            let at = egui::Event::PointerMoved(Pos2::new(x, line.center().y));
            let input = RawInput {
                screen_rect: Some(window),
                events: if step == 0 { vec![at] } else { Vec::new() },
                ..RawInput::default()
            };
            let out = ctx.run_ui(input, |ui| shell.show(ui));
            let texts = painted(&out.shapes, window);
            out.drop_without_applying_deltas();
            if texts.iter().any(|p| p.text == wanted) {
                return true;
            }
        }
        x += 6.0;
    }
    false
}

#[test]
fn a_partys_gstin_is_whole_and_its_check_is_told_on_every_invoice_form() {
    // Shree Ganesh Traders' GSTIN is in the sample. The sale has it in a box of its own, a quarter
    // of the row; the other forms have it beside the party's name.
    const GSTIN: &str = "27ZZZZZ0005Z1ZL";
    let dir = tempfile::tempdir().unwrap();
    for (n, base) in [
        BaseVoucherKind::Sales,
        BaseVoucherKind::Purchase,
        BaseVoucherKind::CreditNote,
        BaseVoucherKind::DebitNote,
    ]
    .into_iter()
    .enumerate()
    {
        for (m, mode) in [InvoiceMode::Item, InvoiceMode::Accounting]
            .into_iter()
            .enumerate()
        {
            for code in ["en", "hi"] {
                let api = sample(&dir.path().join(format!("gstin{n}{m}{code}.ledgerly")));
                let Outcome::Value(books) = api.books().unwrap() else {
                    panic!("the sample's books are read")
                };
                let masters = &books.masters;
                let kind = masters
                    .voucher_types
                    .values()
                    .find(|t| t.base == base)
                    .unwrap();
                let year = FinancialYear::april(2026).unwrap();
                let today = date!(2026 - 11 - 21);
                let Outcome::Value(mut screen) =
                    ItemInvoiceScreen::open_in(&books, kind.id, year, today, mode).unwrap()
                else {
                    panic!("the form opens")
                };
                for _ in 0..10 {
                    if screen.focus() == Field::Party {
                        break;
                    }
                    screen.submit(masters);
                }
                screen.set_party_text("Shree Ganesh Traders");
                screen.submit(masters);
                let ctx = Context::default();
                let mut shell = shell_over(&ctx, api, Box::new(screen));
                shell.set_language(code);
                ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
                let tr = Catalog::builtin().unwrap().tr(code);
                let words = [tr.t("invoice.check_ok"), tr.t("masters.check_ok")];
                for size in WINDOWS {
                    let what = format!("{base:?} {mode:?} {code} {size:?}");
                    let texts = settled(&ctx, &mut shell, size, &what, |texts| {
                        texts.iter().any(|p| p.text.contains(GSTIN))
                    });
                    let number = texts.iter().find(|p| p.text.contains(GSTIN)).unwrap();
                    assert!(number.whole(), "{what}: the GSTIN is whole");
                    let past: Vec<&str> = texts
                        .iter()
                        .filter(|p| p.rect.max.x > size.0 + 0.5)
                        .map(|p| p.text.as_str())
                        .collect();
                    assert_eq!(past, Vec::<&str>::new(), "{what}: past the right edge");
                    let told = texts.iter().any(|p| words.contains(&p.text) && p.whole())
                        || words
                            .iter()
                            .any(|w| told_by_pointer(&ctx, &mut shell, size, number.rect, w));
                    assert!(told, "{what}: the check of the GSTIN is told");
                }
            }
        }
    }
}

// ---- GSTR-1 ---------------------------------------------------------------------------------------

const REASON: &str = "The place of supply is not known: the party has no state and no GSTIN, so \
                      the tax cannot be split into central and state tax or integrated tax.";

fn gstr1() -> GstScreen {
    let section = |code, name, taxable, status| Gstr1Section {
        code,
        name,
        records: 12,
        taxable,
        tax: None,
        status,
        note: None,
    };
    let mut s = GstScreen::new("November 2026", None);
    s.switch_tab(GstTab::Gstr1);
    s.set_sections(vec![
        // 12,34,56,78,901 paise are Rs 12,34,56,789.01.
        section(
            "4A",
            "B2B invoices",
            Some(Paise::new(12_345_678_901)),
            ApiBucket::Ready,
        ),
        section(
            "12",
            "HSN summary, B2B supplies",
            Some(Paise::new(12_345_678_901)),
            ApiBucket::Ready,
        ),
        section(
            "held",
            "Vouchers held back",
            None,
            ApiBucket::NeedsCorrection,
        ),
    ]);
    s.set_gstr1(Feed::Loaded(vec![ExceptionItem {
        bucket: Bucket::NeedsCorrection,
        title: "Voucher 22".to_owned(),
        detail: REASON.to_owned(),
        voucher: Some(VoucherId(22)),
    }]));
    s
}

#[test]
fn gstr1_section_names_figures_and_reasons_are_whole() {
    for size in WINDOWS {
        let ctx = Context::default();
        let mut shell = Shell::new(Box::new(gstr1()));
        let texts = settled(&ctx, &mut shell, size, "the sections", |_| true);
        for wanted in [
            "4A B2B invoices",
            "12 HSN summary, B2B supplies",
            "Vouchers held back",
        ] {
            assert_shown(&texts, size, wanted);
        }
        let amounts = texts
            .iter()
            .filter(|p| p.text.contains("12,34,56,789.01") && p.whole())
            .count();
        assert_eq!(amounts, 2, "{size:?}: both taxable values are whole");
        assert_figures_whole(&texts, size);

        let mut open = gstr1();
        open.show_vouchers(true);
        let mut shell = Shell::new(Box::new(open));
        // Tall enough for the voucher table under the sections: only the width matters here.
        let tall = (size.0, 2000.0);
        let texts = settled(&ctx, &mut shell, tall, "the vouchers", |_| true);
        assert_shown(&texts, tall, REASON);
    }
}

// ---- the reports ----------------------------------------------------------------------------------

const PERIOD: (Date, Date) = (date!(2026 - 04 - 01), date!(2026 - 11 - 21));

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(PERIOD.0, PERIOD.1).unwrap(),
        as_of: PERIOD.1,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

/// The sample; with `altered`, one of its vouchers has a new narration, which the edit log writes
/// under its line in the columns Field, Before and After.
fn logged(path: &Path, altered: bool) -> Api {
    let mut api = sample(path);
    if altered {
        api.set_clock(Clock::Fixed(datetime!(2026-11-20 09:05 UTC)));
        let books = api.books().unwrap().value().unwrap();
        let mut voucher = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some("RC/0219"))
            .unwrap()
            .clone();
        voucher.narration = "Received by NEFT, in full settlement of the November bills".into();
        let made = api.execute(Command::AlterVoucher(voucher)).unwrap();
        assert!(matches!(made, Outcome::Value(_)), "{made:?}");
    }
    api
}

/// The number, date and time of each event the edit log lists, as the app writes them.
fn events(api: &Api) -> Vec<[String; 3]> {
    let kind = ReportKind::Audit(AuditReportKind::EditLog);
    let Outcome::Value(log) = api.report(&params(kind)).unwrap() else {
        panic!("the edit log is read")
    };
    log.rows
        .iter()
        .filter(|row| row.depth == 0)
        .map(|row| match row.cells.as_slice() {
            [Cell::Text(seq), Cell::Date(day), Cell::Text(time), ..] => {
                [seq.clone(), format::date(*day), time.clone()]
            }
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_edit_log_shows_each_events_number_date_and_time_whole() {
    let dir = tempfile::tempdir().unwrap();
    for altered in [false, true] {
        for code in ["en", "hi"] {
            let api = logged(
                &dir.path().join(format!("{altered}{code}.ledgerly")),
                altered,
            );
            let ctx = Context::default();
            let source = ReportSource::worker(params(ReportKind::Audit(AuditReportKind::EditLog)));
            let screen = ReportViewScreen::worker(source).unwrap();
            let tr = Catalog::builtin().unwrap().tr(code);
            i18n::set_current(&tr);
            let events = events(&api);
            assert!(events.len() > 20, "the sample's log has events");
            let mut shell = shell_over(&ctx, api, Box::new(screen));
            shell.set_language(code);
            let user = tr.lit("User");
            for size in WINDOWS {
                let what = format!("altered {altered} {code} {size:?}");
                let texts = settled(&ctx, &mut shell, size, &what, |texts| {
                    texts.iter().any(|p| p.text == events[0][1])
                });
                let right = texts.iter().find(|p| p.text == user).unwrap().rect.min.x;
                for wanted in ["Seq", "Date", "Time"] {
                    let wanted = tr.lit(wanted);
                    assert!(
                        texts.iter().any(|p| p.text == wanted && p.whole()),
                        "{what}: the heading {wanted}"
                    );
                }
                let mut seen = 0;
                for event in &events {
                    // The line of this event: what is drawn beside its number.
                    let Some(number) = texts.iter().find(|p| {
                        p.text == event[0] && p.rect.max.x < right && p.rect.min.y > 200.0
                    }) else {
                        continue;
                    };
                    seen += 1;
                    let beside: Vec<&Painted> = texts
                        .iter()
                        .filter(|p| (p.rect.center().y - number.rect.center().y).abs() < 4.0)
                        .collect();
                    for wanted in event {
                        assert!(
                            beside.iter().any(|p| p.text == *wanted && p.whole()),
                            "{what}: {wanted} of event {} is whole",
                            event[0]
                        );
                    }
                }
                assert!(seen > 3, "{what}: {seen} lines are drawn");
                let past: Vec<&str> = texts
                    .iter()
                    .filter(|p| p.rect.max.x > size.0 + 0.5)
                    .map(|p| p.text.as_str())
                    .collect();
                assert_eq!(past, Vec::<&str>::new(), "{what}: past the right edge");
            }
        }
    }
}

/// Whether `text` is a voucher's number as the sample writes them, "SI/0412".
fn is_number(text: &str) -> bool {
    text.split_once('/').is_some_and(|(series, number)| {
        series.chars().all(|c| c.is_ascii_uppercase())
            && number.len() == 4
            && number.chars().all(|c| c.is_ascii_digit())
    })
}

#[test]
fn every_report_of_the_shared_table_shows_its_dates_numbers_and_figures_whole() {
    // Found cut at 1024 when this was written: the dates of the registers and of the outstanding
    // bills in Hindi, and the numbers of a ledger's vouchers at every width.
    let dir = tempfile::tempdir().unwrap();
    let mut dates = BTreeSet::new();
    let mut day = PERIOD.0;
    while day.year() < 2028 {
        for code in ["en", "hi"] {
            i18n::set_current(&Catalog::builtin().unwrap().tr(code));
            dates.insert(format::date(day));
        }
        day = day.next_day().unwrap();
    }
    for code in ["en", "hi"] {
        i18n::set_current(&Catalog::builtin().unwrap().tr(code));
        let worker = ApiWorker::spawn(logged(&dir.path().join(code), true)).unwrap();
        let mut cut = Vec::new();
        for kind in kinds() {
            let source = ReportSource::worker(params(kind.clone()));
            let mut screen = ReportViewScreen::worker(source).unwrap();
            let start = Instant::now();
            while screen.is_loading() {
                screen.tick(Some(&worker));
                assert!(start.elapsed() < Duration::from_secs(30), "{kind:?}");
                std::thread::sleep(Duration::from_millis(2));
            }
            let ctx = Context::default();
            let mut shell = Shell::new(Box::new(screen));
            shell.set_language(code);
            for size in [WINDOWS[0], WINDOWS[1]] {
                for text in settled(&ctx, &mut shell, size, "the report", |_| true) {
                    let told = dates.contains(&text.text)
                        || is_number(&text.text)
                        || ["Payment", "Receipt"].contains(&text.text.as_str())
                        || is_figure(&text.text)
                        || text.text == "\u{2026}";
                    let hidden = told && (text.text == "\u{2026}" || !text.whole());
                    if hidden || text.rect.max.x > size.0 + 0.5 {
                        cut.push(format!(
                            "{code} {} {kind:?}: {} at {:?} in {:?}",
                            size.0, text.text, text.rect, text.shown
                        ));
                    }
                }
            }
        }
        assert_eq!(cut, Vec::<String>::new());
    }
}

#[test]
fn the_msme_dues_name_the_supplier_and_scroll_to_the_overdue_sum() {
    // derived: nine columns of 90 points are 810, more than the 766 a 1024 window leaves the page,
    // so the table scrolls sideways there; the last column is reached by the wheel.
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let source = ReportSource::worker(params(ReportKind::Analysis(AnalysisKind::MsmeDues)));
    let screen = ReportViewScreen::worker(source).unwrap();
    let api = sample(&dir.path().join("dues.ledgerly"));
    let mut shell = shell_over(&ctx, api, Box::new(screen));
    let size = WINDOWS[0];
    let shown =
        |texts: &[Painted], wanted: &str| texts.iter().any(|p| p.text == wanted && p.whole());
    let texts = settled(&ctx, &mut shell, size, "the dues", |texts| {
        texts.iter().any(|p| p.text == "Unpaid")
    });
    assert_shown(&texts, size, "Particulars");
    let at = texts.iter().find(|p| p.text == "Particulars").unwrap().rect;
    for _ in 0..30 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1))),
            events: vec![
                egui::Event::PointerMoved(at.center()),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(-60.0, 0.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..RawInput::default()
        };
        ctx.run_ui(input, |ui| shell.show(ui))
            .drop_without_applying_deltas();
        if shown(&frame(&ctx, &mut shell, size), "Overdue") {
            return;
        }
    }
    panic!("the overdue column is not reached");
}

/// One frame with `events`.
fn send(ctx: &Context, shell: &mut Shell, size: (f32, f32), events: Vec<egui::Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1))),
        events,
        ..RawInput::default()
    };
    ctx.run_ui(input, |ui| shell.show(ui))
        .drop_without_applying_deltas();
}

/// The vouchers of the ledger named `name` in a shell on a new sample, in the language `code`.
fn ledger_shell(ctx: &Context, path: &Path, name: &str, code: &str) -> Shell {
    let api = sample(path);
    let books = api.books().unwrap().value().unwrap();
    let ledger = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap();
    let source = ReportSource::worker(params(ReportKind::LedgerVouchers(ledger.id)));
    let screen = ReportViewScreen::worker(source).unwrap();
    let mut shell = shell_over(ctx, api, Box::new(screen));
    shell.set_language(code);
    shell
}

const FULL_HD: (f32, f32) = (1920.0, 1080.0);

#[test]
fn a_ledgers_card_goes_under_its_vouchers_until_the_names_have_room() {
    // derived: the page is the window less 208 and 2 x 24, and the mock's `.g-main` grid gives the
    // table 1.55 / 2.55 of it less a gap of 12: 615 at 1280, 667 at 1366, 1,004 at 1920. The
    // table asks for 104 + 78 + 76 + 288 + 150 = 696 (more in Hindi, whose dates are longer), so the
    // card is under it at the first two and beside it at the last. Both bills of the customer are
    // in the sample, open: SI/0372 of 15 Sep 2026 and SI/0412 of 14 Nov 2026.
    let dir = tempfile::tempdir().unwrap();
    for code in ["en", "hi"] {
        let tr = Catalog::builtin().unwrap().tr(code);
        i18n::set_current(&tr);
        let days = [date!(2026 - 09 - 15), date!(2026 - 11 - 14)].map(format::date);
        let ctx = Context::default();
        let path = dir.path().join(format!("card{code}.ledgerly"));
        let mut shell = ledger_shell(&ctx, &path, "Shree Ganesh Traders", code);
        let open_bills = tr.t("masters.bills.heading");
        for (size, beside) in [(WINDOWS[1], false), (WINDOWS[2], false), (FULL_HD, true)] {
            let what = format!("{code} {size:?}");
            let texts = settled(&ctx, &mut shell, size, &what, |texts| {
                texts.iter().filter(|p| p.text == "SI/0412").count() == 2
                    && texts.iter().any(|p| p.text == open_bills)
            });
            let card = texts.iter().find(|p| p.text == open_bills).unwrap().rect;
            let balance = texts
                .iter()
                .find(|p| p.text == tr.lit("Balance"))
                .unwrap()
                .rect;
            assert_eq!(
                card.min.x > balance.max.x,
                beside,
                "{what}: beside the table"
            );
            // In the table and in the card.
            for wanted in ["SI/0372", "SI/0412", days[0].as_str(), days[1].as_str()] {
                let whole = texts.iter().filter(|p| p.text == wanted && p.whole());
                assert_eq!(whole.count(), 2, "{what}: {wanted} is whole twice");
            }
            assert_figures_whole(&texts, size);
        }
    }
}

#[test]
fn a_long_ledger_shows_its_names_and_its_card_is_reached_by_keys_and_wheel() {
    // The bank of the sample has more vouchers than a window shows, among them
    // payments to suppliers and receipts from customers.
    let dir = tempfile::tempdir().unwrap();
    for code in ["en", "hi"] {
        let tr = Catalog::builtin().unwrap().tr(code);
        for (n, size) in [WINDOWS[1], WINDOWS[2]].into_iter().enumerate() {
            for by_wheel in [true, false] {
                let what = format!("{code} {size:?} by wheel {by_wheel}");
                let ctx = Context::default();
                let path = dir.path().join(format!("long{code}{n}{by_wheel}.ledgerly"));
                let mut shell = ledger_shell(&ctx, &path, "Saptagiri Commercial Bank A/c", code);
                i18n::set_current(&tr);
                let date = tr.lit("Date");
                let texts = settled(&ctx, &mut shell, size, &what, |texts| {
                    texts.iter().any(|p| p.text == date) && texts.iter().any(|p| is_number(&p.text))
                });
                let rows = texts
                    .iter()
                    .filter(|p| is_number(&p.text) && p.whole() && p.shown.contains_rect(p.rect))
                    .count();
                assert!(rows >= 8, "{what}: {rows} vouchers are shown");
                let parties = [
                    "Kaveri Packaging Pvt Ltd",
                    "Rupa Polymers",
                    "Vardhaman Logistics",
                    "Shree Ganesh Traders",
                    "Lakshmi Farm Supplies",
                    "Patil Hardware Stores",
                    "Mehta Agro Industries",
                    "Kisan Seva Kendra",
                ];
                let names: Vec<&Painted> = texts
                    .iter()
                    .filter(|p| parties.contains(&p.text.as_str()))
                    .collect();
                assert!(!names.is_empty(), "{what}: a party is named");
                assert!(names.iter().all(|p| p.whole()), "{what}: names are whole");
                // The receipts of 30 September and of the months before it are on the first page.
                for day in [
                    date!(2026 - 04 - 30),
                    date!(2026 - 08 - 31),
                    date!(2026 - 09 - 30),
                ] {
                    assert_shown(&texts, size, &format::date(day));
                }
                let at = texts.iter().find(|p| p.text == date).unwrap().rect.center();
                let credit = tr.t("masters.field.credit_days");
                let mut found = false;
                for _ in 0..200 {
                    if by_wheel {
                        let turned = egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: vec2(0.0, -60.0),
                            source: egui::MouseWheelSource::Unknown,
                            phase: egui::TouchPhase::Move,
                            modifiers: egui::Modifiers::NONE,
                        };
                        let moved = egui::Event::PointerMoved(at + vec2(0.0, 80.0));
                        send(&ctx, &mut shell, size, vec![moved, turned]);
                    } else {
                        let tab = |pressed| egui::Event::Key {
                            key: egui::Key::Tab,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        };
                        send(&ctx, &mut shell, size, vec![tab(true)]);
                        send(&ctx, &mut shell, size, vec![tab(false)]);
                    }
                    let texts = frame(&ctx, &mut shell, size);
                    if texts
                        .iter()
                        .any(|p| p.text == credit && p.shown.contains_rect(p.rect))
                    {
                        found = true;
                        break;
                    }
                }
                assert!(found, "{what}: the card is reached");
            }
        }
    }
}

/// The reports drawn by the table the edit log is drawn by; the MSME dues have a test of their own.
fn kinds() -> Vec<ReportKind> {
    vec![
        ReportKind::TrialBalance,
        ReportKind::ProfitAndLoss,
        ReportKind::LedgerVouchers(ledgerly_core::LedgerId(1)),
        ReportKind::Register(BaseVoucherKind::Sales),
        ReportKind::Register(BaseVoucherKind::Purchase),
        ReportKind::Outstanding { receivable: true },
        ReportKind::Outstanding { receivable: false },
        ReportKind::StockSummary,
        ReportKind::GodownSummary,
        ReportKind::BatchSummary,
        ReportKind::CostCategorySummary,
        ReportKind::ChequeRegister,
        ReportKind::Analysis(AnalysisKind::RatioAnalysis),
        ReportKind::Analysis(AnalysisKind::CashFlow),
        ReportKind::Analysis(AnalysisKind::CashFlowSummary),
        ReportKind::Analysis(AnalysisKind::FundsFlow),
        ReportKind::Analysis(AnalysisKind::FundsFlowSummary),
        ReportKind::Analysis(AnalysisKind::MsmeYearEnd),
        ReportKind::Analysis(AnalysisKind::CreditLimits),
        ReportKind::Forex(ForexReport::Unadjusted),
        ReportKind::Forex(ForexReport::Outstanding { receivable: true }),
        ReportKind::Audit(AuditReportKind::EditLog),
        ReportKind::Audit(AuditReportKind::EditsAfterLock),
    ]
}

// ---- home -----------------------------------------------------------------------------------------

#[test]
fn the_sales_chart_heading_and_its_caption_do_not_overlap() {
    let heading = "Sales by month, before GST";
    let dir = tempfile::tempdir().unwrap();
    for (n, size) in WINDOWS.into_iter().enumerate() {
        let api = sample(&dir.path().join(format!("home{n}.ledgerly")));
        let ctx = Context::default();
        // The gateway asks for the figures when it shows Home; here Home stands alone.
        let mut home = HomeScreen::new(HomeData::default());
        home.request_refresh(date!(2026 - 11 - 21));
        let mut shell = shell_over(&ctx, api, Box::new(home));
        // The caption begins as `home.chart.source` and `home.chart.caption_open` do.
        let tr = Tr::default();
        let start = tr.t("home.chart.source");
        let texts = settled(&ctx, &mut shell, size, "the sales chart", |texts| {
            texts.iter().any(|p| p.text.starts_with(&start))
        });
        let title = texts.iter().find(|p| p.text == heading).unwrap();
        assert!(title.whole(), "{size:?}: the heading is whole");
        for other in texts.iter().filter(|p| p.text != heading) {
            let shared = title.rect.intersect(other.rect);
            assert!(
                shared.width() <= 0.5 || shared.height() <= 0.5,
                "{size:?}: {:?} covers the heading",
                other.text
            );
        }
    }
}

// ---- the breadcrumbs ------------------------------------------------------------------------------

/// A screen with a long name and one figure at the right edge of its page.
struct Named(String);

impl Screen for Named {
    fn title(&self, _tr: &Tr) -> String {
        self.0.clone()
    }
    fn ui(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            ui.label("1,53,500.00");
        });
        ScreenAction::Stay
    }
}

#[test]
fn a_long_trail_does_not_push_the_figures_off_the_page() {
    for size in WINDOWS {
        let ctx = Context::default();
        let mut shell = Shell::new(Box::new(Named("Home".to_owned())));
        let stack = shell.tabs_mut().active_stack_mut().unwrap();
        for level in 1..=8 {
            stack.push(Box::new(Named(format!(
                "Shree Venkateshwara Agricultural Implements, level {level}"
            ))));
        }
        let texts = settled(&ctx, &mut shell, size, "the page", |_| true);
        assert_shown(&texts, size, "1,53,500.00");
        assert_shown(&texts, size, "Home");
        assert_shown(&texts, size, "\u{2026}");
        assert_shown(
            &texts,
            size,
            "Shree Venkateshwara Agricultural Implements, level 8",
        );
    }
}

// ---- what counts as a figure ----------------------------------------------------------------------

#[test]
fn figures_are_told_from_words() {
    // derived: every form an amount, a quantity or a rate is written in, and words that hold digits.
    for figure in [
        "1,53,500.00",
        "\u{20B9}5,67,640.00",
        "3,000.00 Cr",
        "18%",
        "(120.00)",
        "-5",
    ] {
        assert!(is_figure(figure), "{figure}");
    }
    for words in ["12 HSN summary", "", "Dr", "SI/0412", "14 Nov 2026", "--"] {
        assert!(!is_figure(words), "{words}");
    }
}
