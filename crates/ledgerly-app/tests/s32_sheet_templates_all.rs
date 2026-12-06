//! Round s32: a mapping template saved for all companies (mock `ca.sheet-all-companies`).
//!
//! Provenance. "All Companies: Saves the template in the TallyPrime application folder" and
//! "This Company: Saves the template at the company level"
//! (<https://help.tallysolutions.com/getting-started-with-importing-data-into-tallyprime/>, read
//! 2026-12-06); a template is deleted "for either All Companies or This Company"
//! (<https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>, read
//! 2026-12-06). Here All companies is a file in the app's settings folder (`AppCtx::recent_dir`),
//! which every company lists. Expected values are `derived`: what was saved is what is listed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, Event, Key, Modifiers, RawInput, Rect, pos2, vec2};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::ca::{SheetImportScreen, SheetJob, SheetKind, TemplateScope};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, StateCode, UnitId};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy, Unit, UnitKind};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Partnership,
        features: Features {
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Allow,
        keyboard_preset: None,
    }
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

/// A company with the unit "pcs" (no decimals).
fn books(dir: &Path, file: &str) -> PathBuf {
    let path = dir.join(file);
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    api.execute(Command::CreateUnit(Unit {
        id: UnitId(0),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    }))
    .unwrap();
    path
}

/// Draws `screen` once with `events` as this frame's input.
fn frame(screen: &mut dyn Screen, app: &mut AppCtx, events: Vec<Event>) {
    let ctx = Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _ = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn settle(screen: &mut SheetImportScreen, app: &mut AppCtx) {
    for _ in 0..600 {
        frame(screen, app, Vec::new());
        if !screen.is_busy() {
            frame(screen, app, Vec::new());
            if !screen.is_busy() {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the screen never settled");
}

fn app(path: &Path, settings: Option<PathBuf>) -> AppCtx {
    AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(path).unwrap()).unwrap()),
        company_file: Some(path.to_owned()),
        recent_dir: settings,
        ..AppCtx::default()
    }
}

#[test]
fn alt_s_saves_for_all_companies_and_another_company_lists_and_deletes_it() {
    let files = tempfile::tempdir().unwrap();
    let settings = files.path().join("settings");
    let first = books(files.path(), "first.ledgerly");
    let second = books(files.path(), "second.ledgerly");

    let mut app1 = app(&first, Some(settings.clone()));
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app1);
    assert_eq!(screen.save_for(), TemplateScope::ThisCompany);
    screen.fill(
        SheetKind::StockItems,
        "Monthly payments",
        "",
        &["Name", "", "Unit", "", "", ""],
    );
    frame(&mut screen, &mut app1, vec![key(Key::S, Modifiers::ALT)]);
    assert_eq!(screen.save_for(), TemplateScope::AllCompanies);
    frame(
        &mut screen,
        &mut app1,
        vec![key(Key::S, Modifiers::COMMAND)],
    );
    settle(&mut screen, &mut app1);
    assert_eq!(screen.error(), None);
    assert_eq!(
        screen.notice(),
        Some(
            "Saved \"Monthly payments\" for all companies: every company on this computer lists it."
        )
    );
    assert_eq!(screen.shared_template_names(), ["Monthly payments"]);
    assert_eq!(screen.template_names(), Vec::<String>::new());

    // The other company lists it, loads it into the empty form, and keeps it apart from its own.
    let mut app2 = app(&second, Some(settings.clone()));
    let mut other = SheetImportScreen::default();
    settle(&mut other, &mut app2);
    assert_eq!(other.shared_template_names(), ["Monthly payments"]);
    assert_eq!(other.template_names(), Vec::<String>::new());
    assert_eq!(other.save_for(), TemplateScope::AllCompanies);
    assert_eq!(
        other.saved_line(),
        Some("Saved for this company: none · for all companies: Monthly payments".to_owned())
    );

    // Alt+D asks and Enter deletes it for every company.
    frame(&mut other, &mut app2, vec![key(Key::D, Modifiers::ALT)]);
    assert_eq!(other.confirming_delete(), Some("Monthly payments"));
    frame(
        &mut other,
        &mut app2,
        vec![key(Key::Enter, Modifiers::NONE)],
    );
    settle(&mut other, &mut app2);
    assert_eq!(other.shared_template_names(), Vec::<String>::new());
    let mut again = SheetImportScreen::default();
    settle(&mut again, &mut app1);
    assert_eq!(again.shared_template_names(), Vec::<String>::new());
}

#[test]
fn a_template_saved_for_this_company_stays_out_of_the_other_companies() {
    let files = tempfile::tempdir().unwrap();
    let settings = files.path().join("settings");
    let first = books(files.path(), "first.ledgerly");
    let second = books(files.path(), "second.ledgerly");
    let mut app1 = app(&first, Some(settings.clone()));
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app1);
    screen.fill(
        SheetKind::Groups,
        "Groups only here",
        "",
        &["Name", "Under"],
    );
    screen.start(SheetJob::Save, &app1);
    settle(&mut screen, &mut app1);
    assert_eq!(screen.template_names(), ["Groups only here"]);
    assert_eq!(
        screen.saved_line(),
        Some("Saved for this company: Groups only here · for all companies: none".to_owned())
    );
    let mut app2 = app(&second, Some(settings));
    let mut other = SheetImportScreen::default();
    settle(&mut other, &mut app2);
    assert_eq!(other.template_names(), Vec::<String>::new());
    assert_eq!(other.shared_template_names(), Vec::<String>::new());
}

#[test]
fn without_a_settings_folder_all_companies_is_refused_and_nothing_is_saved_in_the_company() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path(), "books.ledgerly");
    let mut app = app(&path, None);
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app);
    screen.fill(SheetKind::Groups, "Anywhere", "", &["Name", "Under"]);
    frame(&mut screen, &mut app, vec![key(Key::S, Modifiers::ALT)]);
    frame(&mut screen, &mut app, vec![key(Key::S, Modifiers::COMMAND)]);
    settle(&mut screen, &mut app);
    assert_eq!(
        screen.error(),
        Some(
            "This computer has no settings folder, so a template cannot be saved for all companies. Save it for this company instead (Alt+S)."
        )
    );
    assert_eq!(screen.template_names(), Vec::<String>::new());
}

/// The key bar names Alt+S, as the mock's `SCREENS.ca.keys` does.
#[test]
fn the_key_bar_shows_save_for() {
    let screen = SheetImportScreen::default();
    let tr = ledgerly_app::i18n::Tr::default();
    let keys: Vec<(String, String)> = screen
        .keys(&tr)
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect();
    let at = keys.iter().position(|(k, _)| k == "Alt+S").unwrap();
    assert_eq!(keys[at].1, "Save for");
    assert_eq!(keys[at - 1].0, "Ctrl+S");
    assert_eq!(keys[at + 1].0, "Alt+D");
}
