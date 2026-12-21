//! S23: importing masters and vouchers from a CSV or XLSX sheet through a saved mapping template
//! (gap report blocker 7, CA workflow).
//!
//! Provenance. Behaviour is modelled on the public help, read 2026-11-27:
//! - <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>:
//!   templates are made separately for masters and transactions, each field is mapped "to an
//!   Excel column header or column letter", and for accounting masters "Name" and "Group Name"
//!   are mandatory; templates are saved and altered by name;
//! - <https://help.tallysolutions.com/import-data-using-any-excel-file/>: dependent masters (the
//!   parent group) must already exist, and a Preview Import Summary shows what will be imported
//!   before anything is.
//!
//! Every sheet here is a fictional fixture built in the test. Expected values are `derived` by
//! hand from the rows: `1,500.00` Dr is 150,000 paise on the debit side, and so on.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, Command, MappingTemplate, MasterColumns, SheetColumn, SheetMapping,
    VoucherColumns,
};
use ledgerly_core::{Clock, CompanyId, DrCr, Outcome, Paise, SignedAmount, StateCode};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BillRefKind, BillWiseConfig, Books, Company, EntityKind, Features, Ledger,
    NegativeStockPolicy, ReservedGroup,
};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Sheet Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn setup() -> (tempfile::TempDir, PathBuf, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sheet.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = ok(Api::create_company(&path, &company(), clock));
    (dir, path, api)
}

fn write(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

fn ledger<'a>(b: &'a Books, name: &str) -> &'a Ledger {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("ledger {name}"))
}

fn header(text: &str) -> SheetColumn {
    SheetColumn::Header(text.to_owned())
}

fn masters_template() -> MappingTemplate {
    MappingTemplate {
        name: "Party list".to_owned(),
        sheet: None,
        header_row: 2,
        mapping: SheetMapping::Masters(MasterColumns {
            name: header("Party"),
            group: header("Under"),
            opening: Some(header("Opening")),
            opening_side: Some(header("Dr/Cr")),
            bill_wise: Some(header("Bill-wise")),
            gst: None,
        }),
    }
}

/// A letterhead line, then the header row (row 2), then four ledgers; row 5 names a group that
/// is not in the books.
const MASTERS_CSV: &str = "Party list exported 2026-11-20,,,,\n\
Party,Under,Opening,Dr/Cr,Bill-wise\n\
Asha Traders,Sundry Debtors,\"1,500.00\",Dr,Yes\n\
Kiran Stores,Sundry Creditors,250.5,Cr,No\n\
Nowhere Ltd,Branch Debtors,,,\n\
Office Rent,Indirect Expenses,,,\n";

#[test]
fn a_preview_lists_what_would_be_imported_and_changes_nothing() {
    let (dir, _path, api) = setup();
    let file = write(dir.path(), "parties.csv", MASTERS_CSV);
    let before = books(&api).masters.ledgers.len();
    let plan = ok(api.preview_sheet_import(&masters_template(), &file));
    assert_eq!(plan.ledgers.len(), 3);
    assert_eq!(plan.exceptions.len(), 1);
    assert_eq!(plan.exceptions[0].row, 5);
    assert!(plan.exceptions[0].reason.contains("Branch Debtors"));
    assert_eq!(books(&api).masters.ledgers.len(), before);
}

#[test]
fn ledgers_come_in_from_a_csv_by_column_header_and_each_bad_row_is_listed() {
    let (dir, _path, mut api) = setup();
    let file = write(dir.path(), "parties.csv", MASTERS_CSV);
    let s = ok(api.import_sheet(&masters_template(), &file));
    assert_eq!(s.created, 3);
    assert_eq!(s.exceptions.len(), 1);
    let b = books(&api);
    let asha = ledger(&b, "Asha Traders");
    assert_eq!(asha.opening, SignedAmount::dr(Paise::new(150_000)));
    assert!(asha.bill_wise.is_some());
    let debtors = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SundryDebtors))
        .unwrap()
        .id;
    assert_eq!(asha.group, Some(debtors));
    let kiran = ledger(&b, "Kiran Stores");
    assert_eq!(kiran.opening, SignedAmount::cr(Paise::new(25_050)));
    assert!(kiran.bill_wise.is_none());
    assert_eq!(ledger(&b, "Office Rent").opening.amount, Paise::ZERO);
}

#[test]
fn a_ledger_that_exists_is_an_exception_not_an_overwrite() {
    let (dir, _path, mut api) = setup();
    let file = write(dir.path(), "parties.csv", MASTERS_CSV);
    ok(api.import_sheet(&masters_template(), &file));
    let again = ok(api.import_sheet(&masters_template(), &file));
    assert_eq!(again.created, 0);
    assert!(
        again
            .exceptions
            .iter()
            .any(|e| e.row == 3 && e.reason.contains("already")),
        "{:?}",
        again.exceptions
    );
}

#[test]
fn a_required_column_that_is_not_in_the_header_row_stops_the_import() {
    let (dir, _path, mut api) = setup();
    let file = write(
        dir.path(),
        "parties.csv",
        "x\nParty,Group\nA,Sundry Debtors\n",
    );
    match api.import_sheet(&masters_template(), &file) {
        Err(ApiError::FileImport { reason, .. }) => assert!(reason.contains("Under"), "{reason}"),
        other => panic!("expected a file error, got {other:?}"),
    }
}

fn add_parties(api: &mut Api) {
    let debtors = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SundryDebtors))
        .unwrap()
        .id;
    let sales = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SalesAccounts))
        .unwrap()
        .id;
    let mut asha = Ledger {
        ineligible_itc: None,
        id: ledgerly_core::LedgerId(0),
        name: "Asha Traders".to_owned(),
        aliases: Vec::new(),
        group: Some(debtors),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: Some(BillWiseConfig {
            default_credit_days: None,
        }),
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    };
    ok(api.execute(Command::CreateLedger(asha.clone())));
    "Sales".clone_into(&mut asha.name);
    asha.group = Some(sales);
    asha.bill_wise = None;
    ok(api.execute(Command::CreateLedger(asha)));
}

fn vouchers_template(columns: VoucherColumns) -> MappingTemplate {
    MappingTemplate {
        name: "Day sheet".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Transactions(columns),
    }
}

fn by_header() -> VoucherColumns {
    VoucherColumns {
        date: header("Date"),
        voucher_type: header("Type"),
        number: Some(header("No")),
        party: Some(header("Party")),
        ledger: header("Ledger"),
        amount: header("Amount"),
        side: header("Dr/Cr"),
        narration: Some(header("Narration")),
        bill_type: Some(header("Ref type")),
        bill_name: Some(header("Ref")),
        transaction_type: None,
        inst_no: None,
        inst_date: None,
    }
}

/// Two vouchers over four rows: each voucher's second row leaves date, type and number blank and
/// belongs to the voucher above (ledger details from multiple rows). The third voucher does not
/// balance (Dr 100, Cr 90) and is refused whole.
const VOUCHERS_CSV: &str = "Date,Type,No,Party,Ledger,Amount,Dr/Cr,Narration,Ref type,Ref\n\
02-05-2026,Sales,S-1,Asha Traders,Asha Traders,\"1,000.00\",Dr,first sale,New Ref,S-1\n\
,,,,Sales,1000,Cr,,,\n\
2026-05-20,Receipt,R-1,Asha Traders,Cash,600,Dr,part payment,,\n\
,,,,Asha Traders,600,Cr,,Agst Ref,S-1\n\
2026-05-21,Journal,J-1,,Cash,100,Dr,,,\n\
,,,,Sales,90,Cr,,,\n";

#[test]
fn vouchers_come_in_from_several_rows_each_and_an_unbalanced_one_is_refused_whole() {
    let (dir, _path, mut api) = setup();
    add_parties(&mut api);
    let file = write(dir.path(), "day.csv", VOUCHERS_CSV);
    let s = ok(api.import_sheet(&vouchers_template(by_header()), &file));
    assert_eq!(s.created, 2, "{:?}", s.exceptions);
    assert_eq!(s.exceptions.len(), 1, "{:?}", s.exceptions);
    assert_eq!(s.exceptions[0].row, 6);
    let b = books(&api);
    assert_eq!(b.vouchers.len(), 2);
    let sale = b
        .vouchers
        .values()
        .find(|v| &*v.narration == "first sale")
        .unwrap();
    assert_eq!(sale.date, date!(2026 - 05 - 02));
    assert_eq!(sale.ledger_lines.len(), 2);
    let party_line = &sale.ledger_lines[0];
    assert_eq!(party_line.amount, SignedAmount::dr(Paise::new(100_000)));
    assert_eq!(party_line.bills.len(), 1);
    assert_eq!(party_line.bills[0].kind, BillRefKind::New);
    assert_eq!(party_line.bills[0].name, "S-1");
    let receipt = b
        .vouchers
        .values()
        .find(|v| &*v.narration == "part payment")
        .unwrap();
    let back = &receipt.ledger_lines[1];
    assert_eq!(back.amount.side, DrCr::Cr);
    assert_eq!(back.bills[0].kind, BillRefKind::Against);
    assert_eq!(back.bills[0].amount, SignedAmount::cr(Paise::new(60_000)));
}

#[test]
fn a_saved_template_is_kept_in_the_company_and_found_by_name_after_reopening() {
    let (dir, path, mut api) = setup();
    ok(api.save_mapping_template(&masters_template()));
    ok(api.save_mapping_template(&vouchers_template(by_header())));
    drop(api);
    let mut api = Api::open(&path).unwrap();
    let saved = ok(api.mapping_templates());
    let names: Vec<&str> = saved.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Day sheet", "Party list"]);
    assert_eq!(saved[1], masters_template());
    ok(api.delete_mapping_template("Party list"));
    assert_eq!(ok(api.mapping_templates()).len(), 1);
    let _ = dir;
}

#[test]
fn an_xlsx_sheet_is_read_by_column_letter() {
    let (dir, _path, mut api) = setup();
    add_parties(&mut api);
    let file = dir.path().join("day.xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("Entries").unwrap();
    let date_format = rust_xlsxwriter::Format::new().set_num_format("dd-mm-yyyy");
    let day = rust_xlsxwriter::ExcelDateTime::from_ymd(2026, 6, 1).unwrap();
    ws.write_string(0, 0, "Day").unwrap();
    ws.write_datetime_with_format(1, 0, &day, &date_format)
        .unwrap();
    ws.write_string(1, 1, "Payment").unwrap();
    ws.write_string(1, 2, "Sales").unwrap();
    ws.write_number(1, 3, 2500.75).unwrap();
    ws.write_string(1, 4, "Dr").unwrap();
    ws.write_string(2, 2, "Cash").unwrap();
    ws.write_number(2, 3, 2500.75).unwrap();
    ws.write_string(2, 4, "Cr").unwrap();
    wb.save(&file).unwrap();
    let letter = |l: &str| SheetColumn::Letter(l.to_owned());
    let t = MappingTemplate {
        name: "Bank sheet".to_owned(),
        sheet: Some("Entries".to_owned()),
        header_row: 1,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: letter("A"),
            voucher_type: letter("B"),
            number: None,
            party: None,
            ledger: letter("C"),
            amount: letter("D"),
            side: letter("E"),
            narration: None,
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    };
    let s = ok(api.import_sheet(&t, &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let b = books(&api);
    let v = b.vouchers.values().next().unwrap();
    assert_eq!(v.date, date!(2026 - 06 - 01));
    assert_eq!(
        v.ledger_lines[0].amount,
        SignedAmount::dr(Paise::new(250_075))
    );
}

#[test]
fn an_amount_with_three_decimals_is_an_exception_not_a_rounded_figure() {
    let (dir, _path, mut api) = setup();
    let file = write(
        dir.path(),
        "parties.csv",
        "x\nParty,Under,Opening,Dr/Cr,Bill-wise\nOdd,Sundry Debtors,10.005,Dr,No\n",
    );
    let s = ok(api.import_sheet(&masters_template(), &file));
    assert_eq!(s.created, 0);
    assert_eq!(s.exceptions[0].row, 3);
}

/// The preview lists every data row, ready or not, as the sheet holds it: "the preview of what
/// will get imported based on the selected file"
/// (<https://help.tallysolutions.com/import-data/import-data-using-any-excel-file/>, read
/// 2026-11-28). A voucher's later rows belong to its first row, which decides whether they go in.
#[test]
fn the_preview_lists_every_row_with_the_row_that_decides_it() {
    // provenance: derived from VOUCHERS_CSV plus two rows: row 8 names a ledger the company does
    // not have, so the voucher of rows 8 and 9 is an exception at row 8.
    let (dir, _path, mut api) = setup();
    add_parties(&mut api);
    let body =
        format!("{VOUCHERS_CSV}2026-05-22,Payment,P-1,,Nowhere,50,Dr,,,\n,,,,Cash,50,Cr,,,\n");
    let file = write(dir.path(), "day.csv", &body);
    let template = vouchers_template(by_header());
    let plan = ok(api.preview_sheet_import(&template, &file));
    assert_eq!(
        template.mapping.shown_fields(),
        ["Date", "Type", "Ledger", "Amount", "Dr/Cr"]
    );
    let rows: Vec<(u32, u32, Vec<&str>)> = plan
        .rows
        .iter()
        .map(|r| (r.row, r.owner, r.cells.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        rows,
        [
            (
                2,
                2,
                vec!["02-05-2026", "Sales", "Asha Traders", "1,000.00", "Dr"]
            ),
            (3, 2, vec!["", "", "Sales", "1000", "Cr"]),
            (4, 4, vec!["2026-05-20", "Receipt", "Cash", "600", "Dr"]),
            (5, 4, vec!["", "", "Asha Traders", "600", "Cr"]),
            (6, 6, vec!["2026-05-21", "Journal", "Cash", "100", "Dr"]),
            (7, 6, vec!["", "", "Sales", "90", "Cr"]),
            (8, 8, vec!["2026-05-22", "Payment", "Nowhere", "50", "Dr"]),
            (9, 8, vec!["", "", "Cash", "50", "Cr"]),
        ]
    );
    assert_eq!(
        plan.exceptions.iter().map(|e| e.row).collect::<Vec<_>>(),
        [8]
    );
}

// derived (round s110): the user said that the payment of 12 May does not repeat the one of 10 May,
// then deleted it. A payment of 14 May from a sheet is a new one nobody has answered for: it does
// not take the deleted one's id, so rule D-02 (same ledger, amount and words within 30 days) asks.
#[test]
fn a_payment_from_a_sheet_does_not_take_the_answer_of_a_deleted_one() {
    let (dir, _path, mut api) = setup();
    add_parties(&mut api);
    let today = date!(2026 - 05 - 20);
    let row = |day: &str| format!("{day},Payment,,,Sales,600,Dr,shop rent,,\n,,,,Cash,600,Cr,,,\n");
    let sheet = |rows: &str| {
        format!("Date,Type,No,Party,Ledger,Amount,Dr/Cr,Narration,Ref type,Ref\n{rows}")
    };
    let flagged = |api: &Api| match api.home_nudges(today).unwrap().duplicates {
        Outcome::Value(pairs) => pairs,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let both = sheet(&format!("{}{}", row("2026-05-10"), row("2026-05-12")));
    let file = write(dir.path(), "two.csv", &both);
    let s = ok(api.import_sheet(&vouchers_template(by_header()), &file));
    assert_eq!(s.created, 2, "{:?}", s.exceptions);
    let pair = flagged(&api).remove(0);
    ok(api.mark_not_duplicate(pair.first.id, pair.second.id, today));
    assert_eq!(flagged(&api), Vec::new());
    ok(api.execute(Command::DeleteVoucher(pair.second.id)));

    let file = write(dir.path(), "third.csv", &sheet(&row("2026-05-14")));
    let s = ok(api.import_sheet(&vouchers_template(by_header()), &file));
    assert_eq!(s.created, 1, "{:?}", s.exceptions);
    let asked = flagged(&api);
    assert_eq!(asked.len(), 1);
    assert_ne!(asked[0].second.id, pair.second.id);
}
