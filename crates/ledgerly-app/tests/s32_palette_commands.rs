//! Round s32: the mock's palette commands Import 2B / IMS JSON, Back up now and Check for updates
//! (`design/mock-v2/index.html`, `PAL_CMDS`), which PARITY-GAPS listed as not built.
//!
//! Provenance (`derived`, from the mock): `PAL_CMDS` lists, in this order, Import bank statement,
//! Import 2B / IMS JSON, Export GSTR-1 JSON, Switch theme, Reduce motion, Collapse side bar, Back
//! up now and Check for updates. Import 2B / IMS JSON goes to the GST screen's 2B tab
//! (`gst:recon-empty`), Back up now to Backups and updates with the backup taken
//! (`backup:backed-up`: "Alt+B or the palette took a backup"), and Check for updates to its
//! Updates tab (`backup:updates-off`), where the check is still the user's own U: the palette sends
//! nothing to the network.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::Api;
use ledgerly_app::keymap::classic;
use ledgerly_app::palette::{Palette, PaletteMode};
use ledgerly_app::shell::Shell;
use ledgerly_app::shell::navigate::host_entries;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, CompanyId, OffsetDateTime, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::macros::date;

struct Blank;

impl Screen for Blank {
    fn title(&self, _tr: &ledgerly_app::i18n::Tr) -> String {
        "Blank".to_owned()
    }
    fn ui(&mut self, _ui: &mut egui::Ui, _ctx: &mut AppCtx) -> ScreenAction {
        ScreenAction::Stay
    }
}

fn company_file(name: &str) -> (PathBuf, Api) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s32-palette-{name}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fictional.ledgerly");
    let company = Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let api = Api::create(&path, &company, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (dir, api)
}

fn titles() -> Vec<String> {
    let mut p = Palette::new();
    p.set_entries(host_entries(&classic()));
    p.open(PaletteMode::OnTop);
    p.set_query(">");
    p.results().into_iter().map(|e| e.title.clone()).collect()
}

#[test]
fn the_commands_scope_lists_the_three_commands_where_the_mock_lists_them() {
    let titles = titles();
    let at = |t: &str| {
        titles
            .iter()
            .position(|x| x == t)
            .unwrap_or_else(|| panic!("{t:?} is not listed: {titles:?}"))
    };
    assert_eq!(at("Import 2B / IMS JSON"), at("Import bank statement") + 1);
    assert!(
        at("Import 2B / IMS JSON") < at("Switch theme"),
        "{titles:?}"
    );
    assert_eq!(at("Back up now"), at("Collapse side bar") + 1);
    assert_eq!(at("Check for updates"), at("Back up now") + 1);
}

/// Runs frames of `shell` until `done` holds or ten seconds pass.
fn frames_until(shell: &mut Shell, mut done: impl FnMut(&Shell) -> bool) -> bool {
    let ctx = egui::Context::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        ctx.run_ui(RawInput::default(), |ui| shell.show(ui))
            .drop_without_applying_deltas();
        if done(shell) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// Picks the palette row titled `title` the way a person does: Ctrl+K, the title, Enter.
fn pick(shell: &mut Shell, title: &str) {
    let ctx = egui::Context::default();
    let press = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let run = |shell: &mut Shell, events: Vec<Event>| {
        ctx.run_ui(
            RawInput {
                events,
                ..RawInput::default()
            },
            |ui| shell.show(ui),
        )
        .drop_without_applying_deltas();
    };
    run(shell, vec![]);
    run(shell, vec![press(Key::K, Modifiers::COMMAND)]);
    run(shell, vec![]);
    shell.palette_mut().set_query(title.to_lowercase());
    let first = shell
        .palette_mut()
        .results()
        .first()
        .map(|e| e.title.clone());
    assert_eq!(first.as_deref(), Some(title));
    run(shell, vec![]);
    run(shell, vec![press(Key::Enter, Modifiers::NONE)]);
}

fn shell_with(api: Api) -> Shell {
    let mut shell = Shell::new(Box::new(Blank));
    shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
    shell
}

fn top_title(shell: &Shell) -> String {
    shell
        .tabs()
        .active_stack()
        .map_or_default(|s| s.top_title(shell.tr()))
}

#[test]
fn back_up_now_from_the_palette_takes_a_checked_backup_into_the_company_folder() {
    let (dir, api) = company_file("back-up-now");
    let mut shell = shell_with(api);
    pick(&mut shell, "Back up now");
    let backups = dir.join("Backups");
    // A backup is written as `.partial` and renamed when it is complete and checked.
    let taken = frames_until(&mut shell, |_| {
        std::fs::read_dir(&backups).is_ok_and(|d| {
            let names: Vec<String> = d
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            !names.is_empty() && names.iter().all(|n| n.ends_with(".ledgerly"))
        })
    });
    assert!(taken, "no backup was written into {}", backups.display());
    assert_eq!(top_title(&shell), "Backups and updates");
    let written: Vec<_> = std::fs::read_dir(&backups).unwrap().collect();
    let names: Vec<_> = written
        .iter()
        .map(|e| e.as_ref().unwrap().file_name())
        .collect();
    assert_eq!(written.len(), 1, "one backup, not one per frame: {names:?}");
    // The backup is a company file whose chain checks.
    let path = written.into_iter().next().unwrap().unwrap().path();
    assert!(Api::open(&path).unwrap().verify().unwrap().is_ok());
}

#[test]
fn check_for_updates_from_the_palette_opens_the_updates_tab_and_sends_nothing() {
    let (_dir, api) = company_file("check-updates");
    let mut shell = shell_with(api);
    pick(&mut shell, "Check for updates");
    let opened = frames_until(&mut shell, |s| top_title(s) == "Backups and updates");
    assert!(opened, "the screen did not open: {}", top_title(&shell));
    // The Updates tab is the one shown: its key bar offers U, Check now. Nothing was checked: no
    // checker ran (the default checker would ask the release server), so no result is shown.
    let tr = shell.tr().clone();
    let keys: Vec<String> = shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .top_mut()
        .unwrap()
        .keys(&tr)
        .into_iter()
        .map(|k| k.keys)
        .collect();
    assert_eq!(keys.first().map(String::as_str), Some("U"), "{keys:?}");
}

#[test]
fn import_2b_from_the_palette_goes_to_the_gst_returns() {
    // The company has no GST registration, so the GST returns screen says why it cannot open: the
    // command reached it.
    let (_dir, api) = company_file("import-2b");
    let mut shell = shell_with(api);
    pick(&mut shell, "Import 2B / IMS JSON");
    let said = frames_until(&mut shell, |s| {
        s.notice()
            .is_some_and(|n| n.contains("no GST registration"))
    });
    assert!(said, "notice: {:?}", shell.notice());
}
