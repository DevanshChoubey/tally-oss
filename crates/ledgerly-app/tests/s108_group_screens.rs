//! Round s108: group companies on the screens, driven by keys. A group is made in the form, opened
//! from the picker, shown as its Balance Sheet, and its Member Companies columns are checked
//! against each member's own report; a member that cannot be opened is named.
//!
//! Sources, read 2026-12-21: help.tallysolutions.com/tally-prime/tally-company/group-company-tally/
//! (a group company is two or more companies; Auto Column offers Member Companies on the Trial
//! Balance, Balance Sheet and Profit & Loss A/c). Every expected value below is derived by hand in
//! its test from the members' own reports; none is copied from the group's output.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Api, Cell, ColumnSpec, Detail, GROUP_BETWEEN_NOTE, GroupCompany, Report, ReportFilter,
    ReportKind, ReportParams,
};
use ledgerly_app::recent;
use ledgerly_app::screens::group_company::{GroupFormScreen, GroupReportScreen, Shown};
use ledgerly_app::screens::start::StartScreen;
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::ui::format;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear};
use ledgerly_model::Scenario;
use time::OffsetDateTime;

/// A key press with `modifiers`.
fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// One frame of `screen` with `events`, and what it asked for.
fn frame(screen: &mut dyn Screen, ctx: &Context, events: Vec<Event>) -> ScreenAction {
    let mut app = AppCtx::default();
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        action = screen.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    action
}

fn new_ctx() -> Context {
    let ctx = Context::default();
    theme::apply(&ctx, ThemeKind::Light);
    ctx
}

/// Frames until the picker has read its lists.
fn listed(start: &mut StartScreen, ctx: &Context) {
    let begun = Instant::now();
    while start.busy() {
        let _ = frame(start, ctx, Vec::new());
        assert!(begun.elapsed() < Duration::from_secs(30), "nothing listed");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Frames until `screen` asks to be replaced: a job it started has answered.
fn replaced(screen: &mut dyn Screen, ctx: &Context, what: &str) -> Box<dyn Screen> {
    let begun = Instant::now();
    loop {
        match frame(screen, ctx, Vec::new()) {
            ScreenAction::Replace(next) => return next,
            ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
                assert!(begun.elapsed() < Duration::from_secs(30), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

/// The two member companies in `dir`: the sample company and an empty one of another name, both
/// with the same books beginning. Returns their files and the day the books begin.
fn members(dir: &Path) -> ([PathBuf; 2], time::Date) {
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
    ([first, second], own.books_begin)
}

fn typed(date: time::Date) -> String {
    format!(
        "{:02}-{:02}-{}",
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}

/// The group of the two members, written in `folder`.
fn saved_group(folder: &Path, files: &[PathBuf; 2], from: time::Date) -> (GroupCompany, PathBuf) {
    let group = GroupCompany::new("Test Group", files, from).unwrap();
    let file = folder.join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    group.save(&file).unwrap();
    (group, file)
}

fn params(kind: ReportKind, from: time::Date) -> ReportParams {
    let period = FinancialYear::containing(from).unwrap().period().unwrap();
    ReportParams {
        kind,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn own_report(file: &Path, kind: ReportKind, from: time::Date) -> Report {
    let api = Api::open(file).unwrap();
    match api.report(&params(kind, from)).unwrap() {
        ledgerly_core::Outcome::Value(report) => report,
        ledgerly_core::Outcome::Unsupported(u) => panic!("member refused: {}", u.reason),
    }
}

/// The text a report screen shows for `cell`, for the cells a member's own trial balance has.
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

/// The table on screen once the report is in: heads, rows, totals and notes.
fn table(screen: &GroupReportScreen) -> (Vec<String>, Vec<Vec<String>>, Vec<String>, Vec<String>) {
    match screen.shown() {
        Some(Shown::Table {
            heads,
            rows,
            totals,
            notes,
            ..
        }) => (heads.clone(), rows.clone(), totals.clone(), notes.clone()),
        Some(Shown::Refused(why)) => panic!("refused: {why}"),
        None => panic!("no report yet"),
    }
}

/// Frames until a notice is on screen (a file written, or a refusal), and its text.
fn noticed(screen: &mut GroupReportScreen, ctx: &Context) -> String {
    let start = Instant::now();
    loop {
        if let Some(said) = screen.notice_text() {
            return said;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "no answer");
        std::thread::sleep(Duration::from_millis(5));
        let _ = frame(screen, ctx, Vec::new());
    }
}

/// Waits for the report job, so the screen shows the answer.
fn settled(screen: &mut GroupReportScreen, ctx: &Context) {
    let start = Instant::now();
    loop {
        let _ = frame(screen, ctx, Vec::new());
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

#[test]
fn a_group_is_made_with_keys_and_its_balance_sheet_is_opened() {
    // derived: the group's Balance Sheet is the sum of its members' own Balance Sheets; the second
    // member is an empty company, so each of the group's Liabilities and Assets totals is the
    // first member's own total plus nothing, and the note that balances between members are not
    // removed is on the report.
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let ctx = new_ctx();
    let companies = recent::switch_list(Some(data.path()), Vec::new());
    let mut start = StartScreen::new(config.path().to_path_buf(), companies)
        .with_group_folder(Some(data.path().to_path_buf()));
    listed(&mut start, &ctx);
    assert_eq!(start.group_names(), [] as [String; 0]);
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let _ = frame(&mut start, &ctx, vec![press(Key::N, ctrl_shift)]);
    let mut form = replaced(&mut start, &ctx, "Ctrl+Shift+N opens the form");
    let _ = frame(form.as_mut(), &ctx, Vec::new());
    let _ = frame(
        form.as_mut(),
        &ctx,
        vec![Event::Text("Test Group".to_owned())],
    );
    let _ = frame(form.as_mut(), &ctx, vec![press(Key::Tab, Modifiers::NONE)]);
    let _ = frame(form.as_mut(), &ctx, Vec::new());
    let _ = frame(form.as_mut(), &ctx, vec![Event::Text(typed(from))]);
    let _ = frame(form.as_mut(), &ctx, vec![press(Key::Tab, Modifiers::NONE)]);
    let _ = frame(form.as_mut(), &ctx, Vec::new());
    for key in [Key::Space, Key::J, Key::Space] {
        let _ = frame(form.as_mut(), &ctx, vec![press(key, Modifiers::NONE)]);
    }
    let _ = frame(form.as_mut(), &ctx, vec![press(Key::S, Modifiers::COMMAND)]);
    let file = data
        .path()
        .join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    let mut again = replaced(form.as_mut(), &ctx, "the group was not saved");
    assert!(file.is_file(), "the group file is in the data folder");
    assert_eq!(GroupCompany::load(&file).unwrap().members.len(), 2);
    assert!(
        matches!(frame(again.as_mut(), &ctx, Vec::new()), ScreenAction::Stay),
        "the picker is drawn again"
    );
    // The picker lists the group; Enter opens it, and 2 shows its Balance Sheet.
    let listing = recent::group_list(Some(data.path()));
    assert_eq!(listing.len(), 1);
    assert_eq!(listing[0].name, "Test Group");
    let mut picker = StartScreen::new(config.path().to_path_buf(), Vec::new())
        .with_group_folder(Some(data.path().to_path_buf()));
    listed(&mut picker, &ctx);
    assert_eq!(picker.group_names(), ["Test Group"]);
    let ScreenAction::Replace(mut opened) =
        frame(&mut picker, &ctx, vec![press(Key::Enter, Modifiers::NONE)])
    else {
        panic!("Enter opens the group");
    };
    let _ = frame(
        opened.as_mut(),
        &ctx,
        vec![press(Key::Num2, Modifiers::NONE)],
    );
    let mut report = GroupReportScreen::new(file, config.path().to_path_buf(), None);
    let _ = frame(&mut report, &ctx, vec![press(Key::Num2, Modifiers::NONE)]);
    settled(&mut report, &ctx);
    assert_eq!(report.report_title(), "Balance Sheet");
    let (heads, _rows, totals, notes) = table(&report);
    assert_eq!(heads[0], "Particulars");
    assert!(notes.iter().any(|n| n == GROUP_BETWEEN_NOTE));
    let own = own_report(&files[0], ReportKind::BalanceSheet, from);
    let first: Vec<String> = own.totals.iter().map(shown_text).collect();
    assert_eq!(
        totals[1..],
        first[..],
        "the empty member adds nothing to the totals"
    );
}

#[test]
fn alt_n_to_member_companies_shows_a_column_set_for_each_member() {
    // derived: with Member Companies the Trial Balance has, for each member and then for the
    // group, the columns of one member's own report, and each member's columns are that member's
    // own Trial Balance cell for cell (a row the member lacks shows nothing).
    let data = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let (_group, file) = saved_group(data.path(), &files, from);
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    assert!(!screen.shows_member_columns());
    let _ = frame(&mut screen, &ctx, vec![press(Key::N, Modifiers::ALT)]);
    assert!(screen.auto_column_list_open());
    let _ = frame(
        &mut screen,
        &ctx,
        vec![press(Key::ArrowDown, Modifiers::NONE)],
    );
    let _ = frame(&mut screen, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    assert!(!screen.auto_column_list_open());
    settled(&mut screen, &ctx);
    assert!(screen.shows_member_columns());
    let (heads, rows, totals, _notes) = table(&screen);
    assert_eq!(
        heads.len(),
        1 + 3 * 2,
        "a label, then Debit and Credit for two members and the total"
    );
    assert!(heads[1].contains("Debit") && heads[2].contains("Credit"));
    for (index, path) in files.iter().enumerate() {
        let own = own_report(path, ReportKind::TrialBalance, from);
        for row in &rows {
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
        let own_totals: Vec<String> = own.totals.iter().map(shown_text).collect();
        assert_eq!(totals[1 + index * 2..3 + index * 2], own_totals[..]);
    }
}

#[test]
fn a_member_that_is_missing_is_named_and_no_report_is_shown() {
    // derived: the group needs both members' books, so with one file gone the screen shows the
    // refusal naming that member and draws no table.
    let data = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let (_group, file) = saved_group(data.path(), &files, from);
    std::fs::remove_file(&files[1]).unwrap();
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    match screen.shown() {
        Some(Shown::Refused(why)) => assert!(why.contains("Second Test Traders"), "{why}"),
        Some(Shown::Table { .. }) | None => panic!("a table is shown with a member missing"),
    }
}

#[test]
fn print_is_refused_in_words_and_nothing_is_written() {
    // derived: Ctrl+P on a group's report says in words that it is not printed; nothing is written.
    let data = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let (_group, file) = saved_group(data.path(), &files, from);
    let file_after = file.clone();
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.path().to_path_buf(), None);
    settled(&mut screen, &ctx);
    let _ = frame(&mut screen, &ctx, vec![press(Key::P, Modifiers::COMMAND)]);
    let start = Instant::now();
    while screen.notice_text().is_none() {
        let _ = frame(&mut screen, &ctx, Vec::new());
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no answer to Ctrl+P"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let said = screen.notice_text().unwrap();
    assert!(said.contains("not printed"), "{said}");
    assert!(GroupCompany::load(&file_after).is_ok());
}

#[test]
fn the_profit_and_loss_is_exported_beside_the_group_file() {
    // derived: the title Profit & Loss A/c holds a slash, which a file name cannot; the shared rule
    // of report file names turns it into "-". Ctrl+E writes the CSV and Ctrl+Shift+E the workbook,
    // both in the group file's own folder.
    let data = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let (_group, file) = saved_group(data.path(), &files, from);
    let ctx = new_ctx();
    for (modifiers, name) in [
        (Modifiers::COMMAND, "Test Group Profit & Loss A-c.csv"),
        (
            Modifiers::COMMAND | Modifiers::SHIFT,
            "Test Group Profit & Loss A-c.xlsx",
        ),
    ] {
        let mut screen = GroupReportScreen::new(file.clone(), data.path().to_path_buf(), None);
        let _ = frame(&mut screen, &ctx, vec![press(Key::Num3, Modifiers::NONE)]);
        settled(&mut screen, &ctx);
        assert_eq!(screen.report_title(), "Profit & Loss A/c");
        let _ = frame(&mut screen, &ctx, vec![press(Key::E, modifiers)]);
        let said = noticed(&mut screen, &ctx);
        let written = data.path().join(name);
        assert_eq!(said, format!("Written to {}", written.display()));
        assert!(written.is_file(), "{name} is written");
    }
}

#[test]
fn a_group_name_with_path_symbols_does_not_leave_the_folder() {
    // derived: the name in a group file from elsewhere is `../up/Group`; its slashes become "-" and
    // the dots at the edge go, so the file is `-up-Group Trial Balance.csv` beside the group file and
    // the folder above has only the data folder in it.
    let above = tempfile::tempdir().unwrap();
    let data = above.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let (files, from) = members(&data);
    let (group, file) = saved_group(&data, &files, from);
    let odd = GroupCompany {
        name: "../up/Group".to_owned(),
        ..group
    };
    odd.save(&file).unwrap();
    let ctx = new_ctx();
    let mut screen = GroupReportScreen::new(file, data.clone(), None);
    settled(&mut screen, &ctx);
    let _ = frame(&mut screen, &ctx, vec![press(Key::E, Modifiers::COMMAND)]);
    let _said = noticed(&mut screen, &ctx);
    assert!(data.join("-up-Group Trial Balance.csv").is_file());
    assert_eq!(std::fs::read_dir(above.path()).unwrap().count(), 1);
}

#[test]
fn a_refused_save_leaves_the_keyboard_in_the_name() {
    // derived: two companies of one name cannot both be members. Ctrl+S is pressed in the name; the
    // job is held for two frames, in which the fields are not drawn; once the refusal is on screen,
    // "X" typed goes to the end of the name.
    let data = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let twin = data.path().join("twin.ledgerly");
    std::fs::copy(&files[1], &twin).unwrap();
    let companies: Vec<_> = recent::switch_list(Some(data.path()), Vec::new())
        .into_iter()
        .filter(|c| c.name == "Second Test Traders")
        .collect();
    assert_eq!(companies.len(), 2);
    let folder = Some(data.path().to_path_buf());
    let mut form = GroupFormScreen::create(data.path().to_path_buf(), folder, &companies);
    form.set_start(&typed(from));
    form.toggle();
    form.move_by(1);
    form.toggle();
    let ctx = new_ctx();
    let _ = frame(&mut form, &ctx, Vec::new());
    let _ = frame(&mut form, &ctx, vec![Event::Text("Twins".to_owned())]);
    assert_eq!(form.name(), "Twins");
    let hold = ledgerly_app::shell::hold_file_jobs();
    let _ = frame(&mut form, &ctx, vec![press(Key::S, Modifiers::COMMAND)]);
    let _ = frame(&mut form, &ctx, Vec::new());
    let _ = frame(&mut form, &ctx, Vec::new());
    assert_eq!(form.refusal(), None, "the job has not answered");
    drop(hold);
    let start = Instant::now();
    while form.refusal().is_none() {
        assert!(start.elapsed() < Duration::from_secs(30), "no refusal");
        std::thread::sleep(Duration::from_millis(5));
        let _ = frame(&mut form, &ctx, Vec::new());
    }
    let said = form.refusal().unwrap();
    assert!(said.contains("Second Test Traders"), "{said}");
    let _ = frame(&mut form, &ctx, vec![Event::Text("X".to_owned())]);
    assert_eq!(form.name(), "TwinsX");
}

#[test]
fn the_picker_does_not_wait_for_the_disk() {
    // derived: with every file job's answer held, the picker is drawn without the group, Ctrl+Shift+N
    // and Ctrl+Enter leave it on screen, and each such frame asks for another at once (nothing else
    // wakes the window when the job answers). Released, the group is listed and Ctrl+Enter gives
    // the form with the group's name.
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let (_group, _file) = saved_group(data.path(), &files, from);
    let folder = Some(data.path().to_path_buf());
    let ctx = new_ctx();
    let mut picker =
        StartScreen::new(config.path().to_path_buf(), Vec::new()).with_group_folder(folder);
    let hold = ledgerly_app::shell::hold_file_jobs();
    for _ in 0..3 {
        assert!(wakes_again(&mut picker, &ctx, Vec::new()));
    }
    assert!(picker.busy());
    assert_eq!(picker.group_names(), [] as [String; 0]);
    let create = press(Key::N, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(wakes_again(&mut picker, &ctx, vec![create]));
    assert!(wakes_again(&mut picker, &ctx, Vec::new()));
    drop(hold);
    let _form = replaced(&mut picker, &ctx, "the form for a new group");
    listed(&mut picker, &ctx);
    assert_eq!(picker.group_names(), ["Test Group"]);
    let alter = press(Key::Enter, Modifiers::COMMAND);
    assert!(wakes_again(&mut picker, &ctx, vec![alter]));
    let form = replaced(&mut picker, &ctx, "the form for the group");
    assert_eq!(
        form.title(&ledgerly_app::i18n::Tr::default()),
        "Alter group company"
    );
}

#[test]
fn deleting_a_group_wakes_the_window_until_it_is_gone() {
    // derived: Alt+D asks and Enter deletes on a file job. While its answer is held every frame asks
    // for another, past the few egui draws after a key; released, the picker lists no group.
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let (files, from) = members(data.path());
    let (_group, file) = saved_group(data.path(), &files, from);
    let ctx = new_ctx();
    let mut picker = StartScreen::new(config.path().to_path_buf(), Vec::new())
        .with_group_folder(Some(data.path().to_path_buf()));
    listed(&mut picker, &ctx);
    let _ = frame(&mut picker, &ctx, vec![press(Key::D, Modifiers::ALT)]);
    let hold = ledgerly_app::shell::hold_file_jobs();
    let _ = frame(&mut picker, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    for _ in 0..10 {
        assert!(wakes_again(&mut picker, &ctx, Vec::new()));
    }
    drop(hold);
    let _again = replaced(&mut picker, &ctx, "the picker again");
    assert!(!file.exists());
    assert!(files.iter().all(|f| f.is_file()), "the members are there");
}

/// One frame of `start` that leaves it on screen; whether it asked for the next frame at once.
fn wakes_again(start: &mut StartScreen, ctx: &Context, events: Vec<Event>) -> bool {
    let mut app = AppCtx::default();
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        action = start.ui(ui, &mut app);
    });
    assert!(matches!(action, ScreenAction::Stay), "the picker stays");
    let delay = out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(Duration::MAX, |v| v.repaint_delay);
    out.drop_without_applying_deltas();
    delay.is_zero()
}
