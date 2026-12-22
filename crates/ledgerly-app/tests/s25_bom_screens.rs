//! Round s25: the Bill of materials screen (mock `bom.*`) and the stock journal used for
//! manufacturing (mock `stock-journal.manufacture*`).
//!
//! Sources, read 2026-11-29: the manage inventory in manufacturing page
//! (<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>): a BOM has a Name
//! of BOM, a Unit of manufacture and lines of item, godown, Type of Item, quantity and Rate (%);
//! the manufacturing journal page (<https://help.tallysolutions.com/manufacturing-journal/>):
//! Ctrl+H (Change Mode) > Use for Manufacturing Journal; Name of Product, Name of BOM, Godown and
//! Quantity, the BOM's components filled and their rates entered; the release 4.9 manufacturing
//! journal voucher page: Effective Cost = Cost of Components + additional cost; the release 6.3
//! page: Amount = Effective Cost x % of Cost Allocation, and the primary item takes the rest.
//! Expected figures are derived by hand next to each one. All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::RawInput;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::bom::{BomField, BomNotice, BomScreen};
use ledgerly_app::screens::stock_journal::manufacture::{Manufactured, MfgField, Worked};
use ledgerly_app::screens::stock_journal::{JournalField, JournalNotice, StockJournalScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, LedgerId, Outcome, Paise, Qty, Rate, StockItemId, UnitId,
};
use ledgerly_model::{Bom, BomLine, BomLineKind, Books, JournalSide, Unit, UnitKind};
use time::OffsetDateTime;
use time::macros::date;

fn item(books: &Books, name: &str) -> StockItemId {
    books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(name))
        .unwrap_or_else(|| panic!("no item {name}"))
        .id
}

fn committed(api: &mut Api, command: Command) {
    let out = api.execute(command).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

/// The sample company with "Drip kit, 1 acre" (set), "Lateral offcut" (kg), a ledger
/// "Manufacturing wages" under Direct Expenses, and the kit's BOM Standard for 1 set: 2 rolls of
/// lateral and 4 nozzle sets as components, 1 kg of offcut as scrap at 5%.
fn factory(name: &str) -> (Api, Books) {
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let kg = UnitId(books.masters.units.keys().map(|u| u.0).max().unwrap() + 1);
    committed(
        &mut api,
        Command::CreateUnit(Unit {
            id: kg,
            symbol: "kg".to_owned(),
            formal_name: "Kilograms".to_owned(),
            decimals: 3,
            kind: UnitKind::Simple,
            uqc: Some("KGS".to_owned()),
            tally: None,
        }),
    );
    let template = books.masters.stock_items[&item(&books, "Hand sprayer")].clone();
    let next = books.masters.stock_items.keys().map(|k| k.0).max().unwrap();
    let set = books
        .masters
        .units
        .values()
        .find(|u| u.symbol == "set")
        .unwrap()
        .id;
    let mut offcut = template.clone();
    offcut.id = StockItemId(next + 1);
    "Lateral offcut".clone_into(&mut offcut.name);
    offcut.aliases = Vec::new();
    offcut.unit = kg;
    offcut.opening = Vec::new();
    committed(&mut api, Command::CreateStockItem(offcut));
    let main = *books.masters.godowns.keys().next().unwrap();
    let line = |item, qty: i64, kind| BomLine {
        item,
        godown: main,
        qty: Qty(Decimal::from(qty)),
        kind,
    };
    let mut kit = template;
    kit.id = StockItemId(next + 2);
    "Drip kit, 1 acre".clone_into(&mut kit.name);
    kit.aliases = Vec::new();
    kit.unit = set;
    kit.opening = Vec::new();
    kit.boms = vec![Bom {
        name: "Standard".to_owned(),
        unit_of_manufacture: Qty(Decimal::ONE),
        lines: vec![
            line(item(&books, "Drip lateral"), 2, BomLineKind::Component),
            line(item(&books, "Brass nozzle"), 4, BomLineKind::Component),
            line(
                StockItemId(next + 1),
                1,
                BomLineKind::Scrap {
                    cost_percent: Rate(Decimal::from(5)),
                },
            ),
        ],
    }];
    committed(&mut api, Command::CreateStockItem(kit));
    let mut wages = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Freight inward")
        .unwrap()
        .clone();
    wages.id = LedgerId(books.masters.ledgers.keys().map(|l| l.0).max().unwrap() + 1);
    "Manufacturing wages".clone_into(&mut wages.name);
    wages.aliases = Vec::new();
    committed(&mut api, Command::CreateLedger(wages));
    let books = api.books().unwrap().value().unwrap();
    (api, books)
}

fn ctx(books: &Books, api: Option<ApiWorker>) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books.clone()),
        api,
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

/// Draws `s` until `done` holds, with the engine answering on its worker.
fn run_until<S: Screen>(s: &mut S, app: &mut AppCtx, done: impl Fn(&S) -> bool) {
    let egui_ctx = egui::Context::default();
    for _ in 0..2000 {
        let out = egui_ctx.run_ui(RawInput::default(), |ui| {
            let _stay = s.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(s) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the engine did not answer");
}

fn books_now(app: &AppCtx) -> Books {
    let mut ticket = app
        .api
        .as_ref()
        .unwrap()
        .run(|api| api.books().unwrap().value().unwrap());
    for _ in 0..2000 {
        match ticket.poll() {
            Poll::Ready(r) => return r,
            Poll::Pending | Poll::Taken => std::thread::sleep(Duration::from_millis(5)),
            Poll::Lost => panic!("the worker stopped"),
        }
    }
    panic!("the worker did not answer");
}

/// The BOM screen with the kit picked, which fills its BOM Standard.
fn kit_bom(books: &Books) -> BomScreen {
    let mut s = BomScreen::new();
    "Drip kit".clone_into(&mut s.draft.item_text);
    s.submit(&books.masters, BomField::Item);
    s
}

fn shown(s: &BomScreen) -> Vec<[String; 5]> {
    s.draft
        .rows
        .iter()
        .filter(|r| !r.is_blank())
        .map(|r| {
            [
                r.item_text.clone(),
                r.godown_text.clone(),
                r.kind_text.clone(),
                r.qty_text.clone(),
                r.rate_text.clone(),
            ]
        })
        .collect()
}

fn texts(row: [&str; 5]) -> [String; 5] {
    row.map(str::to_owned)
}

/// Checked by mutation (round s25): loading no lines on picking the item failed it.
#[test]
fn picking_the_item_fills_its_bom() {
    let (_api, books) = factory("s25_bom_fill.ledgerly");
    let s = kit_bom(&books);
    assert_eq!(s.draft.item_text, "Drip kit, 1 acre");
    assert_eq!(s.draft.name, "Standard");
    assert_eq!(s.draft.unit_text, "1");
    assert_eq!(s.focus(), BomField::Name);
    // provenance: derived. The BOM Standard of `factory`, shown as stored.
    assert_eq!(
        shown(&s),
        vec![
            texts([
                "Drip lateral 16 mm, 400 m roll",
                "Main Location",
                "Component",
                "2",
                ""
            ]),
            texts([
                "Brass nozzle set (6 pc)",
                "Main Location",
                "Component",
                "4",
                ""
            ]),
            texts(["Lateral offcut", "Main Location", "Scrap", "1", "5"]),
        ]
    );
}

/// Checked by mutation (round s25): saving the BOM under a new name rather than replacing the one
/// of that name failed it (the item had two BOMs).
#[test]
fn a_changed_bom_is_saved_on_the_item() {
    let (api, books) = factory("s25_bom_save.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_bom(&books);
    "6".clone_into(&mut s.draft.rows[2].rate_text);
    s.ask_save(app.api.as_ref());
    run_until(&mut s, &mut app, |s| !s.is_saving());
    assert_eq!(
        s.notice(),
        Some(&BomNotice::Saved(
            "Saved the BOM Standard of Drip kit, 1 acre.".to_owned()
        ))
    );
    let after = books_now(&app);
    let kit = &after.masters.stock_items[&item(&after, "Drip kit")];
    assert_eq!(kit.boms.len(), 1);
    // provenance: derived. The scrap line as typed: 6%.
    assert_eq!(
        kit.boms[0].lines[2].kind,
        BomLineKind::Scrap {
            cost_percent: Rate(Decimal::from(6))
        }
    );
}

/// Checked by mutation (round s25): restoring the API's doubled field name failed it (the
/// notice read "bill of materials: bill of materials: Standard: ..."); the API's own test was seen
/// failing before the fix.
#[test]
fn a_bom_the_engine_refuses_is_not_saved_and_the_notice_says_why() {
    let (api, books) = factory("s25_bom_refused.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_bom(&books);
    "100".clone_into(&mut s.draft.rows[2].rate_text);
    s.ask_save(app.api.as_ref());
    run_until(&mut s, &mut app, |s| !s.is_saving());
    // provenance: derived. The scrap at 100% leaves nothing of the cost for the kit, which
    // check_boms refuses.
    assert_eq!(
        s.notice(),
        Some(&BomNotice::Failed(
            "Not saved: bill of materials: Standard: the Rate (%) of the lines made total 100, so \
             100 per cent or more of the cost leaves nothing for Drip kit, 1 acre"
                .to_owned()
        ))
    );
    let after = books_now(&app);
    let id = item(&after, "Drip kit");
    assert_eq!(
        after.masters.stock_items[&id].boms,
        books.masters.stock_items[&id].boms
    );
}

/// Checked by mutation (round s25): sending the BOM although a line did not read failed the
/// assertion that nothing is being saved.
#[test]
fn a_line_that_does_not_read_sends_nothing() {
    let (api, books) = factory("s25_bom_bad_line.ledgerly");
    let app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_bom(&books);
    "2x".clone_into(&mut s.draft.rows[0].qty_text);
    s.ask_save(app.api.as_ref());
    assert!(!s.is_saving());
    assert_eq!(
        s.notice(),
        Some(&BomNotice::Failed(
            "Not saved: line 1: quantity: '2x' is not a plain number; use digits and one decimal \
             point"
                .to_owned()
        ))
    );
}

/// Checked by mutation (round s25): taking "Co" as a Co-Product failed it; the first Type of Item
/// it starts, Component, is the one.
#[test]
fn the_type_of_item_is_read_from_its_first_letters() {
    use ledgerly_app::screens::bom::{LineType, line_type};
    assert_eq!(line_type(""), Some(LineType::Component));
    assert_eq!(line_type("co"), Some(LineType::Component));
    assert_eq!(line_type("co-"), Some(LineType::CoProduct));
    assert_eq!(line_type("b"), Some(LineType::ByProduct));
    assert_eq!(line_type("SCRAP"), Some(LineType::Scrap));
    assert_eq!(line_type("waste"), None);
}

fn rupees(n: i64) -> Paise {
    Paise::new(n * 100)
}

/// The stock journal turned to a manufacturing journal (Ctrl+H) with the kit, its BOM Standard,
/// `qty` kits, the lateral at 3,120 a roll, the nozzle set at 395 and `wages` of Manufacturing
/// wages.
fn kit_journal(books: &Books, qty: &str, wages: &str) -> StockJournalScreen {
    let mut s = match StockJournalScreen::open(
        books,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 11 - 21),
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.toggle_manufacture();
    let masters = &books.masters;
    let m = s.manufacture_mut().unwrap();
    "Drip kit".clone_into(&mut m.draft.product_text);
    s.submit(masters, JournalField::Mfg(MfgField::Product));
    let m = s.manufacture_mut().unwrap();
    assert_eq!(m.draft.bom_text, "Standard");
    qty.clone_into(&mut m.draft.qty_text);
    m.draft
        .rates
        .insert(item(books, "Drip lateral"), "3120".to_owned());
    m.draft
        .rates
        .insert(item(books, "Brass nozzle"), "395".to_owned());
    "Manufacturing wages".clone_into(&mut m.draft.additional[0].ledger_text);
    s.submit(masters, JournalField::Mfg(MfgField::AddLedger(0)));
    let m = s.manufacture_mut().unwrap();
    wages.clone_into(&mut m.draft.additional[0].amount_text);
    s
}

/// The engine's answer for the inputs on the screen, once it has given one.
fn worked(s: &StockJournalScreen, books: &Books) -> Option<Worked> {
    let inputs = s.manufacture_inputs(&books.masters).unwrap();
    s.manufacture()?
        .worked_for(inputs.as_ref())
        .filter(|w| !matches!(w, Worked::Waiting))
        .cloned()
}

fn made(s: &StockJournalScreen, books: &Books) -> Manufactured {
    match worked(s, books) {
        Some(Worked::Made(m)) => *m,
        other => panic!("not worked out: {other:?}"),
    }
}

/// The (item, qty, rate, amount) of each Destination line.
fn destination(v: &ledgerly_model::Voucher) -> Vec<(StockItemId, Qty, Rate, Paise)> {
    v.inventory_lines
        .iter()
        .filter(|l| l.refs.side == Some(JournalSide::Destination))
        .map(|l| (l.item, l.qty, l.rate, l.amount))
        .collect()
}

/// Checked by mutation (round s25): working the journal out without the additional costs typed
/// failed it.
#[test]
fn the_manufacturing_journal_shows_the_engines_work_out() {
    let (api, books) = factory("s25_mfg_work.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "2", "360");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    let m = made(&s, &books);
    // provenance: derived. 2 kits take 4 rolls x 3,120 = 12,480 and 8 nozzle sets x 395 = 3,160:
    // Cost of Components 15,640 (release 4.9 manufacturing journal page).
    assert_eq!(m.cost_of_components, rupees(15_640));
    assert_eq!(m.additional_cost, rupees(360));
    // provenance: derived. Effective Cost = 15,640 + 360 = 16,000 (release 4.9 page).
    assert_eq!(m.effective_cost, rupees(16_000));
    let kit = item(&books, "Drip kit");
    let offcut = item(&books, "Lateral offcut");
    // provenance: derived. The offcut takes 5% of 16,000 = 800 for 2 kg, 400 a kg; the kit takes
    // the rest, 15,200 for 2 sets, 7,600 a set (release 6.3 page).
    assert_eq!(
        destination(&m.voucher),
        vec![
            (
                kit,
                Qty(Decimal::from(2)),
                Rate(Decimal::from(7_600)),
                rupees(15_200)
            ),
            (
                offcut,
                Qty(Decimal::from(2)),
                Rate(Decimal::from(400)),
                rupees(800)
            ),
        ]
    );
}

/// Checked by mutation (round s25): taking the engine's Unsupported as still waiting for input
/// failed it. (The API's own test of the rate check was seen failing before the fix.)
#[test]
fn a_journal_the_engine_does_not_work_out_says_why() {
    let (api, books) = factory("s25_mfg_unsupported.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "3", "100");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    // provenance: derived. 3 kits: 6 x 3,120 + 12 x 395 = 23,460, plus 100 = 23,560; 5% is
    // 1,178.00 for 3 kg, which is 392.666... a kg and no page says how it rounds.
    assert_eq!(
        worked(&s, &books),
        Some(Worked::Unsupported(
            "Lateral offcut: 1178.00 over 3 is not an exact rate; no page says how the rate rounds"
                .to_owned()
        ))
    );
}

/// Checked by mutation (round s25): posting the journal last worked out rather than working it
/// out again from the inputs at the time of saving failed it (it posted 2 kits).
#[test]
fn saving_posts_the_inputs_on_the_screen_not_the_last_work_out() {
    let (api, books) = factory("s25_mfg_save.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "2", "360");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    "1".clone_into(&mut s.manufacture_mut().unwrap().draft.qty_text);
    s.save(&books.masters);
    run_until(&mut s, &mut app, |s| {
        matches!(s.notice(), Some(JournalNotice::Error(_)))
            || s.notice()
                == Some(&JournalNotice::Info(
                    "Saved. Next stock journal.".to_owned(),
                ))
    });
    assert_eq!(
        s.notice(),
        Some(&JournalNotice::Info(
            "Saved. Next stock journal.".to_owned()
        ))
    );
    let after = books_now(&app);
    let posted: Vec<_> = after
        .vouchers
        .values()
        .filter(|v| !books.vouchers.contains_key(&v.id))
        .collect();
    assert_eq!(posted.len(), 1);
    let kit = item(&books, "Drip kit");
    let offcut = item(&books, "Lateral offcut");
    // provenance: derived. 1 kit: 2 x 3,120 + 4 x 395 = 7,820, plus 360 = 8,180; the offcut 5%
    // = 409.00 for 1 kg; the kit 8,180 - 409 = 7,771 (release 4.9 and 6.3 pages).
    assert_eq!(
        destination(posted[0]),
        vec![
            (
                kit,
                Qty(Decimal::ONE),
                Rate(Decimal::from(7_771)),
                rupees(7_771)
            ),
            (
                offcut,
                Qty(Decimal::ONE),
                Rate(Decimal::from(409)),
                rupees(409)
            ),
        ]
    );
}

/// Checked by mutation (round s25): leaving the typed lines when Ctrl+H turns the mode failed it.
#[test]
fn ctrl_h_turns_the_journal_to_manufacturing_and_back() {
    let (_api, books) = factory("s25_mfg_ctrl_h.ledgerly");
    let mut app = ctx(&books, None);
    let mut s = match StockJournalScreen::open(
        &books,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 11 - 21),
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    "Hand".clone_into(&mut s.draft.source[0].item_text);
    let egui_ctx = egui::Context::default();
    let ctrl_h = || RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::H,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        ..RawInput::default()
    };
    let out = egui_ctx.run_ui(ctrl_h(), |ui| {
        let _stay = s.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    // provenance: the manufacturing journal page (read 2026-11-29): Ctrl+H (Change Mode) > Use for
    // Manufacturing Journal; the journal then starts from the Name of Product.
    assert!(s.manufacture().is_some());
    assert_eq!(s.focus(), JournalField::Mfg(MfgField::Product));
    assert!(s.draft.source.iter().all(|r| r.item_text.is_empty()));
    let out = egui_ctx.run_ui(ctrl_h(), |ui| {
        let _stay = s.ui(ui, &mut app);
    });
    out.drop_without_applying_deltas();
    assert!(s.manufacture().is_none());
    assert_eq!(s.focus(), JournalField::Item(JournalSide::Source, 0));
}

/// One frame of `s` with the keys `keys` pressed (no modifiers).
fn press(
    s: &mut StockJournalScreen,
    app: &mut AppCtx,
    keys: &[egui::Key],
) -> ledgerly_app::ScreenAction {
    let egui_ctx = egui::Context::default();
    let input = RawInput {
        events: keys
            .iter()
            .map(|k| egui::Event::Key {
                key: *k,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .collect(),
        ..RawInput::default()
    };
    let mut action = ledgerly_app::ScreenAction::Stay;
    let out = egui_ctx.run_ui(input, |ui| {
        // egui may run the frame twice: what the first run asked for stands.
        let said = s.ui(ui, app);
        if matches!(action, ledgerly_app::ScreenAction::Stay) {
            action = said;
        }
    });
    out.drop_without_applying_deltas();
    action
}

/// Seen failing (round s25): Enter on the date went to the plain journal's first item box, which
/// is not drawn in this mode.
#[test]
fn enter_on_the_date_goes_to_the_name_of_product() {
    let (_api, books) = factory("s25_mfg_date.ledgerly");
    let mut s = kit_journal(&books, "2", "360");
    s.submit(&books.masters, JournalField::Date);
    // provenance: the manufacturing journal page (read 2026-11-29): after the date the Name of
    // Product is entered; the plain journal's item boxes are not on the screen in this mode.
    assert_eq!(s.focus(), JournalField::Mfg(MfgField::Product));
}

/// Checked by mutation (round s25): showing the last work-out whatever the inputs failed it.
#[test]
fn a_work_out_is_shown_only_for_the_inputs_it_was_made_from() {
    let (api, books) = factory("s25_mfg_stale.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "2", "360");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    "1".clone_into(&mut s.manufacture_mut().unwrap().draft.qty_text);
    assert_eq!(worked(&s, &books), None);
    "2".clone_into(&mut s.manufacture_mut().unwrap().draft.qty_text);
    assert!(worked(&s, &books).is_some());
    let lateral = item(&books, "Drip lateral");
    s.manufacture_mut()
        .unwrap()
        .draft
        .rates
        .insert(lateral, "3000".to_owned());
    assert_eq!(worked(&s, &books), None);
}

/// Seen failing (round s25): Ctrl+A sent the journal to the worker although the engine had not
/// worked it out.
#[test]
fn a_journal_the_engine_does_not_work_out_is_not_sent() {
    let (api, books) = factory("s25_mfg_unsupported_save.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "3", "100");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    s.save(&books.masters);
    // provenance: derived. The mock's stock-journal.manufacture-unsupported disables Save; the
    // engine's reason is the one of `a_journal_the_engine_does_not_work_out_says_why`.
    assert_eq!(
        s.notice(),
        Some(&JournalNotice::Error(
            "Not saved: the journal is not worked out: Lateral offcut: 1178.00 over 3 is not an \
             exact rate; no page says how the rate rounds"
                .to_owned()
        ))
    );
}

/// Seen failing (round s25): Esc left the typed manufacturing journal without asking.
#[test]
fn esc_on_a_typed_manufacturing_journal_asks_before_dropping_it() {
    let (_api, books) = factory("s25_mfg_esc.ledgerly");
    let mut app = ctx(&books, None);
    let mut s = kit_journal(&books, "2", "360");
    assert!(matches!(
        press(&mut s, &mut app, &[egui::Key::Escape]),
        ledgerly_app::ScreenAction::Stay
    ));
    // provenance: derived. The voucher screens ask Y or N before dropping a typed entry (the
    // stock journal's own discard question); Y closes the screen.
    assert!(matches!(
        press(&mut s, &mut app, &[egui::Key::Y]),
        ledgerly_app::ScreenAction::Pop
    ));
}

/// Seen failing (round s25): Ctrl+D did nothing on an additional cost row.
#[test]
fn ctrl_d_removes_the_additional_cost_row() {
    let (_api, books) = factory("s25_mfg_ctrl_d.ledgerly");
    let mut s = kit_journal(&books, "2", "360");
    s.go(JournalField::Mfg(MfgField::AddAmount(0)));
    s.delete_line();
    let m = s.manufacture().unwrap();
    // provenance: derived. Ctrl+D (Delete line) removes the row the keyboard is on; one blank row
    // stays at the end.
    assert_eq!(m.draft.additional.len(), 1);
    assert!(m.draft.additional[0].is_blank());
    assert_eq!(s.focus(), JournalField::Mfg(MfgField::AddLedger(0)));
}

/// Seen failing (round s25): after the BOM changed, the work-out of the old BOM stayed shown.
#[test]
fn a_changed_bom_is_worked_out_again() {
    let (api, books) = factory("s25_mfg_books_changed.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "2", "360");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    let kit = item(&books, "Drip kit");
    let mut altered = books.masters.stock_items[&kit].clone();
    altered.boms[0].lines[2].kind = BomLineKind::Scrap {
        cost_percent: Rate(Decimal::from(10)),
    };
    let mut ticket = app.api.as_ref().unwrap().run(move |api| {
        let out = api.execute(Command::AlterStockItem(altered)).unwrap();
        assert!(matches!(out, Outcome::Value(_)), "{out:?}");
        ledgerly_app::shell::submit::note_changed();
    });
    for _ in 0..2000 {
        match ticket.poll() {
            Poll::Ready(()) => break,
            Poll::Pending | Poll::Taken => std::thread::sleep(Duration::from_millis(5)),
            Poll::Lost => panic!("the worker stopped"),
        }
    }
    let offcut = item(&books, "Lateral offcut");
    // provenance: derived. At 10% the offcut takes 1,600.00 of 16,000.00, 800.00 a kg.
    run_until(&mut s, &mut app, |s| match worked(s, &books) {
        Some(Worked::Made(m)) => destination(&m.voucher)
            .iter()
            .any(|l| l.0 == offcut && l.3 == rupees(1_600)),
        _ => false,
    });
}

/// The texts the screen draws, read from its accessibility tree in a window tall enough for the
/// whole sheet.
fn drawn_texts(s: &mut StockJournalScreen, app: &mut AppCtx) -> Vec<String> {
    let egui_ctx = egui::Context::default();
    egui_ctx.enable_accesskit();
    let tall = || RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 2400.0),
        )),
        ..RawInput::default()
    };
    let mut texts = Vec::new();
    for _ in 0..3 {
        let out = egui_ctx.run_ui(tall(), |ui| {
            let _stay = s.ui(ui, app);
        });
        if let Some(tree) = out.platform_output.accesskit_update.clone() {
            texts = tree
                .nodes
                .iter()
                .flat_map(|(_, n)| [n.label(), n.value()])
                .flatten()
                .map(str::to_owned)
                .collect();
        }
        out.drop_without_applying_deltas();
    }
    texts
}

/// Checked by mutation (round s25): drawing the Destination rate from the fill (blank) instead of
/// the engine's line failed it.
#[test]
fn the_destination_side_draws_the_engines_lines() {
    let (api, books) = factory("s25_mfg_drawn.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "2", "360");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    let texts = drawn_texts(&mut s, &mut app);
    // provenance: derived, as in `the_manufacturing_journal_shows_the_engines_work_out`: the kit
    // 15,200.00 at 7,600.00 a set; the offcut 5%, 800.00 at 400.00 a kg; the totals 15,640.00,
    // 360.00 and 16,000.00.
    for want in [
        "15,640.00",
        "16,000.00",
        "7,600.00",
        "15,200.00",
        "400.00",
        "800.00",
        "12,480.00",
        "3,160.00",
    ] {
        assert!(
            texts.iter().any(|t| t == want),
            "{want} not drawn among {texts:?}"
        );
    }
}

/// Checked by mutation (round s25): leaving the foot's reason out failed it.
#[test]
fn the_foot_says_why_the_journal_is_not_worked_out() {
    let (api, books) = factory("s25_mfg_drawn_reason.ledgerly");
    let mut app = ctx(&books, Some(ApiWorker::spawn(api).unwrap()));
    let mut s = kit_journal(&books, "3", "100");
    run_until(&mut s, &mut app, |s| worked(s, &books).is_some());
    let texts = drawn_texts(&mut s, &mut app);
    // provenance: derived, the reason of `a_journal_the_engine_does_not_work_out_says_why`.
    let want = "Not worked out: Lateral offcut: 1178.00 over 3 is not an exact rate; no page says \
                how the rate rounds";
    assert!(
        texts.iter().any(|t| t.contains(want)),
        "the reason is not drawn among {texts:?}"
    );
    // Round s29 (copy guide): the figure's place shows an em dash, not "Not computed".
    assert!(texts.iter().any(|t| t == "\u{2014}"));
}
