//! Round s109: F3 lists the group companies as well as the companies, from a group's report and
//! from a company; Enter opens either, and Esc goes back to where F3 was pressed.
//!
//! provenance: derived. The data folder holds two companies (the sample company and an empty one
//! of another name) and one group made of them; the lists are those three names by hand.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;
use egui::{Context, Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::{Api, GroupCompany, GroupMember};
use ledgerly_app::i18n::Tr;
use ledgerly_app::recent;
use ledgerly_app::screens::group_company::GroupReportScreen;
use ledgerly_app::screens::start::StartScreen;
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::Clock;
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

/// One frame of `screen` with `events`: what it asked for and the texts it drew.
fn frame(
    screen: &mut dyn Screen,
    ctx: &Context,
    events: Vec<Event>,
) -> (ScreenAction, Vec<String>) {
    let mut app = AppCtx::default();
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        action = screen.ui(ui, &mut app);
    });
    let drawn = texts(&out.shapes);
    out.drop_without_applying_deltas();
    (action, drawn)
}

/// Frames until `screen` draws a text that is `wanted` (its lists are read on a file job), and the
/// texts of that frame.
fn until_drawn(screen: &mut dyn Screen, ctx: &Context, wanted: &str) -> Vec<String> {
    let start = Instant::now();
    loop {
        let (_stay, drawn) = frame(screen, ctx, Vec::new());
        if drawn.iter().any(|text| text == wanted) {
            return drawn;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{wanted} is not listed: {drawn:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn new_ctx() -> Context {
    let ctx = Context::default();
    theme::apply(&ctx, ThemeKind::Light);
    ctx
}

/// The two companies in `dir` (the sample company and an empty one of another name) and a group of
/// them, saved there. Returns the company files and the group file.
fn data_folder(dir: &Path) -> ([PathBuf; 2], PathBuf) {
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
    let files = [first, second];
    let named = |path: &PathBuf| GroupMember {
        name: ledgerly_api::peek_company(path).unwrap().name,
        path: path.clone(),
    };
    let group = GroupCompany {
        name: "Test Group".to_owned(),
        members: files.iter().map(named).collect(),
        from: date!(2026 - 04 - 01),
    };
    let file = dir.join(format!("Test Group.{}", ledgerly_api::GROUP_FILE_EXTENSION));
    group.save(&file).unwrap();
    (files, file)
}

/// Frames until `screen` has stopped adding up its report.
fn settled(screen: &mut GroupReportScreen, ctx: &Context) {
    let start = Instant::now();
    loop {
        let _drawn = frame(screen, ctx, Vec::new());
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
fn f3_on_a_group_report_lists_companies_and_groups_and_enter_opens_a_group() {
    // derived: F3 pushes the switch over the group's report; it lists the two companies of the
    // folder and the group, marked Group company; the cursor goes down to the last row, which is
    // the group; Enter replaces the switch with that group's report, and Esc on it goes back
    // (a Pop), where Esc on a group opened from the picker lists the picker again (a Replace).
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let (_files, file) = data_folder(data.path());
    let ctx = new_ctx();
    let mut report = GroupReportScreen::new(
        file.clone(),
        config.path().to_path_buf(),
        Some(data.path().to_path_buf()),
    );
    settled(&mut report, &ctx);
    let (asked, _drawn) = frame(&mut report, &ctx, vec![press(Key::F3, Modifiers::NONE)]);
    let ScreenAction::Push(mut switch) = asked else {
        panic!("F3 opens the switch over the report");
    };
    assert_eq!(switch.title(&Tr::default()), "Switch company");
    let drawn = until_drawn(switch.as_mut(), &ctx, "Test Group");
    for wanted in ["Second Test Traders", "Test Group"] {
        assert!(
            drawn.iter().any(|text| text == wanted),
            "{wanted} is listed: {drawn:?}"
        );
    }
    assert!(
        drawn
            .iter()
            .any(|text| text.starts_with("Group company · ")),
        "the group is marked: {drawn:?}"
    );
    let mut opened = None;
    for key in [Key::ArrowDown; 5] {
        let _moved = frame(switch.as_mut(), &ctx, vec![press(key, Modifiers::NONE)]);
    }
    let (asked, _drawn) = frame(
        switch.as_mut(),
        &ctx,
        vec![press(Key::Enter, Modifiers::NONE)],
    );
    if let ScreenAction::Replace(screen) = asked {
        opened = Some(screen);
    }
    let Some(mut opened) = opened else {
        panic!("Enter on the group replaces the switch with the group's report");
    };
    assert_eq!(opened.title(&Tr::default()), "Group company");
    let (back, _drawn) = frame(
        opened.as_mut(),
        &ctx,
        vec![press(Key::Escape, Modifiers::NONE)],
    );
    assert!(
        matches!(back, ScreenAction::Pop),
        "Esc goes back to where F3 was pressed"
    );
    let (back, _drawn) = frame(&mut report, &ctx, vec![press(Key::Escape, Modifiers::NONE)]);
    assert!(
        matches!(back, ScreenAction::Replace(_)),
        "Esc on a group opened from the picker lists the picker"
    );
}

#[test]
fn the_switch_from_a_company_lists_groups_but_does_not_alter_or_delete_them() {
    // derived: the switch of an open company lists the group under the companies; Ctrl+Enter
    // (alter) and Alt+D (delete) are the picker's keys, so on the switch they do nothing and the
    // delete question is not drawn; Enter opens the group.
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let (files, _file) = data_folder(data.path());
    let listed = recent::switch_list(Some(data.path()), Vec::new());
    let mut switch = StartScreen::new(config.path().to_path_buf(), listed)
        .for_switch(Some(files[0].as_path()))
        .with_group_folder(Some(data.path().to_path_buf()));
    let ctx = new_ctx();
    let _drawn = until_drawn(&mut switch, &ctx, "Test Group");
    assert_eq!(switch.group_names(), ["Test Group"]);
    for _ in 0..5 {
        let _moved = frame(
            &mut switch,
            &ctx,
            vec![press(Key::ArrowDown, Modifiers::NONE)],
        );
    }
    assert!(switch.group_selected(), "the cursor is on the group");
    let (alter, _drawn) = frame(
        &mut switch,
        &ctx,
        vec![press(Key::Enter, Modifiers::COMMAND)],
    );
    assert!(
        matches!(alter, ScreenAction::Stay),
        "Ctrl+Enter does not alter"
    );
    let (delete, drawn) = frame(&mut switch, &ctx, vec![press(Key::D, Modifiers::ALT)]);
    assert!(
        matches!(delete, ScreenAction::Stay),
        "Alt+D does not delete"
    );
    assert!(
        !drawn
            .iter()
            .any(|text| text == "Delete this group company?"),
        "no delete question: {drawn:?}"
    );
    let (open, _drawn) = frame(&mut switch, &ctx, vec![press(Key::Enter, Modifiers::NONE)]);
    assert!(
        matches!(open, ScreenAction::Replace(_)),
        "Enter opens the group"
    );
}

#[test]
fn f3_from_an_open_company_lists_the_groups_of_the_data_folder() {
    // derived: with a company open, the shell's F3 puts the switch over its screen and the data
    // folder's group is on it; Esc takes the switch away again. The data folder is the
    // `Documents/Ledgerly` folder of the home folder, which this test points at a temporary one.
    let home = tempfile::tempdir().unwrap();
    ledgerly_app::paths::set_home_override(home.path().to_path_buf());
    let folder = home.path().join("Documents").join("Ledgerly");
    std::fs::create_dir_all(&folder).unwrap();
    let (files, _group) = data_folder(&folder);
    let config = tempfile::tempdir().unwrap();
    let api = recent::open_and_record(&files[1], Some(config.path())).unwrap();
    let mut shell = ledgerly_app::shell::Shell::cold_start_with_recent(Some(config.path().into()));
    let ctx = Context::default();
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .replace(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    shell.app_ctx_mut().api = Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap());
    shell.app_ctx_mut().company_file = Some(files[1].clone());
    let _first = shell_frame(&ctx, &mut shell, Vec::new());
    let _asked = shell_frame(&ctx, &mut shell, vec![press(Key::F3, Modifiers::NONE)]);
    let start = Instant::now();
    let mut drawn = shell_frame(&ctx, &mut shell, Vec::new());
    // The groups are read on a file job; the assertion below says so if they never come.
    while !drawn.iter().any(|text| text == "Test Group")
        && start.elapsed() < Duration::from_secs(30)
    {
        std::thread::sleep(Duration::from_millis(5));
        drawn = shell_frame(&ctx, &mut shell, Vec::new());
    }
    assert_eq!(
        shell
            .tabs()
            .active_stack()
            .unwrap()
            .top_title(&Tr::default()),
        "Switch company",
        "notice: {:?}",
        shell.notice()
    );
    assert!(
        drawn.iter().any(|text| text == "Test Group"),
        "the group is listed: {drawn:?}"
    );
    let _back = shell_frame(&ctx, &mut shell, vec![press(Key::Escape, Modifiers::NONE)]);
    assert_eq!(shell.tabs().active_stack().unwrap().depth(), 1);
}

/// One frame of the shell with `events`, and the texts it drew.
fn shell_frame(
    ctx: &Context,
    shell: &mut ledgerly_app::shell::Shell,
    events: Vec<Event>,
) -> Vec<String> {
    let input = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1400.0, 900.0),
        )),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let drawn = texts(&out.shapes);
    out.drop_without_applying_deltas();
    drawn
}
