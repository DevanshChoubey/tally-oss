//! Round s100: the closing stock rows of the ledger form (mock `masters.ledger-closing-stock`).
//!
//! Source, read 2026-12-20: "Stock Items - FAQ" (<https://help.tallysolutions.com/stock-items-faq/>):
//! with Integrate Accounts with Inventory off, the closing date and amount are entered in the
//! Stock-in-Hand ledger's alteration screen, "different dates and their closing stock values".
//! Every expected value is derived by hand in the test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use egui::{Event, RawInput};
use ledgerly_app::screens::masters::{ClosingRow, MasterDraft, MastersScreen, line_ids};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{CompanyId, GroupId, Paise, StateCode};
use ledgerly_model::{
    Address, Books, ClosingValue, Company, EntityKind, Features, Group, MasterSnapshot, Masters,
    Nature, NegativeStockPolicy, ReservedGroup,
};
use time::macros::date;

const STOCK_GROUP: GroupId = GroupId(1);

fn books(inventory: bool) -> Books {
    let mut masters = Masters::default();
    masters.groups.insert(
        STOCK_GROUP,
        Group {
            ineligible_itc: None,
            id: STOCK_GROUP,
            name: "Stock-in-Hand".to_owned(),
            aliases: Vec::new(),
            parent: None,
            reserved: Some(ReservedGroup::StockInHand),
            nature: Some(Nature::Asset),
            affects_gross_profit: false,
            tally: None,
        },
    );
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Closing Co".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features {
                inventory,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn frame(ctx: &egui::Context, screen: &mut MastersScreen, app: &mut AppCtx, input: RawInput) {
    let out = ctx.run_ui(input, |ui| {
        screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

fn typed(text: &str) -> RawInput {
    RawInput {
        events: vec![Event::Text(text.to_owned())],
        ..RawInput::default()
    }
}

fn open_form(inventory: bool) -> (egui::Context, MastersScreen, AppCtx) {
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books(inventory)),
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
    let mut screen = MastersScreen::new();
    screen.begin_create(app.books.as_ref().unwrap()).unwrap();
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    (ctx, screen, app)
}

fn set_group(screen: &mut MastersScreen, group: Option<GroupId>) {
    let Some(MasterDraft::Ledger(draft)) = screen.draft_mut() else {
        panic!("a ledger form is open");
    };
    draft.group = group;
    "Godown stock".clone_into(&mut draft.name);
}

fn closing_rows(screen: &MastersScreen) -> Vec<ClosingRow> {
    let Some(MasterDraft::Ledger(draft)) = screen.draft() else {
        panic!("a ledger form is open");
    };
    draft.closing.clone()
}

#[test]
fn the_rows_show_only_under_stock_in_hand_when_stock_is_entered_by_hand() {
    // derived: each row is two one-line fields (date, value); the blank spare row is drawn too, so
    // the rows add two fields to the form and nothing else does.
    let (ctx, mut screen, mut app) = open_form(false);
    let before = line_ids(&ctx).len();
    set_group(&mut screen, Some(STOCK_GROUP));
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    assert_eq!(line_ids(&ctx).len(), before + 2);
    set_group(&mut screen, None);
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    assert_eq!(line_ids(&ctx).len(), before);
    // A company that values its stock items is not offered the rows.
    let (ctx, mut screen, mut app) = open_form(true);
    let valued = line_ids(&ctx).len();
    set_group(&mut screen, Some(STOCK_GROUP));
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    assert_eq!(line_ids(&ctx).len(), valued);
}

#[test]
fn typing_in_the_fields_adds_a_row_and_saves_the_value() {
    // derived: 30-04-2026 in the books' year is 30 April 2026; 40000.00 rupees is 4,000,000 paise.
    let (ctx, mut screen, mut app) = open_form(false);
    let first = line_ids(&ctx).len();
    set_group(&mut screen, Some(STOCK_GROUP));
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    let lines = line_ids(&ctx);
    ctx.memory_mut(|m| m.request_focus(lines[first]));
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    frame(&ctx, &mut screen, &mut app, typed("30-04-2026"));
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    ctx.memory_mut(|m| m.request_focus(lines[first + 1]));
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    frame(&ctx, &mut screen, &mut app, typed("40000.00"));
    let rows = closing_rows(&screen);
    assert_eq!(rows.first().map(|r| r.date.as_str()), Some("30-04-2026"));
    assert_eq!(rows.first().map(|r| r.value.as_str()), Some("40000.00"));
    let Some(draft) = screen.draft() else {
        panic!("the form is open");
    };
    let built = draft.build(app.books.as_ref().unwrap(), None).unwrap();
    let MasterSnapshot::Ledger(ledger) = built else {
        panic!("a ledger is built");
    };
    assert_eq!(
        ledger.closing_values,
        vec![ClosingValue {
            date: date!(2026 - 04 - 30),
            amount: Paise::new(4_000_000)
        }]
    );
}

fn built_with(rows: Vec<ClosingRow>) -> Result<MasterSnapshot, String> {
    let (_ctx, mut screen, app) = open_form(false);
    set_group(&mut screen, Some(STOCK_GROUP));
    let Some(MasterDraft::Ledger(draft)) = screen.draft_mut() else {
        panic!("a ledger form is open");
    };
    draft.closing = rows;
    let Some(draft) = screen.draft() else {
        panic!("the form is open");
    };
    draft
        .build(app.books.as_ref().unwrap(), None)
        .map_err(|e| e.to_string())
}

fn row(day: &str, value: &str) -> ClosingRow {
    ClosingRow {
        date: day.to_owned(),
        value: value.to_owned(),
    }
}

#[test]
fn a_duplicate_date_an_early_date_and_an_unreadable_amount_are_refused() {
    // derived: one value for a day; the books begin 1 April 2026; an amount is rupees.
    let twice = built_with(vec![row("30-04-2026", "10"), row("30-04-2026", "20")]);
    assert!(twice.is_err(), "{twice:?}");
    let early = built_with(vec![row("31-03-2026", "10")]);
    assert!(early.is_err(), "{early:?}");
    let unreadable = built_with(vec![row("30-04-2026", "ten")]);
    assert!(unreadable.is_err(), "{unreadable:?}");
    let half = built_with(vec![row("30-04-2026", "")]);
    assert!(half.is_err(), "{half:?}");
}

#[test]
fn a_row_with_both_cells_cleared_is_left_out() {
    // derived: clearing both cells of a row removes it, so no value is stored.
    let built = built_with(vec![row("", ""), row("  ", " ")]).unwrap();
    let MasterSnapshot::Ledger(ledger) = built else {
        panic!("a ledger is built");
    };
    assert_eq!(ledger.closing_values, Vec::new());
}

#[test]
fn a_date_typed_without_its_year_is_refused() {
    // derived: the rows run over many years, so 30-04 alone does not say which 30 April.
    let short = built_with(vec![row("30-04", "10")]);
    assert!(
        short.as_ref().is_err_and(|e| e.contains("year")),
        "{short:?}"
    );
}

#[test]
fn values_already_entered_stay_in_view_where_they_must_be_cleared() {
    // derived: a company that values its stock items is offered no rows, but one value entered
    // before is shown (two fields) with the blank spare row (two fields), so it can be cleared.
    let (ctx, mut screen, mut app) = open_form(true);
    let before = line_ids(&ctx).len();
    set_group(&mut screen, Some(STOCK_GROUP));
    let Some(MasterDraft::Ledger(draft)) = screen.draft_mut() else {
        panic!("a ledger form is open");
    };
    draft.closing = vec![row("30-04-2026", "10")];
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    assert_eq!(line_ids(&ctx).len(), before + 4);
}
