//! Round s111: the voucher date and the narration on the process tab.
//!
//! provenance: derived, by hand. The payroll sample's process opens on the Office for November
//! 2026, whose voucher is dated 30-11-2026 (`s26_payroll_cp7.rs`). A salary credited on 5
//! December is dated so: it is the date of deduction the tax statements report (Form 138 DD
//! field 27). "Enter the Narration, if any"
//! (<https://help.tallysolutions.com/salary-process-tally/>, read 2026-12-25).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_app::screens::payroll::{PayrollFeed, PayrollScreen, PayrollTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Date, Outcome};
use time::OffsetDateTime;
use time::macros::date;

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs frames until the screen is settled, `events` going in one of them.
fn settle(screen: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) {
    let ctx = egui::Context::default();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _action = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The process tab of the payroll sample.
fn on_process(name: &str) -> (PayrollScreen, AppCtx) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api =
        ledgerly_sample::payroll::create_payroll(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH))
            .unwrap();
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::Num4, Modifiers::NONE)]);
    assert_eq!(s.tab(), PayrollTab::Process);
    (s, app)
}

/// The date and narration of the voucher on show.
fn on_show(s: &PayrollScreen) -> (Date, String) {
    match s.feed() {
        PayrollFeed::Ready(d) => match &d.draft {
            Some(Outcome::Value(draft)) => {
                (draft.voucher.date, draft.voucher.narration.to_string())
            }
            other => panic!("no voucher on show: {other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_voucher_takes_the_date_and_narration_typed_and_is_posted_with_them() {
    let (mut s, mut app) = on_process("s111_process_date.ledgerly");
    assert_eq!(s.process_dates_mut().voucher, "30-11-2026");
    let (on, usual) = on_show(&s);
    assert_eq!(on, date!(2026 - 11 - 30));
    s.process_dates_mut().voucher = "05-12-2026".to_owned();
    s.fill_process_dates();
    settle(&mut s, &mut app, &[key(Key::ArrowUp, Modifiers::NONE)]);
    // A blank narration keeps the engine's.
    assert_eq!(on_show(&s), (date!(2026 - 12 - 05), usual));
    s.process_dates_mut().narration = "November salary, paid late".to_owned();
    s.fill_process_dates();
    settle(&mut s, &mut app, &[key(Key::ArrowUp, Modifiers::NONE)]);
    assert_eq!(
        on_show(&s),
        (
            date!(2026 - 12 - 05),
            "November salary, paid late".to_owned()
        )
    );
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let notice = s.notice().unwrap_or_default().to_owned();
    assert!(notice.starts_with("Voucher "), "{notice}");
}

#[test]
fn another_month_dates_the_voucher_its_last_day_again() {
    let (mut s, mut app) = on_process("s111_process_month.ledgerly");
    s.process_dates_mut().from = "01-12-2026".to_owned();
    s.process_dates_mut().to = "31-12-2026".to_owned();
    s.fill_process_dates();
    settle(&mut s, &mut app, &[key(Key::ArrowUp, Modifiers::NONE)]);
    assert_eq!(s.process_dates_mut().voucher, "31-12-2026");
    assert_eq!(s.selection().unwrap().process_date, None);
}

#[test]
fn a_date_typed_but_not_filled_is_not_posted_unseen() {
    let (mut s, mut app) = on_process("s111_process_unseen.ledgerly");
    s.process_dates_mut().voucher = "05-12-2026".to_owned();
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let notice = s.notice().unwrap_or_default().to_owned();
    assert!(notice.starts_with("Not posted: "), "{notice}");
    // The voucher now shows the date typed, to be checked and posted.
    assert_eq!(on_show(&s).0, date!(2026 - 12 - 05));
}
