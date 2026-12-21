//! Round s110: a stock item's GST rate, taxability and the date they apply from, entered on its
//! form (the trader report's bug 4: an item made in the app could not be sold with GST).
//!
//! Expected values are derived. CGST Act s.8 and s.12: the tax on goods is worked at the rate in
//! force at the time of supply; CGST Act s.9 and the state Act split an intra-state rate in two
//! equal halves. The sample company and its customer Shree Ganesh Traders are both in Maharashtra
//! (27), so every sale here is intra-state.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::accesskit::{Node, TreeUpdate};
use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::masters::{
    ItemGstRow, MasterDraft, MasterError, MasterKind, MasterRef, MastersScreen, StockItemDraft,
};
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::{Clock, Date, Decimal, FinancialYear, Outcome, Paise, Rate, StockItemId};
use ledgerly_model::{BaseVoucherKind, Books, GstHistory, MasterSnapshot, StockItem, Taxability};
use time::OffsetDateTime;
use time::macros::date;

// ---- the books, without a screen ----------------------------------------------------------------

fn sample(name: &str) -> (Api, Books) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn row(from: &str, taxability: Taxability, rate: &str) -> ItemGstRow {
    ItemGstRow {
        from: from.to_owned(),
        taxability,
        rate_percent: rate.to_owned(),
        stored: false,
    }
}

fn entry(from: Date, taxability: Taxability, rate: Option<i64>) -> GstHistory {
    GstHistory {
        effective_from: from,
        taxability,
        rate_percent: rate.map(|r| Rate(Decimal::from(r))),
    }
}

fn lamp(books: &Books, gst: Vec<ItemGstRow>) -> StockItemDraft {
    let nos = books
        .masters
        .units
        .values()
        .find(|u| u.symbol == "nos")
        .unwrap()
        .id;
    StockItemDraft {
        name: "Table Lamp".to_owned(),
        unit: Some(nos),
        hsn: "94051090".to_owned(),
        gst,
        ..StockItemDraft::default()
    }
}

fn built(
    draft: &MasterDraft,
    books: &Books,
    editing: Option<u64>,
) -> Result<StockItem, MasterError> {
    let MasterSnapshot::StockItem(item) = draft.build(books, editing)? else {
        panic!("not a stock item");
    };
    Ok(item)
}

/// The books once `item` is created, and its id.
fn create(api: &mut Api, item: StockItem) -> (Books, StockItemId) {
    let name = item.name.clone();
    let made = api.execute(Command::CreateStockItem(item)).unwrap();
    assert!(matches!(made, Outcome::Value(_)), "{made:?}");
    let books = api.books().unwrap().value().unwrap();
    let id = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .unwrap()
        .id;
    (books, id)
}

fn alter(api: &mut Api, item: StockItem) -> Books {
    let made = api.execute(Command::AlterStockItem(item)).unwrap();
    assert!(matches!(made, Outcome::Value(_)), "{made:?}");
    api.books().unwrap().value().unwrap()
}

/// The invoice value and the tax heads of a sale of 2 at Rs 500.00 to Shree Ganesh on `on`.
fn sale(api: &Api, books: &Books, item: StockItemId, on: Date) -> (Paise, Vec<(String, Paise)>) {
    let m = &books.masters;
    let id = m
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Outcome::Value(mut s) = ItemInvoiceScreen::open(books, id, fy, on).unwrap() else {
        panic!("the sales type is entered on this screen");
    };
    let ledger = |name: &str| m.ledgers.values().find(|l| l.name == name).unwrap().id;
    let d = s.draft_mut();
    d.party = Some(ledger("Shree Ganesh Traders"));
    d.account = Some(ledger("Sales"));
    "27".clone_into(&mut d.place_text);
    d.rows[0].item = Some(item);
    "2".clone_into(&mut d.rows[0].qty_text);
    "500".clone_into(&mut d.rows[0].rate_text);
    let voucher = s.draft().build_voucher(m, fy).unwrap();
    match api.invoice_gst(&voucher).unwrap() {
        Outcome::Value(gst) => (
            gst.invoice_total,
            gst.rate_rows
                .iter()
                .map(|r| (r.head.clone(), r.amount))
                .collect(),
        ),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn halves(each: i64) -> Vec<(String, Paise)> {
    vec![
        ("CGST".to_owned(), Paise::new(each)),
        ("SGST".to_owned(), Paise::new(each)),
    ]
}

#[test]
fn an_item_made_with_a_rate_is_sold_with_gst() {
    let (mut api, books) = sample("s110_item_rate.ledgerly");
    let draft = MasterDraft::StockItem(lamp(
        &books,
        vec![
            row("01-04-2026", Taxability::Taxable, "18"),
            ItemGstRow::default(),
        ],
    ));
    let item = built(&draft, &books, None).unwrap();
    // The blank row under the typed one is left out.
    assert_eq!(
        item.gst_history,
        [entry(date!(2026 - 04 - 01), Taxability::Taxable, Some(18))]
    );
    let (books, id) = create(&mut api, item);
    // 2 x 500.00 = 1,000.00; 18% = 180.00, CGST 90.00 and SGST 90.00; 1,180.00 in all.
    assert_eq!(
        sale(&api, &books, id, date!(2026 - 11 - 10)),
        (Paise::new(118_000), halves(9_000))
    );
}

#[test]
fn a_changed_rate_is_a_new_dated_row_and_an_older_sale_keeps_its_rate() {
    let (mut api, books) = sample("s110_item_rate_change.ledgerly");
    let first = MasterDraft::StockItem(lamp(
        &books,
        vec![row("01-04-2026", Taxability::Taxable, "18")],
    ));
    let (books, id) = create(&mut api, built(&first, &books, None).unwrap());
    let stored = MasterSnapshot::StockItem(books.masters.stock_items[&id].clone());
    let Outcome::Value(MasterDraft::StockItem(mut d)) = MasterDraft::from_existing(&stored) else {
        panic!("no item form");
    };
    // The history is on the form.
    assert_eq!(
        d.gst,
        [ItemGstRow {
            stored: true,
            ..row("01-04-2026", Taxability::Taxable, "18")
        }]
    );
    // A new figure in the old row would change past vouchers: refused.
    let mut edited = d.clone();
    "5".clone_into(&mut edited.gst[0].rate_percent);
    assert!(matches!(
        built(&MasterDraft::StockItem(edited.clone()), &books, Some(id.0)),
        Err(MasterError::Invalid { ref field, .. }) if field == "GST rate"
    ));
    // Turning on "Correct a past entry" lets a mistake be put right.
    edited.gst_correcting = true;
    let corrected = built(&MasterDraft::StockItem(edited), &books, Some(id.0)).unwrap();
    assert_eq!(
        corrected.gst_history,
        [entry(date!(2026 - 04 - 01), Taxability::Taxable, Some(5))]
    );
    // The changed rate as a row of its own.
    d.gst.push(row("01-11-2026", Taxability::Taxable, "5"));
    let changed = built(&MasterDraft::StockItem(d), &books, Some(id.0)).unwrap();
    assert_eq!(
        changed.gst_history,
        [
            entry(date!(2026 - 04 - 01), Taxability::Taxable, Some(18)),
            entry(date!(2026 - 11 - 01), Taxability::Taxable, Some(5)),
        ]
    );
    let books = alter(&mut api, changed);
    // On 31 October 18% is in force: 1,000.00 + 90.00 + 90.00 = 1,180.00.
    assert_eq!(
        sale(&api, &books, id, date!(2026 - 10 - 31)),
        (Paise::new(118_000), halves(9_000))
    );
    // On 1 November 5% is: 1,000.00 + 25.00 + 25.00 = 1,050.00.
    assert_eq!(
        sale(&api, &books, id, date!(2026 - 11 - 01)),
        (Paise::new(105_000), halves(2_500))
    );
}

#[test]
fn an_item_saved_without_a_rate_can_be_made_exempt() {
    // The report's Loose Rice: it came in with no taxability, and nothing could set one.
    let (mut api, books) = sample("s110_item_exempt.ledgerly");
    let bare = MasterDraft::StockItem(lamp(&books, Vec::new()));
    let (books, id) = create(&mut api, built(&bare, &books, None).unwrap());
    let stored = MasterSnapshot::StockItem(books.masters.stock_items[&id].clone());
    let Outcome::Value(MasterDraft::StockItem(mut d)) = MasterDraft::from_existing(&stored) else {
        panic!("no item form");
    };
    d.gst.push(row("01-04-2026", Taxability::Exempt, ""));
    let item = built(&MasterDraft::StockItem(d), &books, Some(id.0)).unwrap();
    assert_eq!(
        item.gst_history,
        [entry(date!(2026 - 04 - 01), Taxability::Exempt, None)]
    );
    let books = alter(&mut api, item);
    // An exempt supply bears no tax: 2 x 500.00 = 1,000.00.
    let (total, heads) = sale(&api, &books, id, date!(2026 - 11 - 10));
    assert_eq!(total, Paise::new(100_000));
    assert!(heads.iter().all(|(_, a)| a.is_zero()), "{heads:?}");
}

#[test]
fn half_a_row_is_refused_by_name() {
    let (_api, books) = sample("s110_item_half_row.ledgerly");
    for (rows, says) in [
        (vec![row("", Taxability::Taxable, "18")], "date"),
        (vec![row("", Taxability::Exempt, "")], "date"),
        (vec![row("01-04-2026", Taxability::Taxable, "")], "no rate"),
        (
            vec![row("01-04-2026", Taxability::Taxable, "0")],
            "Nil rated",
        ),
        (
            vec![row("01-04-2026", Taxability::Exempt, "18")],
            "not taxable",
        ),
        (vec![row("01-04", Taxability::Taxable, "18")], "no year"),
        (
            vec![
                row("01-04-2026", Taxability::Taxable, "18"),
                row("1/4/2026", Taxability::Taxable, "5"),
            ],
            "twice",
        ),
        (
            vec![row("01-04-2026", Taxability::Taxable, "101")],
            "0 to 100",
        ),
    ] {
        let draft = MasterDraft::StockItem(lamp(&books, rows.clone()));
        let Err(MasterError::Invalid { field, reason }) = built(&draft, &books, None) else {
            panic!("{rows:?} was taken");
        };
        assert_eq!(field, "GST rate");
        assert!(reason.contains(says), "{rows:?}: {reason}");
    }
}

// ---- by keys, in the shell ----------------------------------------------------------------------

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

fn step(ctx: &egui::Context, shell: &mut Shell, events: Vec<Event>) -> TreeUpdate {
    frame(ctx, shell, events);
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new());
    frame(ctx, shell, Vec::new())
}

fn enter(ctx: &egui::Context, shell: &mut Shell) -> TreeUpdate {
    step(ctx, shell, press(Key::Enter, Modifiers::NONE))
}

fn typed(ctx: &egui::Context, shell: &mut Shell, text: &str) -> TreeUpdate {
    step(ctx, shell, vec![Event::Text(text.to_owned())])
}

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

fn until(
    ctx: &egui::Context,
    shell: &mut Shell,
    what: &str,
    done: impl Fn(&mut Shell, &TreeUpdate) -> bool,
) {
    let start = Instant::now();
    loop {
        let tree = frame(ctx, shell, Vec::new());
        if done(shell, &tree) {
            return;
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

/// Presses Enter until the keyboard is on the field `label`.
fn enter_to(ctx: &egui::Context, shell: &mut Shell, label: &str) {
    for _ in 0..15 {
        let tree = enter(ctx, shell);
        if focused(&tree).0 == label {
            return;
        }
    }
    panic!("Enter never reached {label}");
}

// derived: Alt+C on an invoice's item opens the same form, so the rate typed there is saved with
// the new item, and the item comes back on the line.
#[test]
fn alt_c_on_an_invoice_line_makes_an_item_with_its_gst_rate() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s110_item_alt_c.ledgerly");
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
    step(&ctx, &mut shell, press(Key::F8, Modifiers::NONE));
    typed(&ctx, &mut shell, "Shree Ganesh");
    let mut tree = enter(&ctx, &mut shell);
    for _ in 0..10 {
        if focused(&tree).0.starts_with("Item") {
            break;
        }
        // The party's state is not asked of the books: the place of supply is typed.
        if focused(&tree) == ("Place of supply".to_owned(), String::new()) {
            typed(&ctx, &mut shell, "27");
        }
        tree = enter(&ctx, &mut shell);
    }
    typed(&ctx, &mut shell, "Table Lamp");
    let tree = step(&ctx, &mut shell, press(Key::C, Modifiers::ALT));
    assert_eq!(focused(&tree), ("Name".to_owned(), "Table Lamp".to_owned()));
    enter_to(&ctx, &mut shell, "Unit");
    typed(&ctx, &mut shell, "Nos");
    enter_to(&ctx, &mut shell, "Applicable From");
    typed(&ctx, &mut shell, "01-04-2026");
    enter_to(&ctx, &mut shell, "GST rate %");
    typed(&ctx, &mut shell, "18");
    step(&ctx, &mut shell, press(Key::A, Modifiers::COMMAND));
    until(&ctx, &mut shell, "the line has the item", |_, tree| {
        focused(tree).0.starts_with("Qty")
    });
    let books = shell.app_ctx_mut().books.as_ref().unwrap();
    let made = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Table Lamp")
        .unwrap();
    assert_eq!(
        made.gst_history,
        [entry(date!(2026 - 04 - 01), Taxability::Taxable, Some(18))]
    );
}

// derived: an altered item shows its saved entries as text and one blank row to type in; with
// "Correct a past entry" on, the saved entry has its two one-line cells as well.
#[test]
fn saved_entries_are_shown_and_typed_in_only_when_correcting() {
    let (_api, books) = sample("s110_item_history_shown.ledgerly");
    let id = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "Hand sprayer 16 L")
        .unwrap()
        .id;
    let mut app = ledgerly_app::AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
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
    };
    let mut screen = MastersScreen::with_kind(MasterKind::StockItem);
    screen.select(MasterRef {
        kind: MasterKind::StockItem,
        id: id.0,
    });
    screen.begin_alter(&books).unwrap();
    let ctx = egui::Context::default();
    let mut lines = |screen: &mut MastersScreen| {
        for _ in 0..2 {
            let out = ctx.run_ui(RawInput::default(), |ui| {
                let _stay = ledgerly_app::Screen::ui(screen, ui, &mut app);
            });
            out.drop_without_applying_deltas();
        }
        ledgerly_app::screens::masters::line_ids(&ctx).len()
    };
    let locked = lines(&mut screen);
    let Some(MasterDraft::StockItem(d)) = screen.draft_mut() else {
        panic!("no item form");
    };
    // The sample gives the sprayer 5% from the start of its year, 1 April 2026.
    assert_eq!(d.gst.len(), 1);
    assert_eq!(
        (d.gst[0].from.as_str(), d.gst[0].stored),
        ("01-04-2026", true)
    );
    d.gst_correcting = true;
    assert_eq!(lines(&mut screen), locked + 2);
}
