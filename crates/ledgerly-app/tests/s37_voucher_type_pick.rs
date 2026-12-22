//! Round s37: a key that enters a kind of voucher lists the company's active types of that kind
//! when there is more than one, and F10 (Other Vouchers) lists every active type.
//!
//! Sources, both read 2026-12-06:
//! - help.tallysolutions.com/point-of-sale-tally/: "Alt+G (Go To) > Create Voucher > F8 (Sales) >
//!   select the POS voucher type".
//! - help.tallysolutions.com/inventory-entry-tally/: "Create Voucher > press F10 (Other Vouchers) >
//!   type or select the Stock Journal voucher class".
//!
//! Neither page says when the list appears, what F10 lists or in what order. Ours (round s37
//! brief): a kind with one active type opens it at once, as before; with more, the list of that
//! kind's types; F10 lists every active type; rows in the order the types were created. Mock
//! states `voucher-type-pick.sales` and `voucher-type-pick.other`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Command};
use ledgerly_app::i18n::Tr;
use ledgerly_app::keymap::{Chord, classic, standard};
use ledgerly_app::palette::PaletteTarget;
use ledgerly_app::shell::sidebar::screen_for;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, VoucherType};
use time::OffsetDateTime;

fn sample(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

fn ctx(books: &Books) -> AppCtx {
    AppCtx {
        tr: Tr::default(),
        books: Some(books.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    }
}

/// A second active type of `base`, copied from the first, called `name`, with its own prefix so
/// a sales-side type keeps rule 46(b)'s serial numbering apart from the first type's.
fn add_type(api: &mut Api, base: BaseVoucherKind, name: &str, prefix: &str) {
    let b = books(api);
    let first = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base && t.active)
        .unwrap()
        .clone();
    let mut copy = VoucherType {
        id: VoucherTypeId(0),
        name: name.to_owned(),
        tally: None,
        ..first
    };
    prefix.clone_into(&mut copy.numbering.prefix);
    let _created = api
        .execute(Command::CreateVoucherType(copy))
        .unwrap()
        .value()
        .unwrap();
}

/// One frame of `s` with `events`, returning what the screen asked for.
fn frame(s: &mut Box<dyn Screen>, app: &mut AppCtx, events: Vec<Event>) -> ScreenAction {
    let egui_ctx = egui::Context::default();
    let mut action = ScreenAction::Stay;
    let out = egui_ctx.run_ui(
        RawInput {
            events,
            ..RawInput::default()
        },
        |ui| {
            // egui may run the frame twice: what the first run asked for stands.
            let said = s.ui(ui, app);
            if matches!(action, ScreenAction::Stay) {
                action = said;
            }
        },
    );
    out.drop_without_applying_deltas();
    action
}

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn title(s: &dyn Screen) -> String {
    s.title(&Tr::default())
}

#[test]
fn f8_opens_the_only_sales_type_and_lists_them_once_there_are_two() {
    let mut api = sample("s37_vtp_list.ledgerly");
    let one = books(&api);
    let opened = screen_for(
        &PaletteTarget::Command(ledgerly_app::keymap::Action::NewSales),
        &ctx(&one),
    )
    .unwrap();
    let invoice_title = title(opened.as_ref());
    assert!(invoice_title.contains("Sales"), "{invoice_title}");
    add_type(&mut api, BaseVoucherKind::Sales, "Cash Sales", "CS/");
    let two = books(&api);
    let app = ctx(&two);
    let list = screen_for(
        &PaletteTarget::Command(ledgerly_app::keymap::Action::NewSales),
        &app,
    )
    .unwrap();
    assert_eq!(title(list.as_ref()), "Select voucher type");
    // The cursor starts on the first type, in the order the types were created.
    assert_eq!(list.cursor_label(&app).as_deref(), Some("Sales"));
}

#[test]
fn picking_a_type_opens_a_new_voucher_of_that_type_in_the_list_s_place() {
    let mut api = sample("s37_vtp_pick.ledgerly");
    add_type(&mut api, BaseVoucherKind::Sales, "Cash Sales", "CS/");
    let b = books(&api);
    let mut app = ctx(&b);
    let mut list = screen_for(
        &PaletteTarget::Command(ledgerly_app::keymap::Action::NewSales),
        &app,
    )
    .unwrap();
    let _stay = frame(&mut list, &mut app, vec![key(Key::ArrowDown)]);
    assert_eq!(list.cursor_label(&app).as_deref(), Some("Cash Sales"));
    match frame(&mut list, &mut app, vec![key(Key::Enter)]) {
        ScreenAction::Replace(voucher) => {
            let t = title(voucher.as_ref());
            assert!(t.contains("Cash Sales"), "{t}");
        }
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("Enter did not open the voucher")
        }
    }
}

#[test]
fn typing_narrows_the_list_to_the_types_whose_name_holds_it() {
    let mut api = sample("s37_vtp_type.ledgerly");
    add_type(&mut api, BaseVoucherKind::Payment, "Petty Cash Payment", "");
    let b = books(&api);
    let mut app = ctx(&b);
    let mut list = screen_for(
        &PaletteTarget::Command(ledgerly_app::keymap::Action::NewPayment),
        &app,
    )
    .unwrap();
    let _stay = frame(&mut list, &mut app, vec![Event::Text("petty".to_owned())]);
    assert_eq!(
        list.cursor_label(&app).as_deref(),
        Some("Petty Cash Payment")
    );
    match frame(&mut list, &mut app, vec![key(Key::Enter)]) {
        ScreenAction::Replace(voucher) => {
            let t = title(voucher.as_ref());
            assert!(t.contains("Petty Cash Payment"), "{t}");
        }
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("Enter did not open the voucher")
        }
    }
}

#[test]
fn f10_is_other_vouchers_listing_every_active_type() {
    let mut api = sample("s37_vtp_other.ledgerly");
    add_type(
        &mut api,
        BaseVoucherKind::StockJournal,
        "Stock Transfer",
        "",
    );
    let b = books(&api);
    let app = ctx(&b);
    for km in [classic(), standard()] {
        let action = km.action_for(Chord::key(Key::F10));
        let Some(action) = action else {
            panic!("F10 is not bound in {}", km.name());
        };
        let list = screen_for(&PaletteTarget::Command(action), &app).unwrap();
        assert_eq!(title(list.as_ref()), "Other Vouchers");
        assert_eq!(list.cursor_label(&app).as_deref(), Some(first_active(&b)));
    }
}

/// The first active type, by id: the order the types were created.
fn first_active(b: &Books) -> &str {
    b.masters
        .voucher_types
        .values()
        .find(|t| t.active)
        .map(|t| t.name.as_str())
        .unwrap()
}

#[test]
fn text_typed_into_another_field_does_not_narrow_the_list() {
    // derived: the palette and the top bar's search are drawn before the screen and keep their
    // own text; letters typed there are not the list's (round s37 review).
    let mut api = sample("s37_vtp_focus.ledgerly");
    add_type(&mut api, BaseVoucherKind::Payment, "Petty Cash Payment", "");
    let b = books(&api);
    let mut app = ctx(&b);
    let mut list = screen_for(
        &PaletteTarget::Command(ledgerly_app::keymap::Action::NewPayment),
        &app,
    )
    .unwrap();
    let egui_ctx = egui::Context::default();
    let mut other = String::new();
    for events in [Vec::new(), vec![Event::Text("petty".to_owned())]] {
        let out = egui_ctx.run_ui(
            RawInput {
                events,
                ..RawInput::default()
            },
            |ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut other));
                field.request_focus();
                let _stay = list.ui(ui, &mut app);
            },
        );
        out.drop_without_applying_deltas();
    }
    assert_eq!(other, "petty");
    assert_eq!(list.cursor_label(&app).as_deref(), Some("Payment"));
}
