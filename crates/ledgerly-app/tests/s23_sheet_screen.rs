//! The spreadsheet import screen (S23): every kind the API imports (ledgers, vouchers, groups,
//! stock items, inventory vouchers), a named worksheet of a workbook with the workbook's
//! worksheets listed, and deleting a saved template only after Yes.
//!
//! Sources (read 2026-11-28): the mapping templates page,
//! <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>
//! ("Select the Worksheet Name"; a template is deleted with Alt+D and confirmed with Yes).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, Event, Key, Modifiers, RawInput, Rect, pos2, vec2};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::ca::{SheetImportScreen, SheetJob, SheetKind};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, CompanyId, StateCode, UnitId};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy, Unit, UnitKind};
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
        features: Features {
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Allow,
        keyboard_preset: None,
    }
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

/// A company with the unit "pcs" (no decimals).
fn books(dir: &Path) -> PathBuf {
    let path = dir.join("books.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    api.execute(Command::CreateUnit(Unit {
        id: UnitId(0),
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    }))
    .unwrap();
    path
}

/// Draws `screen` once with `events` as this frame's input.
fn frame(screen: &mut dyn Screen, app: &mut AppCtx, events: Vec<Event>) {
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

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn settle(screen: &mut SheetImportScreen, app: &mut AppCtx) {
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
    panic!("the screen never settled");
}

#[test]
fn stock_items_come_from_a_named_worksheet_and_a_template_is_deleted_after_yes() {
    // provenance: derived from the workbook below: two items name the unit pcs and go in; the
    // third names "box", which the company does not have, and is listed at its row (4, counting
    // the header row as 1). The first worksheet holds notes, so only the named one is read.
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let workbook = files.path().join("opening-stock.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    wb.add_worksheet()
        .set_name("Notes")
        .unwrap()
        .write_string(0, 0, "Opening stock, counted 31 March")
        .unwrap();
    let items = wb.add_worksheet().set_name("Items").unwrap();
    for (r, row) in [
        ["Name", "Unit", "Qty", "Rate"],
        ["Lateral", "pcs", "100", "12.50"],
        ["Garden tap", "pcs", "", ""],
        ["Drip kit", "box", "10", "450.00"],
    ]
    .iter()
    .enumerate()
    {
        for (c, text) in row.iter().enumerate() {
            items
                .write_string(u32::try_from(r).unwrap(), u16::try_from(c).unwrap(), *text)
                .unwrap();
        }
    }
    wb.save(&workbook).unwrap();
    let mut app = AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(&path).unwrap()).unwrap()),
        company_file: Some(path.clone()),
        ..AppCtx::default()
    };

    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app);
    // Name, Under, Unit, Opening quantity, Opening rate, Godown.
    screen.fill(
        SheetKind::StockItems,
        "Opening stock",
        workbook.to_str().unwrap(),
        &["Name", "", "Unit", "Qty", "Rate", ""],
    );
    screen.set_worksheet("Items");
    screen.start(SheetJob::Preview, &app);
    settle(&mut screen, &mut app);
    let plan = screen
        .preview()
        .unwrap_or_else(|| panic!("{:?}", screen.error()));
    assert_eq!(plan.stock_items.len(), 2);
    assert_eq!(plan.exceptions.len(), 1);
    assert_eq!(plan.exceptions[0].row, 4);
    assert_eq!(screen.worksheets(), ["Notes", "Items"]);

    screen.start(SheetJob::Save, &app);
    settle(&mut screen, &mut app);
    assert_eq!(screen.template_names(), ["Opening stock"]);

    screen.start(SheetJob::Import, &app);
    settle(&mut screen, &mut app);
    assert_eq!(screen.imported().unwrap().created, 2);

    // Alt+D asks; Esc keeps the template.
    frame(&mut screen, &mut app, vec![key(Key::D, Modifiers::ALT)]);
    assert_eq!(screen.confirming_delete(), Some("Opening stock"));
    frame(
        &mut screen,
        &mut app,
        vec![key(Key::Escape, Modifiers::NONE)],
    );
    assert_eq!(screen.confirming_delete(), None);
    settle(&mut screen, &mut app);
    assert_eq!(screen.template_names(), ["Opening stock"]);

    // Alt+D, then Enter (Yes), deletes it.
    frame(&mut screen, &mut app, vec![key(Key::D, Modifiers::ALT)]);
    frame(
        &mut screen,
        &mut app,
        vec![key(Key::Enter, Modifiers::NONE)],
    );
    settle(&mut screen, &mut app);
    assert_eq!(screen.template_names(), Vec::<String>::new());
    assert!(
        screen.imported().is_some(),
        "Enter on the question did not also import"
    );
}

#[test]
fn each_kind_lists_its_own_fields() {
    let screen = |kind| {
        let mut s = SheetImportScreen::default();
        s.fill(kind, "", "", &[]);
        s.field_labels()
    };
    assert_eq!(screen(SheetKind::Groups), ["Name", "Under"]);
    assert_eq!(
        screen(SheetKind::StockItems),
        [
            "Name",
            "Under (stock group)",
            "Unit",
            "Opening quantity",
            "Opening rate",
            "Godown",
            // derived: round s81 added the item's GST fields after these (mock `ca.sheet-item-gst`).
            "HSN/SAC",
            "Taxability",
            "Rate",
            "Applicable from",
            "Reverse charge"
        ]
    );
    assert_eq!(
        screen(SheetKind::Inventory),
        [
            "Date",
            "Voucher type",
            "Voucher number",
            "Party",
            "Stock item",
            "Quantity",
            "Rate",
            "Amount",
            "Godown",
            "Narration",
            // derived: round s111 added the side of a stock journal's line after these.
            "Side (stock journal)"
        ]
    );
}

/// While it asks before deleting a template, the key bar names the question, as the mock's
/// `ca.sheet-delete-template` does ("Delete template?", index.html `SCREENS.ca.keys`).
#[test]
fn the_key_bar_names_the_delete_question() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let sheet = files.path().join("items.csv");
    std::fs::write(&sheet, "Name,Unit\nLateral,pcs\n").unwrap();
    let mut app = AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(&path).unwrap()).unwrap()),
        company_file: Some(path.clone()),
        ..AppCtx::default()
    };
    let tr = ledgerly_app::i18n::Tr::default();
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app);
    screen.fill(
        SheetKind::StockItems,
        "Opening stock",
        sheet.to_str().unwrap(),
        &["Name", "", "Unit", "", "", ""],
    );
    screen.start(SheetJob::Save, &app);
    settle(&mut screen, &mut app);
    assert_eq!(screen.key_bar_name(&tr), "Import from a spreadsheet");
    frame(&mut screen, &mut app, vec![key(Key::D, Modifiers::ALT)]);
    assert_eq!(screen.confirming_delete(), Some("Opening stock"));
    assert_eq!(screen.key_bar_name(&tr), "Delete template?");
}

/// The preview lists the rows that would go in as well as the ones that would not, with each
/// row's cells as the sheet holds them (mock `ca.sheet-stock-items`; "the preview of what will
/// get imported based on the selected file",
/// <https://help.tallysolutions.com/import-data/import-data-using-any-excel-file/>, read
/// 2026-11-28).
#[test]
fn the_preview_lists_ready_rows_and_exceptions_in_sheet_order() {
    // provenance: derived from the sheet below: rows 2 and 3 name the unit pcs, which the company
    // has; row 4 names "box", which it does not.
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let sheet = files.path().join("items.csv");
    std::fs::write(
        &sheet,
        "Name,Unit,Qty,Rate\nLateral,pcs,100,12.50\nGarden tap,pcs,,\nDrip kit,box,10,450.00\n",
    )
    .unwrap();
    let mut app = AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(&path).unwrap()).unwrap()),
        company_file: Some(path.clone()),
        ..AppCtx::default()
    };
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app);
    screen.fill(
        SheetKind::StockItems,
        "Opening stock",
        sheet.to_str().unwrap(),
        &["Name", "", "Unit", "Qty", "Rate", ""],
    );
    screen.start(SheetJob::Preview, &app);
    settle(&mut screen, &mut app);
    let (heads, lines) = screen.preview_lines();
    assert_eq!(heads, ["Name", "Group", "Unit", "Qty", "Rate"]);
    let got: Vec<(u32, Vec<&str>, Option<&str>)> = lines
        .iter()
        .map(|l| {
            (
                l.row,
                l.cells.iter().map(String::as_str).collect(),
                l.exception.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (2, vec!["Lateral", "", "pcs", "100", "12.50"], None),
            (3, vec!["Garden tap", "", "pcs", "", ""], None),
            (
                4,
                vec!["Drip kit", "", "box", "10", "450.00"],
                Some("there is no unit 'box'; create it first")
            ),
        ]
    );
}

fn app_of(path: &Path) -> AppCtx {
    AppCtx {
        api: Some(ledgerly_app::worker::ApiWorker::spawn(Api::open(path).unwrap()).unwrap()),
        company_file: Some(path.to_owned()),
        ..AppCtx::default()
    }
}

/// Round s80: the Ledgers mapping lists the five GST fields after the first five.
#[test]
fn the_ledgers_mapping_lists_the_gst_fields() {
    let mut s = SheetImportScreen::default();
    s.fill(SheetKind::Masters, "", "", &[]);
    // derived: the first five are the ledgers' fields from before; the five after are the GST
    // details a ledger row may carry (the mock's `ca.sheet-ledger-gst`).
    assert_eq!(
        s.field_labels(),
        [
            "Name",
            "Group",
            "Opening balance",
            "Dr or Cr",
            "Bill by bill",
            "Taxability",
            "Rate",
            "HSN/SAC",
            "Nature of transaction",
            "Reverse charge"
        ]
    );
}

/// A GST column with no Taxability column is refused naming Taxability, and nothing is saved.
#[test]
fn a_gst_column_without_taxability_is_refused_naming_it() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let mut app = app_of(&path);
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app);
    screen.fill(
        SheetKind::Masters,
        "Sales ledgers",
        "",
        &["Name", "Group", "", "", "", "", "Rate"],
    );
    screen.start(SheetJob::Save, &app);
    settle(&mut screen, &mut app);
    // derived: the message is "{field} needs a column." with the field Taxability.
    assert_eq!(screen.error(), Some("Taxability needs a column."));
    assert_eq!(screen.template_names(), Vec::<String>::new());
}

/// A template with GST columns is saved, loaded into an empty form, saved again, and still has
/// its GST column: the preview of a sheet without that column names it.
#[test]
fn a_template_with_gst_columns_survives_load_and_save() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let mut app = app_of(&path);
    let mut first = SheetImportScreen::default();
    settle(&mut first, &mut app);
    first.fill(
        SheetKind::Masters,
        "Sales ledgers",
        "",
        &[
            "Name",
            "Group",
            "",
            "",
            "",
            "Tax status",
            "Rate",
            "HSN",
            "Nature",
            "RCM",
        ],
    );
    first.start(SheetJob::Save, &app);
    settle(&mut first, &mut app);
    assert_eq!(first.error(), None);

    // A second screen loads it and saves it again without touching a field.
    let mut second = SheetImportScreen::default();
    settle(&mut second, &mut app);
    assert_eq!(second.template_names(), ["Sales ledgers"]);
    second.start(SheetJob::Save, &app);
    settle(&mut second, &mut app);
    assert_eq!(second.error(), None);

    // A third screen loads the saved copy; a sheet with no "Tax status" header is refused by
    // name, which it would not be had the column been lost.
    let sheet = files.path().join("no-tax.csv");
    std::fs::write(&sheet, "Name,Group\nA,Sales Accounts\n").unwrap();
    let mut third = SheetImportScreen::default();
    settle(&mut third, &mut app);
    third.fill(
        SheetKind::Masters,
        "Sales ledgers",
        sheet.to_str().unwrap(),
        &[],
    );
    third.start(SheetJob::Preview, &app);
    settle(&mut third, &mut app);
    let error = third.error().unwrap_or_default().to_owned();
    assert!(error.contains("Tax status"), "{error}");
}

/// Round s81: the Stock items mapping lists the five GST fields after the six it had.
#[test]
fn the_stock_items_mapping_lists_the_gst_fields() {
    let mut s = SheetImportScreen::default();
    s.fill(SheetKind::StockItems, "", "", &[]);
    // derived: the six fields from before, then HSN/SAC, Taxability, Rate, Applicable from and
    // Reverse charge (the mock's `ca.sheet-item-gst`).
    assert_eq!(
        s.field_labels(),
        [
            "Name",
            "Under (stock group)",
            "Unit",
            "Opening quantity",
            "Opening rate",
            "Godown",
            "HSN/SAC",
            "Taxability",
            "Rate",
            "Applicable from",
            "Reverse charge"
        ]
    );
}

/// A Rate column with no Taxability column is refused naming Taxability and nothing is saved; an
/// HSN/SAC column alone is saved.
#[test]
fn an_item_gst_column_without_taxability_is_refused_but_hsn_alone_is_saved() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let mut app = app_of(&path);
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, &mut app);
    screen.fill(
        SheetKind::StockItems,
        "Items",
        "",
        &["Item", "", "Unit", "", "", "", "", "", "Rate"],
    );
    screen.start(SheetJob::Save, &app);
    settle(&mut screen, &mut app);
    // derived: the message is "{field} needs a column." with the field Taxability.
    assert_eq!(screen.error(), Some("Taxability needs a column."));
    assert_eq!(screen.template_names(), Vec::<String>::new());
    screen.fill(
        SheetKind::StockItems,
        "Items",
        "",
        // Every field is given: a field left out keeps what was typed, here the Rate column.
        &["Item", "", "Unit", "", "", "", "HSN", "", "", "", ""],
    );
    screen.start(SheetJob::Save, &app);
    settle(&mut screen, &mut app);
    assert_eq!(screen.error(), None);
    assert_eq!(screen.template_names(), ["Items"]);
}

/// A stock items template with GST columns is saved, loaded into an empty form and saved again,
/// and still has its GST columns: a sheet with no "HSN" header is refused naming it, which it would
/// not be had the columns been lost.
#[test]
fn an_item_template_with_gst_columns_survives_load_and_save() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let mut app = app_of(&path);
    let mut first = SheetImportScreen::default();
    settle(&mut first, &mut app);
    first.fill(
        SheetKind::StockItems,
        "Items with GST",
        "",
        &[
            "Item",
            "",
            "Unit",
            "",
            "",
            "",
            "HSN",
            "Tax status",
            "Rate",
            "From",
            "RCM",
        ],
    );
    first.start(SheetJob::Save, &app);
    settle(&mut first, &mut app);
    assert_eq!(first.error(), None);
    let mut second = SheetImportScreen::default();
    settle(&mut second, &mut app);
    second.start(SheetJob::Save, &app);
    settle(&mut second, &mut app);
    assert_eq!(second.error(), None);
    let sheet = files.path().join("no-tax.csv");
    std::fs::write(&sheet, "Item,Unit\nA,pcs\n").unwrap();
    let mut third = SheetImportScreen::default();
    settle(&mut third, &mut app);
    third.fill(
        SheetKind::StockItems,
        "Items with GST",
        sheet.to_str().unwrap(),
        &[],
    );
    third.start(SheetJob::Preview, &app);
    settle(&mut third, &mut app);
    let error = third.error().unwrap_or_default().to_owned();
    assert!(
        error.contains("HSN") || error.contains("Tax status"),
        "{error}"
    );
}

/// A row of the preview: its sheet row, its cells and why it would not go in.
type PreviewRow = (u32, Vec<String>, Option<String>);

fn preview_of(
    app: &mut AppCtx,
    kind: SheetKind,
    file: &Path,
    columns: &[&str],
) -> (Vec<String>, Vec<PreviewRow>) {
    let mut screen = SheetImportScreen::default();
    settle(&mut screen, app);
    screen.fill(kind, "Template", file.to_str().unwrap(), columns);
    screen.start(SheetJob::Preview, app);
    settle(&mut screen, app);
    let (heads, lines) = screen.preview_lines();
    let lines = lines
        .into_iter()
        .map(|l| (l.row, l.cells, l.exception))
        .collect();
    (heads, lines)
}

/// The preview of a stock items sheet with GST columns lists the values each ready row would set,
/// as the API planned them.
#[test]
fn the_item_preview_lists_the_gst_values_a_row_would_set() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let sheet = files.path().join("items.csv");
    std::fs::write(
        &sheet,
        "Item,Unit,HSN,Tax,Rate,From,RCM\n\
         Cement,pcs,2523,Taxable,18,01-04-2026,No\n\
         Pipes,pcs,3917,Taxable,,01-04-2026,No\n",
    )
    .unwrap();
    let mut app = app_of(&path);
    let (heads, lines) = preview_of(
        &mut app,
        SheetKind::StockItems,
        &sheet,
        &[
            "Item", "", "Unit", "", "", "", "HSN", "Tax", "Rate", "From", "RCM",
        ],
    );
    // derived: the five heads as before, then the five GST ones; Cement is ready with its values
    // as the cells give them (18 percent, from 1 April 2026), Pipes is an exception and shows none.
    assert_eq!(
        heads,
        [
            "Name",
            "Group",
            "Unit",
            "Qty",
            "Rate",
            "Taxability",
            "GST rate",
            "HSN/SAC",
            "Applicable from",
            "Reverse charge"
        ]
    );
    assert_eq!(
        lines[0].1,
        [
            "Cement",
            "",
            "pcs",
            "",
            "",
            "Taxable",
            "18%",
            "2523",
            "2026-04-01",
            "No"
        ]
    );
    assert_eq!(lines[1].1[5..], ["", "", "", "", ""]);
    assert_eq!(lines[1].0, 3);
    assert_eq!(
        lines[1].2.as_deref(),
        Some("a taxable row needs its rate; it is not guessed")
    );
}

/// The preview of a ledgers sheet with GST columns lists the values each ready row would set.
#[test]
fn the_ledger_preview_lists_the_gst_values_a_row_would_set() {
    let files = tempfile::tempdir().unwrap();
    let path = books(files.path());
    let sheet = files.path().join("ledgers.csv");
    std::fs::write(
        &sheet,
        "Name,Group,Tax,Rate,HSN\n\
         Export sales,Sales Accounts,Taxable,18,9983\n\
         Exempt sales,Sales Accounts,Exempt,,\n",
    )
    .unwrap();
    let mut app = app_of(&path);
    let (heads, lines) = preview_of(
        &mut app,
        SheetKind::Masters,
        &sheet,
        &["Name", "Group", "", "", "", "Tax", "Rate", "HSN"],
    );
    // derived: the four heads as before, then the five GST ones; the reverse-charge column is not
    // mapped, so a ready row with GST details is No.
    assert_eq!(
        heads,
        [
            "Name",
            "Group",
            "Opening",
            "Dr/Cr",
            "Taxability",
            "GST rate",
            "HSN/SAC",
            "Nature of transaction",
            "Reverse charge"
        ]
    );
    assert_eq!(
        lines[0].1,
        [
            "Export sales",
            "Sales Accounts",
            "",
            "",
            "Taxable",
            "18%",
            "9983",
            "",
            "No"
        ]
    );
    assert_eq!(
        lines[1].1,
        [
            "Exempt sales",
            "Sales Accounts",
            "",
            "",
            "Exempt",
            "",
            "",
            "",
            "No"
        ]
    );
}
