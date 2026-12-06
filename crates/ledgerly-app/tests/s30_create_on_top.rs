//! Round s30, UX review F-03: Alt+C on a voucher's field opens the master's own create form on
//! top of the voucher, and the field takes the new master.
//!
//! Provenance: behaviour `derived` from the product's help, read 2026-12-05: Alt+C is "To create
//! another master on the fly while creating masters and vouchers"
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>). The mock: "The form opens on
//! top and returns with it selected" (design/mock-v2/index.html).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::accesskit::{Node, TreeUpdate};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_api::Books;
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::Clock;
use time::OffsetDateTime;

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

/// A shell with the sample company open on its Home.
fn open(stem: &str) -> (egui::Context, Shell) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s30_create_on_top");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    drop(ledgerly_sample::create(&path, clock).unwrap());
    let mut welcome = WelcomeScreen::with_clock(clock);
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

fn books(shell: &mut Shell) -> &Books {
    shell.app_ctx_mut().books.as_ref().unwrap()
}

#[test]
fn alt_c_on_a_journal_line_makes_the_ledger_in_its_own_form_and_puts_it_on_the_line() {
    let (ctx, mut shell) = open("journal");
    step(&ctx, &mut shell, press(Key::F7, Modifiers::NONE));
    typed(&ctx, &mut shell, "Festival gifts");
    let tree = step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    assert_eq!(
        focused(&tree),
        ("Name".to_owned(), "Festival gifts".to_owned())
    );
    assert!(
        shows(&tree, "GSTIN") || shows(&tree, "Bill-wise"),
        "the ledger's own form"
    );

    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    typed(&ctx, &mut shell, "Indirect Exp");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    step(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    let tree = until(&ctx, &mut shell, "the line has the ledger", |_, tree| {
        focused(tree).0 == "Amount"
    });
    assert!(shows(&tree, "Festival gifts"));
    let made = books(&mut shell)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Festival gifts")
        .unwrap()
        .clone();
    let group = &books(&mut shell).masters.groups[&made.group.unwrap()];
    assert_eq!(group.name, "Indirect Expenses");
}

#[test]
fn esc_on_the_untouched_form_goes_back_to_the_line_with_its_text() {
    let (ctx, mut shell) = open("esc");
    step(&ctx, &mut shell, press(Key::F7, Modifiers::NONE));
    typed(&ctx, &mut shell, "Festival gifts");
    step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    let tree = step(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
    assert_eq!(
        focused(&tree),
        ("Ledger".to_owned(), "Festival gifts".to_owned())
    );
}

#[test]
fn a_ledger_the_engine_refuses_comes_back_with_what_was_typed() {
    // Two ledgers cannot share a name: the sample has "Depreciation".
    let (ctx, mut shell) = open("refused");
    step(&ctx, &mut shell, press(Key::F7, Modifiers::NONE));
    typed(&ctx, &mut shell, "Depreciation");
    step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    typed(&ctx, &mut shell, "Indirect Exp");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    let tree = step(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    assert!(shows(&tree, "Depreciation"));
    assert!(shows(&tree, "Bill-wise"), "the form is still open");
}

#[test]
fn alt_c_on_an_invoice_item_makes_the_stock_item_and_puts_it_on_the_line() {
    let (ctx, mut shell) = open("item");
    step(&ctx, &mut shell, press(Key::F8, Modifiers::NONE));
    typed(&ctx, &mut shell, "Shree Ganesh");
    let mut tree = step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    for _ in 0..10 {
        if focused(&tree).0.starts_with("Item") {
            break;
        }
        // The party's state is not asked of the books: the place of supply is typed.
        if focused(&tree) == ("Place of supply".to_owned(), String::new()) {
            typed(&ctx, &mut shell, "27");
        }
        tree = step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    }
    assert!(focused(&tree).0.starts_with("Item"), "{:?}", focused(&tree));
    typed(&ctx, &mut shell, "Rain gun");
    let tree = step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    assert_eq!(focused(&tree), ("Name".to_owned(), "Rain gun".to_owned()));
    // Alias, Under, Unit: the unit is the only field it must have.
    for _ in 0..3 {
        step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    }
    typed(&ctx, &mut shell, "Nos");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    step(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    let tree = until(&ctx, &mut shell, "the line has the item", |_, tree| {
        shows(tree, "Rain gun") && focused(tree).0.starts_with("Qty")
    });
    assert!(shows(&tree, "Rain gun"));
    assert!(
        books(&mut shell)
            .masters
            .stock_items
            .values()
            .any(|i| i.name == "Rain gun")
    );
}

/// Every voucher screen, by its key: (key, with Alt).
const VOUCHERS: [(Key, Modifiers); 5] = [
    (Key::F7, Modifiers::NONE),
    (Key::F8, Modifiers::NONE),
    (Key::F7, Modifiers::ALT),
    (Key::F8, Modifiers::ALT),
    (Key::F7, Modifiers::COMMAND),
];

/// egui gives up a field's keyboard when Esc is pressed; a voucher that stays open after the
/// search is cleared takes it back, or everything typed next is lost. Seen in the release build,
/// 2026-12-05.
#[test]
fn esc_that_clears_a_search_leaves_the_keyboard_on_the_field() {
    for (n, (key, with)) in VOUCHERS.into_iter().enumerate() {
        let (ctx, mut shell) = open(&format!("esc_focus_{n}"));
        step(&ctx, &mut shell, press(key, with));
        typed(&ctx, &mut shell, "Sh");
        let before = focused(&typed(&ctx, &mut shell, "r"));
        assert_ne!(before.0, "", "{key:?}: a field has the keyboard");
        let mut after = focused(&step(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE)));
        if after.0.is_empty() {
            // The stock screens ask "discard?" at once; the second Esc closes the question.
            after = focused(&step(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE)));
        }
        assert_eq!(after.0, before.0, "{key:?} {with:?}");
    }
}

/// The same for the question "discard?": Esc closes it and the voucher stays.
#[test]
fn esc_on_the_discard_question_gives_the_keyboard_back_to_the_field() {
    for (key, with) in [(Key::F7, Modifiers::NONE), (Key::F8, Modifiers::NONE)] {
        let (ctx, mut shell) = open(&format!("esc_question_{}", key.name()));
        step(&ctx, &mut shell, press(key, with));
        typed(&ctx, &mut shell, "S");
        let before = focused(&step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE)));
        assert_ne!(before.0, "", "{key:?}: a field has the keyboard");
        let asked = step(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
        assert_ne!(focused(&asked).0, before.0, "{key:?}: the question is open");
        step(&ctx, &mut shell, press(Key::Escape, Modifiers::NONE));
        let after = focused(&step(&ctx, &mut shell, Vec::new()));
        assert_eq!(after.0, before.0, "{key:?}");
    }
}

/// F5 on a sales invoice opens a payment (UX review F-15: "F5 ... on the voucher screen"), as F9
/// opens a purchase there.
#[test]
fn the_payment_key_works_on_an_invoice() {
    let (ctx, mut shell) = open("f5");
    step(&ctx, &mut shell, press(Key::F8, Modifiers::NONE));
    let tree = step(&ctx, &mut shell, press(Key::F5, Modifiers::NONE));
    assert!(shows(&tree, "Payment"), "{:?}", focused(&tree));
    assert_ne!(focused(&tree).0, "Party");
}

/// A payment numbers its particulars from 1 (the account is above them), and a message about a
/// line uses the number the user sees. `observed` wrong in the release build, 2026-12-05.
#[test]
fn a_payment_names_a_line_by_the_number_it_shows() {
    let (ctx, mut shell) = open("line_number");
    step(&ctx, &mut shell, press(Key::F5, Modifiers::NONE));
    typed(&ctx, &mut shell, "Saptagiri");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    // Round s32: the bank account's Mode is required, then its Inst No. and Inst date (blank).
    typed(&ctx, &mut shell, "NEFT");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    typed(&ctx, &mut shell, "Electricity");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    typed(&ctx, &mut shell, "100");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    typed(&ctx, &mut shell, "Depreciation");
    step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
    let tree = step(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    let mut said: Vec<&str> = tree
        .nodes
        .iter()
        .filter_map(|(_, n)| n.value().or_else(|| n.label()))
        .filter(|t| t.contains("incomplete"))
        .collect();
    said.dedup();
    assert_eq!(
        said,
        ["Line 2 is incomplete: it needs both a ledger and an amount"]
    );
}

/// A sale takes its place of supply from the party's state, and typing replaces it; a purchase asks
/// for it. `derived`: a party ledger has a "Place of Supply (for Outwards)"
/// (help.tallysolutions.com/india-gst-creating-party-ledgers-for-gst-tally/); for a purchase
/// "Choose the Place of Supply" (help.tallysolutions.com/gst-purchases-tally/), read 2026-12-05.
/// The sample company's Shree Ganesh Traders has GSTIN 27..., Maharashtra.
#[test]
fn a_sale_takes_the_place_of_supply_from_the_party() {
    let (ctx, mut shell) = open("place");
    for (key, filled) in [(Key::F8, "27 Maharashtra"), (Key::F9, "")] {
        step(&ctx, &mut shell, press(key, Modifiers::NONE));
        typed(&ctx, &mut shell, "Shree Ganesh");
        let mut tree = step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
        // A purchase asks for the supplier's bill number and date first.
        for _ in 0..4 {
            if focused(&tree).0 == "Place of supply" {
                break;
            }
            tree = step(&ctx, &mut shell, press(Key::Enter, Modifiers::NONE));
        }
        assert_eq!(
            focused(&tree),
            ("Place of supply".to_owned(), filled.to_owned()),
            "{key:?}"
        );
        let tree = typed(&ctx, &mut shell, "29");
        assert_eq!(focused(&tree).1, "29", "{key:?}");
    }
}
