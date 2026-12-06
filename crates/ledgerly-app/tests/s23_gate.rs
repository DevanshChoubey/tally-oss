//! The gate in front of a company (S23): the vault password of an encrypted file, then the
//! sign-in of a company with security control, and the read-only Auditor. Every test works in
//! temporary folders; none touches the user's config folder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, RawInput, Rect, pos2, vec2};
use ledgerly_api::{Api, Password};
use ledgerly_app::recent::RecentCompany;
use ledgerly_app::screens::ca::{ExportScreen, SheetImportScreen, SheetJob, SheetKind};
use ledgerly_app::screens::gate::{GateScreen, gate_for_file};
use ledgerly_app::screens::start::StartScreen;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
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
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

/// A company file at `dir/books.ledgerly`, encrypted with "vault-pass" when `encrypt`, with
/// security control (Meera the administrator, Kavya an Auditor) when `secure`.
fn file(dir: &Path, encrypt: bool, secure: bool) -> PathBuf {
    let path = dir.join("books.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    // With Cash and Profit & Loss A/c, as a company the app builds, so opening it is not an
    // upgrade (whose note would sit over the screens these tests look at).
    let added = api.add_predefined_ledgers().unwrap();
    assert!(
        matches!(added, ledgerly_core::Outcome::Value(_)),
        "{added:?}"
    );
    if secure {
        api.enable_security("Meera", &Password::new("admin-pass"))
            .unwrap();
        api.create_user("Kavya", "Auditor", &Password::new("kavya-pass"))
            .unwrap();
    }
    if encrypt {
        drop(api.encrypt_company("vault-pass").unwrap());
    }
    drop(api);
    path
}

/// Draws `screen` once and returns what it asked for.
fn frame(screen: &mut dyn Screen, app: &mut AppCtx) -> ScreenAction {
    let ctx = Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
        ..RawInput::default()
    };
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| action = screen.ui(ui, app));
    out.drop_without_applying_deltas();
    action
}

/// Draws the gate until its background job has answered.
fn settle(gate: &mut GateScreen, app: &mut AppCtx) -> ScreenAction {
    for _ in 0..600 {
        let action = frame(gate, app);
        if !gate.is_busy() {
            return match action {
                ScreenAction::Stay => frame(gate, app),
                other @ (ScreenAction::Push(_) | ScreenAction::Replace(_) | ScreenAction::Pop) => {
                    other
                }
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the gate never answered");
}

#[test]
fn only_an_encrypted_file_goes_to_the_gate() {
    let plain = tempfile::tempdir().unwrap();
    let locked = tempfile::tempdir().unwrap();
    assert!(gate_for_file(&file(plain.path(), false, false), None).is_none());
    let gate = gate_for_file(&file(locked.path(), true, false), None).unwrap();
    assert!(!gate.asks_sign_in());
}

#[test]
fn a_wrong_vault_password_opens_nothing_and_the_right_one_opens_the_company() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), true, false);
    let mut app = AppCtx::default();
    let mut gate = GateScreen::unlock(path.clone(), None);

    gate.type_password("not-the-pass");
    gate.submit();
    assert!(matches!(settle(&mut gate, &mut app), ScreenAction::Stay));
    assert!(gate.error().unwrap().contains("Nothing was opened"));
    assert!(app.api.is_none());

    gate.type_password("vault-pass");
    gate.submit();
    assert!(matches!(
        settle(&mut gate, &mut app),
        ScreenAction::Replace(_)
    ));
    assert!(app.api.is_some());
    assert_eq!(app.company_file.as_deref(), Some(path.as_path()));
    assert!(
        app.reset_to_home,
        "the shell must close the old company's tabs"
    );
    assert_eq!(app.signed_in, None);
}

#[test]
fn an_encrypted_secured_company_asks_for_the_user_after_the_vault() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), true, true);
    let mut app = AppCtx::default();
    let mut gate = GateScreen::unlock(path, None);
    gate.type_password("vault-pass");
    gate.submit();
    assert!(matches!(settle(&mut gate, &mut app), ScreenAction::Stay));
    assert!(gate.asks_sign_in(), "the vault opened, the sign-in follows");
    assert!(
        app.api.is_none(),
        "nothing is handed over before the sign-in"
    );

    gate.type_user("Kavya");
    gate.type_password("wrong");
    gate.submit();
    assert!(matches!(settle(&mut gate, &mut app), ScreenAction::Stay));
    assert!(gate.error().is_some());
    assert!(app.api.is_none());

    gate.type_password("kavya-pass");
    gate.submit();
    assert!(matches!(
        settle(&mut gate, &mut app),
        ScreenAction::Replace(_)
    ));
    let user = app.signed_in.clone().unwrap();
    assert_eq!(user.name, "Kavya");
    assert_eq!(user.level, ledgerly_api::security::AUDITOR);
}

#[test]
fn a_plain_secured_company_opens_to_the_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), false, true);
    let mut app = AppCtx::default();
    let api = Api::open(&path).unwrap();
    let gate = ledgerly_app::screens::gate::after_open(&mut app, api, Some(path), None)
        .unwrap()
        .unwrap();
    assert!(gate.asks_sign_in());
    assert!(app.api.is_none());

    let plain = tempfile::tempdir().unwrap();
    let open = Api::open(&file(plain.path(), false, false)).unwrap();
    assert!(
        ledgerly_app::screens::gate::after_open(&mut app, open, None, None)
            .unwrap()
            .is_none()
    );
    assert!(app.api.is_some());
}

fn entry(n: usize) -> RecentCompany {
    RecentCompany {
        path: format!("/books/c{n}.ledgerly").into(),
        name: format!("Company {n}"),
        detail: "Partnership firm · Maharashtra".to_owned(),
        financial_year: "2026-27".to_owned(),
        last_opened: "21 Nov 2026".to_owned(),
    }
}

#[test]
fn the_switch_marks_the_open_company_and_selects_another() {
    // provenance: derived; mock `start.switch` marks the open company "open now" and selects
    // the next row, so Enter opens a different company.
    let dir = tempfile::tempdir().unwrap();
    let open = PathBuf::from("/books/c1.ledgerly");
    let switch = StartScreen::new(dir.path().to_path_buf(), vec![entry(1), entry(2)])
        .for_switch(Some(&open));
    assert_eq!(switch.selected(), 1);
    assert_eq!(
        switch.title(&ledgerly_app::i18n::Tr::default()),
        "Switch company"
    );
}

fn shell_frame(
    ctx: &Context,
    shell: &mut ledgerly_app::shell::Shell,
    events: Vec<egui::Event>,
) -> Vec<String> {
    fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => texts.push(t.galley.text().to_owned()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
            egui::Shape::Rect(_)
            | egui::Shape::Noop
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::LineSegment { .. }
            | egui::Shape::Path(_)
            | egui::Shape::Band(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_) => {}
        }
    }
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut texts);
    }
    out.drop_without_applying_deltas();
    texts
}

fn f3() -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key: egui::Key::F3,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]
}

#[test]
fn f3_opens_the_switch_over_the_open_company_and_esc_goes_back() {
    let files = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let path = file(files.path(), false, false);
    let api = ledgerly_app::recent::open_and_record(&path, Some(config.path())).unwrap();
    let mut shell = ledgerly_app::shell::Shell::cold_start_with_recent(Some(config.path().into()));
    let ctx = Context::default();
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .replace(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    shell.app_ctx_mut().api = Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap());
    shell.app_ctx_mut().company_file = Some(path);
    let _ = shell_frame(&ctx, &mut shell, Vec::new());
    let _ = shell_frame(&ctx, &mut shell, f3());
    let texts = shell_frame(&ctx, &mut shell, Vec::new());
    let tr = ledgerly_app::i18n::Tr::default();
    assert_eq!(
        shell.tabs().active_stack().unwrap().top_title(&tr),
        "Switch company",
        "notice: {:?}",
        shell.notice()
    );
    assert!(texts.iter().any(|t| t.contains("open now")), "{texts:?}");
    let esc = vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }];
    let _ = shell_frame(&ctx, &mut shell, esc);
    assert_eq!(shell.tabs().active_stack().unwrap().depth(), 1);
}

#[test]
fn f3_without_a_list_says_why_nothing_opened() {
    let files = tempfile::tempdir().unwrap();
    let api = Api::open(&file(files.path(), false, false)).unwrap();
    let mut shell =
        ledgerly_app::shell::Shell::new(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    shell.app_ctx_mut().api = Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap());
    let ctx = Context::default();
    let _ = shell_frame(&ctx, &mut shell, Vec::new());
    let _ = shell_frame(&ctx, &mut shell, f3());
    assert!(shell.notice().unwrap().contains("no list of companies"));
    assert_eq!(shell.tabs().active_stack().unwrap().depth(), 1);
}

#[test]
fn an_auditor_sees_the_read_only_banner_and_others_do_not() {
    // provenance: derived; mock `home.auditor` (`#auditor-banner`) over the Auditor level's
    // rights in the security control (display, print and export only).
    let files = tempfile::tempdir().unwrap();
    let api = Api::open(&file(files.path(), false, false)).unwrap();
    let mut shell =
        ledgerly_app::shell::Shell::new(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    shell.app_ctx_mut().api = Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap());
    let ctx = Context::default();
    let banner = "Signed in as Kavya, Auditor: read-only.";
    let texts = shell_frame(&ctx, &mut shell, Vec::new());
    assert!(!texts.iter().any(|t| t == banner));
    shell.app_ctx_mut().signed_in = Some(ledgerly_app::SignedIn {
        name: "Kavya".to_owned(),
        level: ledgerly_api::security::AUDITOR.to_owned(),
    });
    let texts = shell_frame(&ctx, &mut shell, Vec::new());
    assert!(texts.iter().any(|t| t == banner), "{texts:?}");
    shell.app_ctx_mut().signed_in = Some(ledgerly_app::SignedIn {
        name: "Ravi".to_owned(),
        level: "Data Entry".to_owned(),
    });
    let texts = shell_frame(&ctx, &mut shell, Vec::new());
    assert!(!texts.iter().any(|t| t.starts_with("Signed in as")));
}

#[test]
fn opening_from_the_switch_closes_the_old_company_tabs() {
    let files = tempfile::tempdir().unwrap();
    let api = Api::open(&file(files.path(), false, false)).unwrap();
    let mut shell =
        ledgerly_app::shell::Shell::new(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    shell.app_ctx_mut().api = Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap());
    shell
        .tabs_mut()
        .open(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    assert_eq!(shell.tabs().len(), 2);
    shell.app_ctx_mut().reset_to_home = true;
    let ctx = Context::default();
    let _ = shell_frame(&ctx, &mut shell, Vec::new());
    assert_eq!(shell.tabs().len(), 1);
    assert!(!shell.app_ctx_mut().reset_to_home);
}

/// Draws `screen` until nothing runs on the worker.
fn settle_security(screen: &mut ledgerly_app::screens::security::SecurityScreen, app: &mut AppCtx) {
    for _ in 0..600 {
        let _ = frame(screen, app);
        if !screen.is_busy() {
            let _ = frame(screen, app);
            if !screen.is_busy() {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the security screen never settled");
}

#[test]
fn the_security_screen_switches_control_on_and_encrypts_with_a_key_shown_once() {
    // provenance: derived; the recovery key format is 16 groups of 4 hex digits joined by
    // dashes (16 * 4 + 15 = 79 characters), as `ledgerly_store::RecoveryKey` documents.
    let dir = tempfile::tempdir().unwrap();
    let path = file(dir.path(), false, false);
    let mut app = AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(&path).unwrap()).unwrap()),
        ..AppCtx::default()
    };
    let mut screen = ledgerly_app::screens::security::SecurityScreen::default();
    settle_security(&mut screen, &mut app);
    assert_eq!(screen.security_on(), Some(false));

    screen.type_admin("Meera", "admin-pass");
    screen.submit_with(&app);
    settle_security(&mut screen, &mut app);
    assert_eq!(screen.security_on(), Some(true), "{:?}", screen.error());
    assert_eq!(screen.user_names(), ["Meera"]);
    assert_eq!(app.signed_in.as_ref().unwrap().name, "Meera");

    let mut encrypt = ledgerly_app::screens::security::SecurityScreen::at_encrypt();
    encrypt.type_vault_password("vault-pass", "vault-pas");
    encrypt.submit_with(&app);
    settle_security(&mut encrypt, &mut app);
    assert!(encrypt.error().unwrap().contains("not the same"));
    assert!(!ledgerly_api::is_vault_file(&path).unwrap());

    encrypt.type_vault_password("vault-pass", "vault-pass");
    encrypt.submit_with(&app);
    settle_security(&mut encrypt, &mut app);
    assert_eq!(encrypt.error(), None);
    assert_eq!(encrypt.recovery_key().unwrap().len(), 79);
    assert!(ledgerly_api::is_vault_file(&path).unwrap());
    encrypt.submit_with(&app);
    assert_eq!(encrypt.recovery_key(), None, "the key is shown once");
}

/// Draws `screen` until `busy` says nothing runs on the worker.
fn settle_screen<S: Screen>(screen: &mut S, app: &mut AppCtx, busy: impl Fn(&S) -> bool) {
    for _ in 0..600 {
        let _ = frame(screen, app);
        if !busy(screen) {
            let _ = frame(screen, app);
            if !busy(screen) {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the screen never settled");
}

#[test]
fn the_sheet_screen_previews_imports_and_saves_ledgers_then_the_export_writes_them() {
    // provenance: derived from the sheet below: two rows name existing groups and go in, the
    // third names a group the company does not have and is an exception (row 4 counting the
    // header row as 1).
    let files = tempfile::tempdir().unwrap();
    let path = file(files.path(), false, false);
    let sheet = files.path().join("ledgers.csv");
    std::fs::write(
        &sheet,
        "Name,Group\nRent,Indirect Expenses\nPetty cash,Cash-in-Hand\nOdd one,No Such Group\n",
    )
    .unwrap();
    let mut app = AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(&path).unwrap()).unwrap()),
        company_file: Some(path.clone()),
        ..AppCtx::default()
    };
    let mut screen = SheetImportScreen::default();
    settle_screen(&mut screen, &mut app, SheetImportScreen::is_busy);
    assert_eq!(screen.template_names(), Vec::<String>::new());
    screen.fill(
        SheetKind::Masters,
        "Ledgers",
        sheet.to_str().unwrap(),
        &["Name", "Group"],
    );
    screen.start(SheetJob::Preview, &app);
    settle_screen(&mut screen, &mut app, SheetImportScreen::is_busy);
    let plan = screen
        .preview()
        .unwrap_or_else(|| panic!("{:?}", screen.error()));
    assert_eq!(plan.ledgers.len(), 2);
    assert_eq!(plan.exceptions.len(), 1);
    assert_eq!(plan.exceptions[0].row, 4);

    screen.start(SheetJob::Save, &app);
    settle_screen(&mut screen, &mut app, SheetImportScreen::is_busy);
    assert_eq!(screen.template_names(), ["Ledgers"]);

    screen.start(SheetJob::Import, &app);
    settle_screen(&mut screen, &mut app, SheetImportScreen::is_busy);
    assert_eq!(screen.imported().unwrap().created, 2);

    let mut export = ExportScreen::for_company(&app);
    export.export(&app);
    settle_screen(&mut export, &mut app, ExportScreen::is_busy);
    let done = export
        .summary()
        .unwrap_or_else(|| panic!("{:?}", export.error()));
    assert!(done.masters_path.exists() && done.vouchers_path.exists());
    assert_eq!(
        done.masters_path.parent(),
        Some(files.path().join("Exports").as_path())
    );
    assert_eq!(done.vouchers, 0);
    let masters = std::fs::read_to_string(&done.masters_path).unwrap();
    assert!(masters.contains("Petty cash") && masters.contains("Rent"));
}

#[test]
fn a_mapping_without_a_mandatory_column_says_which() {
    let mut screen = SheetImportScreen::default();
    let app = AppCtx::default();
    screen.fill(
        SheetKind::Transactions,
        "Bank payments",
        "/nonexistent/may.csv",
        &["A", "B", "", "", "", "F", "G"],
    );
    screen.start(SheetJob::Preview, &app);
    assert_eq!(screen.error(), Some("Ledger needs a column."));
}
