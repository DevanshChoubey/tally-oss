//! Round s110: Alt+C on a voucher's godown box and on a stock note's party opens the master's own
//! form on top of the voucher, and the field takes the new master.
//!
//! Provenance: behaviour `derived` from the product's help, read 2026-12-05: Alt+C is "To create
//! another master on the fly while creating masters and vouchers"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>). One egui Context per test:
//! the keyboard's place lives in it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::accesskit::{Node, TreeUpdate};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_api::{Api, Books, Command};
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::{Clock, GodownId};
use ledgerly_model::{Features, Godown, ReservedGroup, TaxLedgerKind, Unit, UnitKind};
use s23_fixture::{
    CGST, KA_BUYER, MAIN, SALES, SGST, UNIT, company, ok, party, plain, tax, widget,
};
use time::OffsetDateTime;

const CLOCK: Clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);

fn press(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

fn frame(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) -> TreeUpdate {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui| shell.show(ui));
    let tree = out.platform_output.accesskit_update.take().unwrap();
    out.drop_without_applying_deltas();
    tree
}

/// `events` in one frame, then three quiet ones; the last frame's tree.
fn step(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) -> TreeUpdate {
    frame(ctx, shell, events);
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new())
}

fn typed(ctx: &egui::Context, shell: &mut Shell, text: &str) -> TreeUpdate {
    step(ctx, shell, vec![Event::Text(text.to_owned())])
}

/// The field with the keyboard: its name and what it holds.
fn focused(tree: &TreeUpdate) -> (String, String) {
    tree.nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .map_or_default(|(_, n): &(_, Node)| {
            (
                n.label().unwrap_or_default().to_owned(),
                n.value().unwrap_or_default().to_owned(),
            )
        })
}

/// Whether the tree shows `text`, as a label or a value.
fn shows(tree: &TreeUpdate, text: &str) -> bool {
    tree.nodes
        .iter()
        .any(|(_, n)| n.label() == Some(text) || n.value() == Some(text))
}

fn until(
    ctx: &egui::Context,
    shell: &mut Shell,
    what: &str,
    done: impl Fn(&mut Shell, &TreeUpdate) -> bool,
) -> TreeUpdate {
    let start = Instant::now();
    loop {
        let tree = frame(ctx, shell, Vec::new());
        if done(shell, &tree) {
            return tree;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "did not happen within 20 seconds: {what}; keyboard on {:?}, notice {:?}",
            focused(&tree),
            shell.notice()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The path of the company file `stem`, not there yet.
fn file(stem: &str) -> PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s110_create_on_top");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    path
}

/// A shell with the company of `path` open on its Home.
fn open(path: &std::path::Path) -> (egui::Context, Shell) {
    let mut welcome = WelcomeScreen::with_clock(CLOCK);
    welcome.set_open_path(path.to_string_lossy());
    welcome.start_open();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut shell = Shell::new(Box::new(welcome));
    until(&ctx, &mut shell, "the company opens", |s, _| {
        s.app_ctx_mut().books.is_some()
    });
    (ctx, shell)
}

/// A company with the Godowns feature on or off, a buyer, the Widget item and two godowns, so its
/// vouchers ask for a godown.
fn godown_company(stem: &str, feature_on: bool) -> (egui::Context, Shell) {
    let path = file(stem);
    let mut company = company();
    company.features = Features {
        gst: true,
        inventory: true,
        godowns: feature_on,
        ..Features::default()
    };
    // With its predefined ledgers, as the app makes a company: one without them is upgraded when
    // it is opened, and then opens on Backups and updates to say so.
    let mut api = ok(Api::create_company(&path, &company, CLOCK));
    for ledger in [
        party(
            KA_BUYER,
            "Ka Buyer",
            ReservedGroup::SundryDebtors,
            "29FGHIJ5678K1Z",
            29,
        ),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
    ] {
        ok(api.execute(Command::CreateLedger(ledger)));
    }
    ok(api.execute(Command::CreateUnit(Unit {
        id: UNIT,
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    })));
    ok(api.execute(Command::CreateStockItem(widget())));
    ok(api.execute(Command::CreateGodown(Godown {
        id: GodownId(MAIN.0 + 1),
        name: "Store Room".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    drop(api);
    open(&path)
}

fn books(shell: &mut Shell) -> &Books {
    shell.app_ctx_mut().books.as_ref().unwrap()
}

/// Enter until the field called `name` has the keyboard.
fn enter_to(ctx: &egui::Context, shell: &mut Shell, name: &str) {
    let mut tree = step(ctx, shell, Vec::new());
    for _ in 0..12 {
        if focused(&tree).0.starts_with(name) {
            return;
        }
        // The party's state is not asked of the books: the place of supply is typed.
        if focused(&tree) == ("Place of supply".to_owned(), String::new()) {
            typed(ctx, shell, "27");
        }
        if focused(&tree) == ("Sales ledger".to_owned(), String::new()) {
            typed(ctx, shell, "Sales");
        }
        tree = step(ctx, shell, press(Key::Enter, Modifiers::NONE));
    }
    panic!("{name} never had the keyboard: {:?}", focused(&tree));
}

/// Types a new godown's name, makes it with Alt+C and Ctrl+A, and checks the field after the
/// godown ("Qty" on a journal line, "Quantity 1" in an invoice allocation) has the keyboard.
fn makes_godown(ctx: &egui::Context, shell: &mut Shell, name: &str) {
    typed(ctx, shell, name);
    let tree = step(ctx, shell, press(Key::C, Modifiers::ALT));
    assert_eq!(focused(&tree), ("Name".to_owned(), name.to_owned()));
    step(ctx, shell, press(Key::A, Modifiers::COMMAND));
    let tree = until(ctx, shell, "the voucher has the godown", |_, tree| {
        shows(tree, name) && focused(tree).0.starts_with('Q')
    });
    assert!(shows(&tree, name));
    let made = books(shell)
        .masters
        .godowns
        .values()
        .filter(|g| g.name == name)
        .count();
    assert_eq!(made, 1);
}

#[test]
fn alt_c_on_a_delivery_notes_party_makes_the_ledger_and_puts_it_on_the_note() {
    let path = file("note_party");
    drop(ledgerly_sample::create(&path, CLOCK).unwrap());
    let (ctx, mut shell) = open(&path);
    step(&ctx, &mut shell, press(Key::F8, Modifiers::ALT));
    enter_to(&ctx, &mut shell, "Party");
    typed(&ctx, &mut shell, "Kaveri Drip Works");
    let tree = step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    assert_eq!(
        focused(&tree),
        ("Name".to_owned(), "Kaveri Drip Works".to_owned())
    );
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    typed(&ctx, &mut shell, "Sundry Debt");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    step(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    let tree = until(&ctx, &mut shell, "the note has the party", |_, tree| {
        shows(tree, "Kaveri Drip Works") && !matches!(focused(tree).0.as_str(), "" | "Party")
    });
    assert!(shows(&tree, "Kaveri Drip Works"));
    let made = books(&mut shell)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Kaveri Drip Works")
        .unwrap()
        .clone();
    let group = &books(&mut shell).masters.groups[&made.group.unwrap()];
    assert_eq!(group.name, "Sundry Debtors");
}

#[test]
fn alt_c_on_a_stock_journals_godown_makes_the_godown_and_puts_it_on_the_line() {
    let (ctx, mut shell) = godown_company("journal_godown", true);
    step(&ctx, &mut shell, press(Key::F7, Modifiers::ALT));
    typed(&ctx, &mut shell, "Widget");
    enter_to(&ctx, &mut shell, "Godown");
    makes_godown(&ctx, &mut shell, "Site office");
}

#[test]
fn alt_c_on_an_invoice_lines_godown_makes_the_godown_and_puts_it_on_the_allocation() {
    let (ctx, mut shell) = godown_company("invoice_godown", true);
    step(&ctx, &mut shell, press(Key::F8, Modifiers::NONE));
    typed(&ctx, &mut shell, "Ka Buyer");
    enter_to(&ctx, &mut shell, "Item");
    typed(&ctx, &mut shell, "Widget");
    enter_to(&ctx, &mut shell, "Godown");
    makes_godown(&ctx, &mut shell, "Site office");
}

#[test]
fn a_company_without_the_godowns_feature_is_told_so_and_keeps_what_was_typed() {
    let (ctx, mut shell) = godown_company("feature_off", false);
    step(&ctx, &mut shell, press(Key::F7, Modifiers::ALT));
    typed(&ctx, &mut shell, "Widget");
    enter_to(&ctx, &mut shell, "Godown");
    typed(&ctx, &mut shell, "Site office");
    let tree = step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    assert!(shows(&tree, "Site office"), "the text stays");
    assert!(focused(&tree).0 != "Name", "no form is open");
    assert!(
        books(&mut shell)
            .masters
            .godowns
            .values()
            .all(|g| g.name != "Site office")
    );
}
