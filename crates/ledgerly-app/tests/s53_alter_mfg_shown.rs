//! S53: a manufacturing journal opened for alteration shows its Destination rates and its
//! additional cost as the mock writes a figure that is not being typed, not the stored figure's
//! plain text.
//!
//! Found in the round s53 captures of `stock-journal.alter-mfg` and `-alter-mfg-additional`: the
//! Destination's rates read `7429` and `391` and the wages `800`, where the source rates beside
//! them read `3,120.00` (round s52).
//!
//! Provenance: derived from the mock. `stock-journal.alter` writes a stored rate with `inr()`
//! (Indian grouping, two decimals); the mock's manufacturing journal writes the wages to two
//! decimals (`(wages/100).toFixed(2)`, `800.00`). The journal: 4 rolls of lateral at 3,120.00 =
//! 12,480.00 and 8 nozzle sets at 395.00 = 3,160.00, Effective Cost 15,640.00 (+ 800.00 wages =
//! 16,440.00); 2 kg of offcut as scrap at 5%: 5% x 15,640.00 = 782.00, rate 782.00 / 2 = 391.00;
//! the 2 made (PVC ball valves here; the mock's drip kits) take the rest, 14,858.00, rate
//! 7,429.00 (as the mock's comment derives them). With the wages: 5% x 16,440.00 = 822.00, rate
//! 411.00; the two made 15,618.00, rate 7,809.00.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::accesskit::{Role, TreeUpdate};
use egui::{Context, Pos2, RawInput, Rect, Ui, Vec2};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
use ledgerly_app::theme::{self, ThemeKind};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, GodownId, Outcome, Paise, Rate, StockItemId, UnitId, VoucherId,
};
use ledgerly_model::{Books, Ledger, StockItem, Unit, UnitKind};
use time::OffsetDateTime;
use time::macros::date;

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn run(api: &mut Api, cmd: Command) {
    let out = api.execute(cmd).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

/// The sample with a unit kg, the item "Lateral offcut" in kg and the ledger "Manufacturing
/// wages", as the capture's factory fixture makes them.
fn factory(dir: &tempfile::TempDir) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let b = books(&api);
    let kg = UnitId(b.masters.units.keys().map(|u| u.0).max().unwrap() + 1);
    run(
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
    let mut offcut: StockItem = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .unwrap()
        .clone();
    offcut.id = StockItemId(b.masters.stock_items.keys().map(|i| i.0).max().unwrap() + 1);
    "Lateral offcut".clone_into(&mut offcut.name);
    offcut.unit = kg;
    offcut.aliases = Vec::new();
    offcut.opening = Vec::new();
    run(&mut api, Command::CreateStockItem(offcut));
    let mut wages: Ledger = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Freight inward")
        .unwrap()
        .clone();
    wages.id = ledgerly_core::LedgerId(b.masters.ledgers.keys().map(|l| l.0).max().unwrap() + 1);
    "Manufacturing wages".clone_into(&mut wages.name);
    wages.aliases = Vec::new();
    run(&mut api, Command::CreateLedger(wages));
    api
}

fn row(b: &Books, item: &str, qty: &str, rate: &str) -> JournalRow {
    let item = b
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with(item))
        .unwrap();
    let main: GodownId = b
        .masters
        .godowns
        .values()
        .find(|d| d.name == "Main Location")
        .unwrap()
        .id;
    JournalRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        godown: Some(main),
        godown_text: "Main Location".to_owned(),
        qty_text: qty.to_owned(),
        rate_text: rate.to_owned(),
        ..JournalRow::default()
    }
}

/// Posts the manufacturing journal, with `wages` paise of Manufacturing wages when given.
fn manufactured(api: &mut Api, wages: Option<i64>) -> VoucherId {
    let b = books(api);
    let mut s = match StockJournalScreen::open(&b, fy(), date!(2026 - 11 - 21)).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    s.draft.source[0] = row(&b, "Drip lateral", "4", "3120");
    s.draft.source.push(row(&b, "Brass nozzle", "8", "395"));
    s.draft.destination[0] = row(&b, "PVC ball valve", "2", "0");
    s.draft
        .destination
        .push(row(&b, "Lateral offcut", "2", "0"));
    s.draft.keep_tails();
    let mut v = s.draft.build(&b.masters, fy()).unwrap();
    let mut lines = v.inventory_lines.to_vec();
    let scrap = lines.len() - 1;
    lines[scrap].refs.cost_allocation = Some(Rate(Decimal::from(5)));
    v.inventory_lines = lines.into();
    if let Some(paise) = wages {
        let ledger = b
            .masters
            .ledgers
            .values()
            .find(|l| l.name == "Manufacturing wages")
            .unwrap()
            .id;
        v.rare.additional_costs = vec![ledgerly_model::AdditionalCost {
            ledger,
            amount: Paise::new(paise),
        }]
        .into();
    }
    let worked = match api.manufacture(&v).unwrap() {
        Outcome::Value(m) => m.voucher,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let before: Vec<VoucherId> = books(api).vouchers.keys().copied().collect();
    run(api, Command::PostVoucher(worked));
    *books(api)
        .vouchers
        .keys()
        .find(|id| !before.contains(id))
        .unwrap()
}

/// Every label and text box value of the last of three frames of `screen`.
fn shown(screen: &mut dyn Screen, b: &Books) -> Vec<String> {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, ThemeKind::Light);
    let mut app = AppCtx {
        books: Some(b.clone()),
        ..AppCtx::default()
    };
    let mut last: Option<TreeUpdate> = None;
    for _ in 0..3 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 1600.0))),
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(input, |ui: &mut Ui| {
            let _ = screen.ui(ui, &mut app);
        });
        last = out.platform_output.accesskit_update.take();
        out.drop_without_applying_deltas();
    }
    last.expect("AccessKit is enabled")
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| matches!(n.role(), Role::Label | Role::TextInput))
        .filter_map(|n| n.value().or(n.label()).map(str::to_owned))
        .collect()
}

#[test]
fn a_manufacturing_journal_shows_its_destination_rates_grouped() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = factory(&dir);
    let id = manufactured(&mut api, None);
    let b = books(&api);
    let Ok(Outcome::Value(mut s)) = StockJournalScreen::alter(&b, id, fy()) else {
        panic!("the journal opens");
    };
    let shown = shown(&mut s, &b);
    for want in ["7,429.00", "391.00", "14,858.00", "782.00"] {
        assert!(shown.iter().any(|t| t == want), "no {want:?} in {shown:?}");
    }
    // The foot says what a manufacturing journal is, as the mock's `stock-journal.alter-mfg`
    // does, not the plain stock journal's note.
    let note = "A manufacturing journal: each co-product, by-product or scrap line takes its % of \
                the cost and the primary item the rest. The engine works the Destination out \
                again when Ctrl+A saves; until then its figures show as a dash.";
    assert!(shown.iter().any(|t| t == note), "{shown:?}");
}

#[test]
fn a_manufacturing_journal_shows_its_additional_cost_to_two_decimals() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = factory(&dir);
    let id = manufactured(&mut api, Some(80_000));
    let b = books(&api);
    let Ok(Outcome::Value(mut s)) = StockJournalScreen::alter(&b, id, fy()) else {
        panic!("the journal opens");
    };
    let shown = shown(&mut s, &b);
    for want in ["800.00", "7,809.00", "411.00", "15,618.00", "822.00"] {
        assert!(shown.iter().any(|t| t == want), "no {want:?} in {shown:?}");
    }
    // The draft keeps what the amount box reads back.
    assert_eq!(s.draft.additional[0].amount_text, "800");
}

/// Whether the page head's Save button is enabled in a frame of `screen` run with `app`.
fn save_enabled(ctx: &Context, screen: &mut dyn Screen, app: &mut AppCtx) -> Option<bool> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 1600.0))),
        ..RawInput::default()
    };
    let mut out = ctx.run_ui(input, |ui: &mut Ui| {
        let _ = screen.ui(ui, app);
    });
    let tree = out.platform_output.accesskit_update.take();
    out.drop_without_applying_deltas();
    tree?
        .nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.role() == Role::Button && n.label().is_some_and(|l| l.starts_with("Save")))
        .map(|n| !n.is_disabled())
}

/// Round s53: a manufacturing journal in alteration with a Source rate typed again can be saved,
/// as the mock's `stock-journal.alter-mfg` shows its Save enabled: Ctrl+A has the engine work the
/// Destination out again (round s34), so the gate must not judge the inputs with the stored
/// Destination as if they were the voucher. Found in the round s53 capture, Save greyed.
#[test]
fn a_manufacturing_journal_with_a_rate_typed_again_can_be_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = factory(&dir);
    let id = manufactured(&mut api, None);
    let b = books(&api);
    let Ok(Outcome::Value(mut s)) = StockJournalScreen::alter(&b, id, fy()) else {
        panic!("the journal opens");
    };
    "3200".clone_into(&mut s.draft.source[0].rate_text);
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx, ThemeKind::Light);
    let mut app = AppCtx {
        books: Some(b.clone()),
        api: Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let start = std::time::Instant::now();
    loop {
        let enabled = save_enabled(&ctx, &mut s, &mut app);
        if enabled == Some(true) {
            break;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "Save stays shut on the altered manufacturing journal (button enabled: {enabled:?})"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}
