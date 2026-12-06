//! The menus leave out voucher entry the signed-in user's level may not create (S23, mock
//! `home.auditor`): the sidebar's Enter rows, the palette's rows and Home's keys.
//!
//! Sources (read 2026-11-28): the security levels page
//! (<https://help.tallysolutions.com/security-levels/>) and the data security FAQ say what a level
//! may do, not how a refused facility looks. Hiding it is our own choice (PARITY-GAPS, DELIBERATE
//! "sources silent"); the API refuses the save either way.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, Key, Modifiers, RawInput, Rect, pos2, vec2};
use ledgerly_api::security::{Access, Facility, Rule, SecurityLevel};
use ledgerly_api::{Api, Password};
use ledgerly_app::keymap::Action;
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::screens::home::shortcut_target;
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, NegativeStockPolicy,
};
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

/// Draws the shell until the hidden kinds are `want`.
fn until_hidden(shell: &mut ledgerly_app::shell::Shell, want: &[BaseVoucherKind]) {
    let ctx = Context::default();
    for _ in 0..300 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0))),
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| shell.show(ui));
        out.drop_without_applying_deltas();
        if ledgerly_app::permits::hidden() == want {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!(
        "hidden kinds stayed {:?}, not {want:?}",
        ledgerly_app::permits::hidden()
    );
}

/// The commands the sidebar's rows and the palette's rows offer.
fn offered() -> (Vec<Action>, Vec<Action>) {
    let commands = |targets: Vec<PaletteTarget>| {
        targets
            .into_iter()
            .filter_map(|t| match t {
                PaletteTarget::Command(a) => Some(a),
                PaletteTarget::Run(_)
                | PaletteTarget::Report(_)
                | PaletteTarget::Master(_)
                | PaletteTarget::Voucher(_)
                | PaletteTarget::Setting(_)
                | PaletteTarget::AiIntent(_)
                | PaletteTarget::Fill(_) => None,
            })
            .collect::<Vec<_>>()
    };
    let sidebar = ledgerly_app::shell::sidebar::visible_groups()
        .into_iter()
        .flat_map(|g| g.entries)
        .map(|e| e.target)
        .collect();
    let keymap = ledgerly_app::keymap::try_classic().unwrap();
    let palette = ledgerly_app::shell::palette_rows(&keymap)
        .into_iter()
        .map(|e| e.target)
        .collect();
    (commands(sidebar), commands(palette))
}

#[test]
fn a_level_without_payments_and_the_auditor_see_no_entry_they_may_not_make() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("books.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    let payment = api
        .books()
        .unwrap()
        .value()
        .unwrap()
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment && t.active)
        .unwrap()
        .id;
    api.save_security_level(&SecurityLevel {
        name: "No payments".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![Rule {
            access: Access::FullAccess,
            facility: Facility::VoucherType(payment),
        }],
        allow: Vec::new(),
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api.create_user("Ravi", "No payments", &Password::new("ravi-pass"))
        .unwrap();
    api.create_user("Kavya", "Auditor", &Password::new("kavya-pass"))
        .unwrap();
    api.sign_out();
    api.sign_in("Ravi", &Password::new("ravi-pass")).unwrap();

    // Before any company is open nothing is hidden.
    assert_eq!(ledgerly_app::permits::hidden(), []);
    let (sidebar, palette) = offered();
    assert!(sidebar.contains(&Action::NewPayment));
    assert!(palette.contains(&Action::NewPayment));

    let mut shell =
        ledgerly_app::shell::Shell::new(Box::new(ledgerly_app::shell::GatewayScreen::new()));
    shell.app_ctx_mut().api = Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap());
    until_hidden(&mut shell, &[BaseVoucherKind::Payment]);
    let (sidebar, palette) = offered();
    assert!(!sidebar.contains(&Action::NewPayment), "{sidebar:?}");
    assert!(!palette.contains(&Action::NewPayment), "{palette:?}");
    assert!(sidebar.contains(&Action::NewReceipt), "{sidebar:?}");
    assert!(palette.contains(&Action::NewSales), "{palette:?}");
    assert_eq!(shortcut_target(Key::F5, Modifiers::NONE), None);
    assert!(shortcut_target(Key::F6, Modifiers::NONE).is_some());

    // The Auditor may create nothing: every voucher the menus enter is left out.
    let mut ticket = shell.app_ctx_mut().api.as_ref().unwrap().run(|api| {
        api.sign_out();
        api.sign_in("Kavya", &Password::new("kavya-pass")).is_ok()
    });
    let signed = loop {
        if let ledgerly_app::worker::Poll::Ready(ok) = ticket.poll() {
            break ok;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(signed);
    ledgerly_app::shell::submit::note_changed();
    until_hidden(
        &mut shell,
        &[
            BaseVoucherKind::Sales,
            BaseVoucherKind::Purchase,
            BaseVoucherKind::Receipt,
            BaseVoucherKind::Payment,
            BaseVoucherKind::Contra,
            BaseVoucherKind::Journal,
            BaseVoucherKind::CreditNote,
            BaseVoucherKind::DebitNote,
        ],
    );
    let (sidebar, palette) = offered();
    for action in [
        Action::NewSales,
        Action::NewPurchase,
        Action::NewReceipt,
        Action::NewPayment,
        Action::NewContra,
        Action::NewJournal,
        Action::NewCreditNote,
        Action::NewDebitNote,
    ] {
        assert!(!sidebar.contains(&action), "{action:?} in {sidebar:?}");
        assert!(!palette.contains(&action), "{action:?} in {palette:?}");
    }
    for key in [Key::F8, Key::F5, Key::F6, Key::F9] {
        assert_eq!(shortcut_target(key, Modifiers::NONE), None, "{key:?}");
    }
    assert!(
        shortcut_target(Key::D, Modifiers::NONE).is_some(),
        "the day book stays"
    );
}
