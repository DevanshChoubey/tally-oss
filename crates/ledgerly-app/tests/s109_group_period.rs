//! Round s109: the period of a group's reports is changed with Alt+F2, as on the other reports.
//! The group is made of the sample company and an empty company of another name, both with books
//! beginning on 1 April 2026.
//!
//! provenance: derived. Every expected figure is the member's own report through the API for the
//! dates typed; none is copied from the group's output. The refusal sentences are worked from the
//! English words of `en.toml` (`s109.group.*`) with the names and dates filled in by hand.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Api, Cell, ColumnSpec, Detail, GroupCompany, GroupMember, Report, ReportFilter, ReportKind,
    ReportParams,
};
use ledgerly_app::screens::group_company::{GroupReportScreen, Shown};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::ui::format;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome, Period};
use ledgerly_model::Scenario;
use time::OffsetDateTime;
use time::macros::date;

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn frame(screen: &mut GroupReportScreen, ctx: &Context, events: Vec<Event>) {
    let mut app = AppCtx::default();
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _stay = screen.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
}

fn new_ctx() -> Context {
    let ctx = Context::default();
    theme::apply(&ctx, ThemeKind::Light);
    ctx
}

/// Frames until the report job has answered.
fn settled(screen: &mut GroupReportScreen, ctx: &Context) {
    let start = Instant::now();
    loop {
        frame(screen, ctx, Vec::new());
        if !screen.busy() && screen.shown().is_some() {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the report did not come"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The two member files in `dir`: the sample company and an empty one of another name.
fn members(dir: &Path) -> [PathBuf; 2] {
    let first = dir.join("first.ledgerly");
    let second = dir.join("second.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::create(&first, clock).unwrap());
    let own = ledgerly_api::peek_company(&first).unwrap();
    let other = ledgerly_model::Company {
        name: "Second Test Traders".to_owned(),
        ..own
    };
    drop(Api::create_company(&second, &other, clock).unwrap());
    [first, second]
}

/// The group file of `files` that starts on `from`, written in `dir`.
fn saved_group(dir: &Path, files: &[PathBuf; 2], from: time::Date) -> PathBuf {
    let named = |path: &PathBuf| GroupMember {
        name: ledgerly_api::peek_company(path).unwrap().name,
        path: path.clone(),
    };
    let group = GroupCompany {
        name: "Test Group".to_owned(),
        members: files.iter().map(named).collect(),
        from,
    };
    let file = dir.join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    group.save(&file).unwrap();
    file
}

fn trial_balance(period: Period) -> ReportParams {
    ReportParams {
        kind: ReportKind::TrialBalance,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn own_report(file: &Path, period: Period) -> Report {
    let api = Api::open(file).unwrap();
    match api.report(&trial_balance(period)).unwrap() {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("member refused: {}", u.reason),
    }
}

fn shown_text(cell: &Cell) -> String {
    match cell {
        Cell::Amount(amount) => format::balance(*amount),
        Cell::Empty => String::new(),
        Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Provisional { .. }
        | Cell::Unsupported(_) => panic!("a trial balance holds amounts and empty cells"),
    }
}

/// Alt+F2, the dates typed, Enter; then waits for the answer.
fn change_period(screen: &mut GroupReportScreen, ctx: &Context, from: &str, to: &str) {
    frame(screen, ctx, vec![press(Key::F2, Modifiers::ALT)]);
    assert!(screen.period_editor_open(), "Alt+F2 opens the period field");
    screen.set_period_text(from, to);
    frame(screen, ctx, vec![press(Key::Enter, Modifiers::NONE)]);
}

fn refusal_of(screen: &GroupReportScreen) -> String {
    match screen.shown() {
        Some(Shown::Refused(_)) => screen.refusal_words().unwrap(),
        Some(Shown::Table { .. }) | None => panic!("a report is shown for dates that are refused"),
    }
}

#[test]
fn alt_f2_changes_the_period_and_each_member_gives_its_own_report_for_it() {
    // derived: with Member Companies, each member's two columns are that member's own Trial
    // Balance as at 30 June 2026 for the period 1 April to 30 June 2026, cell for cell (a row the
    // member lacks shows nothing); the group's own columns are not compared here.
    let data = tempfile::tempdir().unwrap();
    let files = members(data.path());
    let file = saved_group(data.path(), &files, date!(2026 - 04 - 01));
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    frame(&mut screen, &ctx, vec![press(Key::N, Modifiers::ALT)]);
    frame(
        &mut screen,
        &ctx,
        vec![press(Key::ArrowDown, Modifiers::NONE)],
    );
    frame(&mut screen, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    settled(&mut screen, &ctx);
    change_period(&mut screen, &ctx, "01-04-2026", "30-06-2026");
    assert!(!screen.period_editor_open(), "Enter applies the dates");
    settled(&mut screen, &ctx);
    let asked = Period::new(date!(2026 - 04 - 01), date!(2026 - 06 - 30)).unwrap();
    assert_eq!(
        screen.period(),
        Some((asked.from(), asked.to())),
        "the report is for the dates typed"
    );
    let Some(Shown::Table { period, rows, .. }) = screen.shown() else {
        panic!("a report is shown");
    };
    assert_eq!((period.0, period.1), (asked.from(), asked.to()));
    for (index, path) in files.iter().enumerate() {
        let own = own_report(path, asked);
        for row in rows {
            let label = row[0].trim_start();
            let expected: Vec<String> = own.rows.iter().find(|r| r.label == label).map_or_else(
                || vec![String::new(); 2],
                |r| r.cells.iter().map(shown_text).collect(),
            );
            assert_eq!(
                row[1 + index * 2..3 + index * 2],
                expected[..],
                "{label} for member {index}"
            );
        }
    }
}

#[test]
fn a_period_before_the_group_starts_is_refused_naming_the_group() {
    // derived: the group starts on 1 April 2026, so 1 January to 31 March 2026 is before it; the
    // sentence is s109.group.before_start with the group's name and the day it starts.
    let data = tempfile::tempdir().unwrap();
    let files = members(data.path());
    let file = saved_group(data.path(), &files, date!(2026 - 04 - 01));
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    change_period(&mut screen, &ctx, "01-01-2026", "31-03-2026");
    settled(&mut screen, &ctx);
    assert_eq!(
        refusal_of(&screen),
        "Test Group starts on 1 Apr 2026. Choose dates from then."
    );
    assert_eq!(
        screen.period(),
        Some((date!(2026 - 01 - 01), date!(2026 - 03 - 31))),
        "the dates typed stay on screen with the refusal"
    );
}

#[test]
fn a_period_before_a_members_books_is_refused_naming_the_member() {
    // derived: the group file says it starts on 1 March 2026, but both members' books begin on
    // 1 April 2026, so the Trial Balance as at 31 March 2026 passes the group's own check and the
    // first member, the sample company, is named with the day its books begin and the day asked.
    let data = tempfile::tempdir().unwrap();
    let files = members(data.path());
    let file = saved_group(data.path(), &files, date!(2026 - 03 - 01));
    let first = ledgerly_api::peek_company(&files[0]).unwrap().name;
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    change_period(&mut screen, &ctx, "01-03-2026", "31-03-2026");
    settled(&mut screen, &ctx);
    assert_eq!(
        refusal_of(&screen),
        format!(
            "{first}: its books begin on 1 Apr 2026, after 31 Mar 2026. Choose dates from then."
        )
    );
}

#[test]
fn dates_that_are_not_a_period_stay_in_the_field_and_esc_keeps_the_period() {
    // derived: 31-13-2026 is not a date, and a start after the end is not a period; each leaves
    // the field open with its words, nothing is added up again, and Esc closes the field.
    let data = tempfile::tempdir().unwrap();
    let files = members(data.path());
    let file = saved_group(data.path(), &files, date!(2026 - 04 - 01));
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    let before = screen.period();
    assert!(before.is_some(), "the first financial year is on screen");
    change_period(&mut screen, &ctx, "31-13-2026", "30-06-2026");
    assert!(screen.period_editor_open());
    assert_eq!(screen.period_error(), Some("Type each date as DD-MM-YYYY."));
    screen.set_period_text("30-06-2026", "01-04-2026");
    frame(&mut screen, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(
        screen.period_error(),
        Some("The start date is after the end date.")
    );
    assert!(!screen.busy(), "no report is asked for");
    frame(&mut screen, &ctx, vec![press(Key::Escape, Modifiers::NONE)]);
    assert!(!screen.period_editor_open());
    assert_eq!(screen.period(), before);
}

#[test]
fn tab_goes_from_one_date_to_the_other_and_back() {
    // derived: the field opens on From; Tab goes to To, where 30-06-2026 is typed, and a second Tab
    // back to From, where 01-05-2026 is typed. Both fields start empty, so Enter gives the period 1
    // May to 30 June 2026 only if each date went into its own field.
    let data = tempfile::tempdir().unwrap();
    let files = members(data.path());
    let file = saved_group(data.path(), &files, date!(2026 - 04 - 01));
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    let tab = || vec![press(Key::Tab, Modifiers::NONE)];
    let typed = |text: &str| vec![Event::Text(text.to_owned())];
    frame(&mut screen, &ctx, vec![press(Key::F2, Modifiers::ALT)]);
    screen.set_period_text("", "");
    frame(&mut screen, &ctx, Vec::new());
    frame(&mut screen, &ctx, tab());
    frame(&mut screen, &ctx, typed("30-06-2026"));
    frame(&mut screen, &ctx, tab());
    frame(&mut screen, &ctx, typed("01-05-2026"));
    frame(&mut screen, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(screen.period_error(), None);
    assert_eq!(
        screen.period(),
        Some((date!(2026 - 05 - 01), date!(2026 - 06 - 30))),
        "the first Tab went to To and the second back to From"
    );
}

#[test]
fn a_date_typed_replaces_the_one_the_field_was_filled_with() {
    // derived: the field opens on the period shown, 1 April 2026 to 31 March 2027. The date typed
    // in each field stands alone, not after the one already there ("01-04-202601-05-2026").
    // Seen failing before the selection was made once the field has the keyboard (round s110).
    let data = tempfile::tempdir().unwrap();
    let files = members(data.path());
    let file = saved_group(data.path(), &files, date!(2026 - 04 - 01));
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    let typed = |text: &str| vec![Event::Text(text.to_owned())];
    frame(&mut screen, &ctx, vec![press(Key::F2, Modifiers::ALT)]);
    frame(&mut screen, &ctx, Vec::new());
    frame(&mut screen, &ctx, typed("01-05-2026"));
    frame(&mut screen, &ctx, vec![press(Key::Tab, Modifiers::NONE)]);
    frame(&mut screen, &ctx, typed("30-06-2026"));
    frame(&mut screen, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    assert_eq!(screen.period_error(), None);
    assert_eq!(
        screen.period(),
        Some((date!(2026 - 05 - 01), date!(2026 - 06 - 30)))
    );
}
