//! The user, password, level, security-off and vault password forms of the Users and security
//! screen (S23, mock states `security.user-new`, `user-alter`, `change-password`, `level`,
//! `off-confirm` and `vault-password`), driven by their keys.
//!
//! Sources (read 2026-11-28): users are created with a role, a user name and a password, and are
//! Active or Inactive; a user changes their own password with the old password, then the new one
//! and its confirmation
//! (<https://help.tallysolutions.com/tally-prime/access-control-data-security/manage-users-in-tallyprime/>);
//! a security level has a name, "Basic facilities of", Disallow and Allow lists of access types on
//! facilities, back-dated days and a cut-off date (<https://help.tallysolutions.com/security-levels/>).
//! Switching security control off asks first: our own choice, the pages are silent.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, Event, Key, Modifiers, RawInput, Rect, pos2, vec2};
use ledgerly_api::security::{Access, Facility, Rule};
use ledgerly_api::{Api, Password, VaultSecret};
use ledgerly_app::screens::security::{SecurityForm, SecurityScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, NegativeStockPolicy,
};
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

/// A company with Meera the administrator (signed in) and Ravi, Data Entry.
fn secured(dir: &Path) -> (PathBuf, Api) {
    let path = dir.join("books.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    api.create_user("Ravi", "Data Entry", &Password::new("ravi-pass"))
        .unwrap();
    (path, api)
}

fn app_with(api: Api) -> AppCtx {
    AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn frame(screen: &mut SecurityScreen, app: &mut AppCtx, events: Vec<Event>) {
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

fn settle(screen: &mut SecurityScreen, app: &mut AppCtx) {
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
    panic!("the security screen never settled");
}

/// Presses `key` and waits for whatever it started.
fn key(screen: &mut SecurityScreen, app: &mut AppCtx, key: Key, modifiers: Modifiers) {
    frame(screen, app, vec![press(key, modifiers)]);
    settle(screen, app);
}

/// Runs `job` on the worker and waits for its answer.
fn on_worker<R: Send + 'static>(
    app: &AppCtx,
    job: impl FnOnce(&mut Api) -> R + Send + 'static,
) -> R {
    let mut ticket = app.api.as_ref().unwrap().run(job);
    for _ in 0..600 {
        if let ledgerly_app::worker::Poll::Ready(r) = ticket.poll() {
            return r;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the worker never answered");
}

#[test]
fn the_administrator_creates_alters_and_resets_users_with_their_keys() {
    let dir = tempfile::tempdir().unwrap();
    let (_path, api) = secured(dir.path());
    let mut app = app_with(api);
    let mut screen = SecurityScreen::default();
    settle(&mut screen, &mut app);
    assert_eq!(screen.user_names(), ["Meera", "Ravi"]);

    // Alt+C: a new user; the two passwords must agree.
    key(&mut screen, &mut app, Key::C, Modifiers::ALT);
    assert_eq!(screen.form(), Some(SecurityForm::CreateUser));
    screen.type_user("Anil", "Data Entry", "anil-pass", "anil-pas");
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert!(screen.error().unwrap().contains("not the same"));
    screen.type_user("Anil", "Data Entry", "anil-pass", "anil-pass");
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(screen.form(), None, "{:?}", screen.error());
    assert_eq!(screen.user_names(), ["Meera", "Ravi", "Anil"]);

    // J moves to Ravi; Enter alters him: Auditor, Inactive.
    key(&mut screen, &mut app, Key::J, Modifiers::NONE);
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(
        screen.form(),
        Some(SecurityForm::AlterUser("Ravi".to_owned()))
    );
    screen.type_alter("Auditor", false);
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(screen.form(), None, "{:?}", screen.error());
    let ravi = on_worker(&app, |api| {
        api.users().into_iter().find(|u| u.name == "Ravi").unwrap()
    });
    assert_eq!((ravi.level.as_str(), ravi.active), ("Auditor", false));

    // A new password for Anil, set by the administrator (Ctrl+S on the alter form).
    screen.open_form(SecurityForm::AlterUser("Anil".to_owned()));
    screen.type_new_password("anil-new", "anil-new");
    key(&mut screen, &mut app, Key::S, Modifiers::COMMAND);
    assert_eq!(screen.error(), None);
    let signed = on_worker(&app, |api| {
        api.sign_out();
        let ok = api.sign_in("Anil", &Password::new("anil-new")).is_ok();
        api.sign_out();
        api.sign_in("Meera", &Password::new("admin-pass")).unwrap();
        ok
    });
    assert!(signed, "the new password signs Anil in");

    // Esc on a form goes back to the list without a change.
    screen.open_form(SecurityForm::CreateUser);
    key(&mut screen, &mut app, Key::Escape, Modifiers::NONE);
    assert_eq!(screen.form(), None);
}

#[test]
fn a_level_is_saved_with_its_lists_and_security_goes_off_only_after_yes() {
    let dir = tempfile::tempdir().unwrap();
    let (_path, api) = secured(dir.path());
    let payment = api
        .books()
        .unwrap()
        .value()
        .unwrap()
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let mut app = app_with(api);
    let mut screen = SecurityScreen::default();
    settle(&mut screen, &mut app);

    key(&mut screen, &mut app, Key::L, Modifiers::ALT);
    assert_eq!(screen.form(), Some(SecurityForm::Level(None)));
    screen.type_level("No payments", "Owner", "0", "");
    screen.add_level_line(Access::FullAccess, Facility::VoucherType(payment), false);
    screen.add_level_line(Access::DisplayPrint, Facility::VoucherType(payment), true);
    key(&mut screen, &mut app, Key::A, Modifiers::COMMAND);
    assert_eq!(screen.form(), None, "{:?}", screen.error());
    let level = on_worker(&app, |api| {
        api.security_levels()
            .into_iter()
            .find(|l| l.name == "No payments")
            .unwrap()
    });
    assert_eq!(level.base.as_deref(), Some("Owner"));
    assert_eq!(
        level.disallow,
        [Rule {
            access: Access::FullAccess,
            facility: Facility::VoucherType(payment)
        }]
    );
    assert_eq!(
        level.allow,
        [Rule {
            access: Access::DisplayPrint,
            facility: Facility::VoucherType(payment)
        }]
    );

    // Opening it again shows its lines; Alt+D removes the selected (first) line.
    screen.open_form(SecurityForm::Level(Some("No payments".to_owned())));
    settle(&mut screen, &mut app);
    assert_eq!(screen.level_lines().0.len(), 1);
    key(&mut screen, &mut app, Key::D, Modifiers::ALT);
    assert_eq!(screen.level_lines().0.len(), 0);
    key(&mut screen, &mut app, Key::Escape, Modifiers::NONE);

    // Alt+X asks; Esc keeps security control on; Alt+X then Enter switches it off.
    key(&mut screen, &mut app, Key::X, Modifiers::ALT);
    assert!(screen.asking_security_off());
    key(&mut screen, &mut app, Key::Escape, Modifiers::NONE);
    assert!(!screen.asking_security_off());
    assert_eq!(screen.security_on(), Some(true));
    key(&mut screen, &mut app, Key::X, Modifiers::ALT);
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(screen.security_on(), Some(false), "{:?}", screen.error());
}

#[test]
fn a_user_changes_their_own_password_with_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let (_path, mut api) = secured(dir.path());
    api.sign_out();
    api.sign_in("Ravi", &Password::new("ravi-pass")).unwrap();
    let mut app = app_with(api);
    let mut screen = SecurityScreen::default();
    settle(&mut screen, &mut app);
    key(&mut screen, &mut app, Key::W, Modifiers::ALT);
    assert_eq!(screen.form(), Some(SecurityForm::ChangePassword));
    screen.type_own_password("wrong", "ravi-new", "ravi-new");
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert!(
        screen.error().is_some(),
        "a wrong old password changes nothing"
    );
    screen.type_own_password("ravi-pass", "ravi-new", "ravi-new");
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(screen.form(), None, "{:?}", screen.error());
    let ok = on_worker(&app, |api| {
        api.sign_out();
        api.sign_in("Ravi", &Password::new("ravi-new")).is_ok()
    });
    assert!(ok);
}

#[test]
fn the_vault_password_of_an_encrypted_file_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("books.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    drop(api.encrypt_company("vault-pass").unwrap());
    drop(api);
    let api = ledgerly_api::open_vault(&path, VaultSecret::Password("vault-pass")).unwrap();
    let mut app = app_with(api);
    let mut screen = SecurityScreen::default();
    settle(&mut screen, &mut app);
    key(&mut screen, &mut app, Key::V, Modifiers::ALT);
    assert_eq!(screen.form(), Some(SecurityForm::VaultPassword));
    screen.type_new_password("vault-new", "vault-new");
    key(&mut screen, &mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(screen.form(), None, "{:?}", screen.error());
    drop(app);
    assert!(ledgerly_api::open_vault(&path, VaultSecret::Password("vault-pass")).is_err());
    assert!(ledgerly_api::open_vault(&path, VaultSecret::Password("vault-new")).is_ok());
}

/// The key bar names the open form, as the mock's `.keys .ctx` does (index.html, the `keys` of
/// `SCREENS.security`: "Create user", "Alter user", "Change password", "Security level", "Vault
/// password"), and the users list reports the selected user for the capture flows.
#[test]
fn the_key_bar_names_the_form_and_the_cursor_is_the_selected_user() {
    let dir = tempfile::tempdir().unwrap();
    let (_path, api) = secured(dir.path());
    let mut app = app_with(api);
    let tr = ledgerly_app::i18n::Tr::default();
    let mut screen = SecurityScreen::default();
    settle(&mut screen, &mut app);
    assert_eq!(screen.key_bar_name(&tr), "Users and security");
    assert_eq!(screen.cursor_label(&app).as_deref(), Some("Meera"));
    key(&mut screen, &mut app, Key::J, Modifiers::NONE);
    assert_eq!(screen.cursor_label(&app).as_deref(), Some("Ravi"));
    for (form, name) in [
        (SecurityForm::CreateUser, "Create user"),
        (SecurityForm::AlterUser("Ravi".to_owned()), "Alter user"),
        (SecurityForm::ChangePassword, "Change password"),
        (SecurityForm::Level(None), "Security level"),
        (SecurityForm::VaultPassword, "Vault password"),
    ] {
        screen.open_form(form);
        assert_eq!(screen.key_bar_name(&tr), name);
    }
}
