//! Round s110: the e-Invoice card keeps the distance typed in Part B with the e-way bill, and the
//! extension form opens with it; the voucher view names the side of a stock journal line.
//!
//! provenance: derived. The distance typed (142 km) is what the card must show and offer; the
//! rule is <https://help.tallysolutions.com/ewb-extension-distance-error/> (read 2026-12-21). The
//! sides' names are the stock journal page's, "Source (Consumption)" and "Destination
//! (Production)" (<https://help.tallysolutions.com/stock-journal/>, read 2026-11-29).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::report_view::edoc_form::EDocForm;
use ledgerly_app::screens::report_view::{VoucherViewScreen, item_label, voucher_view};
use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, GodownId, Outcome, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Godown};
use s23_fixture::{KA_BUYER, company_file, note_of, save_note};
use time::OffsetDateTime;
use time::macros::date;

fn books_of(worker: &ApiWorker) -> ledgerly_model::Books {
    let mut ticket = worker.run(|api: &mut Api| match api.books() {
        Ok(Outcome::Value(b)) => Some(b.clone()),
        Ok(Outcome::Unsupported(_)) | Err(_) => None,
    });
    let start = Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(books) = ticket.poll() {
            return books.unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no books");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn press(key: Key, modifiers: Modifiers) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..egui::RawInput::default()
    }
}

/// SI/0001 in a company the worker holds, after `prepare` ran on the API, and a screen showing it.
fn opened_with(
    prepare: impl FnOnce(&mut Api, VoucherId),
) -> (tempfile::TempDir, VoucherViewScreen, AppCtx, egui::Context) {
    opened_in(egui::Context::default(), prepare)
}

/// As [`opened_with`], drawn in `ctx`.
fn opened_in(
    ctx: egui::Context,
    prepare: impl FnOnce(&mut Api, VoucherId),
) -> (tempfile::TempDir, VoucherViewScreen, AppCtx, egui::Context) {
    let (dir, mut api) = company_file();
    let id = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    prepare(&mut api, id);
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let app = AppCtx {
        books: Some(books),
        api: Some(worker),
        ..AppCtx::default()
    };
    let mut app = app;
    let mut view = VoucherViewScreen::new(id);
    frames_until(&mut view, &mut app, &ctx, None, "card read", |v| {
        v.edoc_view().is_some()
    });
    (dir, view, app, ctx)
}

/// Runs frames, the first with `input`, until `done`; returns the last frame's action.
fn frames_until(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&VoucherViewScreen) -> bool,
) -> ScreenAction {
    let start = Instant::now();
    loop {
        let mut action = ScreenAction::Stay;
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            action = view.ui(ui, app);
        });
        o.drop_without_applying_deltas();
        if done(view) {
            return action;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}; note {:?}, card {:?}, form {:?}",
            view.edoc_note(),
            view.edoc_view(),
            view.edoc_form()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn frame(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    input: egui::RawInput,
) -> ScreenAction {
    frames_until(view, app, ctx, Some(input), "one frame", |_| true)
}

/// The portal's answer in a file: 12 digits, generated 5 Oct 2026.
const ANSWER: &str = r#"{"ewayBillNo":191008688443,"ewayBillDate":"05/10/2026 03:20:00 PM","validUpto":"06/10/2026 11:59:00 PM"}"#;
const DISTANCE: &str = "Distance on the e-way bill (km)";

fn has_row(view: &VoucherViewScreen, name: &str, value: &str) -> bool {
    view.edoc_view()
        .is_some_and(|c| c.rows.iter().any(|r| r.0 == name && r.1 == value))
}

/// The distance the extension form opens with.
fn offered(view: &mut VoucherViewScreen, app: &mut AppCtx, ctx: &egui::Context) -> String {
    frame(view, app, ctx, press(Key::V, Modifiers::ALT));
    match view.edoc_form() {
        Some(EDocForm::ExtendEwb(f)) => f.original_km.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_part_b_distance_is_kept_with_the_bill_and_offered_to_the_extension() {
    let (dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    let out = dir.path().join("ewb-SI-0001.json");
    view.set_edoc_save_picker(Box::new(move |_| Some(out.clone())));
    frame(&mut view, &mut app, &ctx, press(Key::B, Modifiers::ALT));
    match view.edoc_form_mut() {
        Some(EDocForm::PartB(f)) => {
            f.distance = "142".to_owned();
            f.vehicle_no = "KA01AB1234".to_owned();
        }
        other => panic!("{other:?}"),
    }
    let save = press(Key::E, Modifiers::COMMAND);
    frames_until(&mut view, &mut app, &ctx, Some(save), "saved", |v| {
        v.edoc_note().is_some()
    });
    let esc = press(Key::Escape, Modifiers::NONE);
    frame(&mut view, &mut app, &ctx, esc);
    let answer = dir.path().join("answer.json");
    std::fs::write(&answer, ANSWER).unwrap();
    view.set_response_picker(Box::new(move || Some(answer.clone())));
    let record = press(Key::W, Modifiers::ALT);
    frames_until(&mut view, &mut app, &ctx, Some(record), "recorded", |v| {
        has_row(v, DISTANCE, "142")
    });
    assert_eq!(offered(&mut view, &mut app, &ctx), "142");
}

#[test]
fn a_bill_recorded_without_a_distance_says_none() {
    let (dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    let answer = dir.path().join("answer.json");
    std::fs::write(&answer, ANSWER).unwrap();
    view.set_response_picker(Box::new(move || Some(answer.clone())));
    let record = press(Key::W, Modifiers::ALT);
    frames_until(&mut view, &mut app, &ctx, Some(record), "recorded", |v| {
        has_row(v, "e-Way Bill No.", "191008688443")
    });
    let rows = &view.edoc_view().unwrap().rows;
    assert!(rows.iter().all(|r| r.0 != DISTANCE), "{rows:?}");
    assert_eq!(offered(&mut view, &mut app, &ctx), "");
}

fn journal_row(books: &Books, godown: &str) -> JournalRow {
    let masters = &books.masters;
    let item = masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap();
    let godown = masters.godowns.values().find(|g| g.name == godown).unwrap();
    JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(godown.id),
        godown_text: godown.name.clone(),
        qty_text: "4".to_owned(),
        rate_text: "1080".to_owned(),
        ..JournalRow::default()
    }
}

/// The sample company with a second godown, and the 4 hand sprayers moved to it.
fn transferred() -> Books {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s110_sides.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let next = {
        let godowns = &api.books().unwrap().value().unwrap().masters.godowns;
        godowns.keys().map(|g| g.0).max().unwrap() + 1
    };
    api.execute(Command::CreateGodown(Godown {
        id: GodownId(next),
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    }))
    .unwrap();
    let books = api.books().unwrap().value().unwrap();
    let fy = FinancialYear::april(2026).unwrap();
    let mut screen = match StockJournalScreen::open(&books, fy, date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    screen.draft.source[0] = journal_row(&books, "Main Location");
    screen.draft.destination[0] = journal_row(&books, "Store Room");
    screen.draft.keep_tails();
    let voucher = screen.draft.build(&books.masters, fy).unwrap();
    let posted = api.execute(Command::PostVoucher(voucher)).unwrap();
    assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
    api.books().unwrap().value().unwrap()
}

// A transfer has the same item, quantity and amount on both lines: only the side tells which one
// leaves the godown.
#[test]
fn the_voucher_view_names_the_side_of_each_stock_journal_line() {
    let books = transferred();
    let sided = |v: &&ledgerly_model::Voucher| {
        !v.inventory_lines.is_empty() && v.inventory_lines.iter().all(|l| l.refs.side.is_some())
    };
    let journal = books.vouchers.values().find(sided).unwrap().id;
    let labels: Vec<String> = voucher_view(&books, journal)
        .unwrap()
        .items
        .iter()
        .map(item_label)
        .collect();
    assert_eq!(labels.len(), 2, "{labels:?}");
    assert!(labels[0].starts_with("Hand sprayer"), "{labels:?}");
    assert!(labels[0].ends_with(" · Source (Consumption)"), "{labels:?}");
    assert!(
        labels[1].ends_with(" · Destination (Production)"),
        "{labels:?}"
    );

    // A sale's item line has no side: its name stands alone.
    let unsided = |v: &&ledgerly_model::Voucher| {
        !v.inventory_lines.is_empty() && v.inventory_lines.iter().all(|l| l.refs.side.is_none())
    };
    let sale = books.vouchers.values().find(unsided).unwrap().id;
    let view = voucher_view(&books, sale).unwrap();
    assert_eq!(item_label(&view.items[0]), view.items[0].name);
}
