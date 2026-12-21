//! Round s110: importing the same thing twice never doubles a figure in silence.
//!
//! Provenance: `derived`. The company, its file and its sheets are fictional. The help says a
//! voucher "gets imported once" when it came from another company
//! (<https://help.tallysolutions.com/import-data-faq/>, read 2026-12-21); a second copy of a
//! voucher counts its amounts twice, so the figures after a second import must be those after the
//! first. The counts are worked out by hand from the vouchers in each test.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, Command, FileImportSummary, MappingTemplate, MasterBehaviour, SheetColumn,
    SheetMapping, VoucherBehaviour, VoucherColumns, XmlImport,
};
use ledgerly_core::{Clock, CompanyId, DrCr, LedgerId, Outcome, Paise, SignedAmount, StateCode};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(101);
const SALES: LedgerId = LedgerId(102);

fn company(name: &str) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: name.to_owned(),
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

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
    let group = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap();
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group.id),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

/// A company with a till and a sales ledger.
fn shop(dir: &Path, name: &str) -> Api {
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api =
        Api::create(&dir.join(format!("{name}.ledgerly")), &company(name), clock).unwrap();
    for l in [
        ledger(CASH, "Till", ReservedGroup::CashInHand),
        ledger(SALES, "Counter Sales", ReservedGroup::SalesAccounts),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    api
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// Rs 500 received over the counter on 2 May 2026.
fn receipt() -> Voucher {
    let vt = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Receipt)
        .unwrap();
    let amount = Paise::new(50_000);
    Voucher {
        id: ledgerly_core::VoucherId(0),
        type_id: vt.id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 05 - 02),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "over the counter".into(),
        ledger_lines: vec![
            line(CASH, SignedAmount::dr(amount)),
            line(SALES, SignedAmount::cr(amount)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn post(api: &mut Api) {
    post_as(api, "over the counter");
}

fn post_as(api: &mut Api, narration: &str) {
    let mut v = receipt();
    v.narration = narration.into();
    v.id = ledgerly_core::VoucherId(books(api).vouchers.len() as u64 + 1);
    ok(api.execute(Command::PostVoucher(v)));
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

/// What the till holds, debit positive.
fn till(api: &Api) -> i64 {
    let b = books(api);
    let id = b
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Till")
        .unwrap()
        .id;
    b.vouchers
        .values()
        .flat_map(|v| &v.ledger_lines)
        .filter(|l| l.ledger == id)
        .map(|l| match l.amount.side {
            DrCr::Dr => l.amount.amount.get(),
            DrCr::Cr => -l.amount.amount.get(),
        })
        .sum()
}

fn export(api: &Api, dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let out = dir.join(name);
    std::fs::create_dir(&out).unwrap();
    let s = ok(api.export_tally_xml(&out));
    (s.masters_path, s.vouchers_path)
}

fn import(api: &mut Api, what: XmlImport, path: &Path) -> FileImportSummary {
    ok(api.import_tally_xml_file(what, path))
}

fn once() -> XmlImport {
    XmlImport::default_transactions()
}

// derived: two equal receipts of 500 leave 1,000 in the till, in the company they came from and in
// the one they go to, however often the file is imported.
#[test]
fn a_file_this_app_exported_is_imported_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = shop(dir.path(), "a");
    post(&mut a);
    post(&mut a);
    let (masters, vouchers) = export(&a, dir.path(), "out");
    let mut b = shop(dir.path(), "b");
    import(
        &mut b,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &masters,
    );
    let first = import(&mut b, once(), &vouchers);
    assert_eq!((first.created, first.repeats.len()), (2, 0), "{first}");
    let again = import(&mut b, once(), &vouchers);
    assert_eq!((again.created, again.ignored), (0, 2), "{again}");
    assert_eq!(till(&b), 100_000);

    // Back into the company it came from, with and without overwrite.
    let back = import(&mut a, once(), &vouchers);
    assert_eq!((back.created, back.ignored), (0, 2), "{back}");
    let over = import(
        &mut a,
        XmlImport::Transactions(VoucherBehaviour {
            overwrite_same_guid: true,
        }),
        &vouchers,
    );
    assert_eq!((over.created, over.errors), (0, 0), "{over}");
    assert_eq!(till(&a), 100_000);
    assert!(books(&a).vouchers.values().all(|v| v.tally.is_none()));
}

// derived: both companies number their first voucher 1, and each has one receipt of 500; the two
// are different vouchers, so a third company that takes both holds 1,000.
#[test]
fn two_companies_vouchers_are_not_taken_for_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = shop(dir.path(), "a");
    let mut b = shop(dir.path(), "b");
    post(&mut a);
    post_as(&mut b, "evening");
    let (_, from_a) = export(&a, dir.path(), "from-a");
    let (_, from_b) = export(&b, dir.path(), "from-b");
    let mut c = shop(dir.path(), "c");
    assert_eq!(import(&mut c, once(), &from_a).created, 1);
    let second = import(&mut c, once(), &from_b);
    assert_eq!((second.created, second.ignored), (1, 0), "{second}");
    assert_eq!(till(&c), 100_000);
}

// derived: with the identity taken out, the first import brings in both equal receipts (1,000: they
// are two in the file); the second finds both already there, posts nothing and names them; the
// user then says they are new, and the till holds 2,000.
#[test]
fn a_voucher_with_no_identity_is_named_and_left_to_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = shop(dir.path(), "a");
    post(&mut a);
    post(&mut a);
    let (_, vouchers) = export(&a, dir.path(), "out");
    let mut text = std::fs::read_to_string(&vouchers).unwrap();
    while let Some(at) = text.find("<GUID>") {
        let end = text.find("</GUID>").unwrap() + "</GUID>".len();
        text.replace_range(at..end, "");
    }
    let bare = dir.path().join("bare.xml");
    std::fs::write(&bare, text).unwrap();
    let mut b = shop(dir.path(), "b");
    assert_eq!(import(&mut b, once(), &bare).created, 2);
    let again = import(&mut b, once(), &bare);
    assert_eq!((again.created, again.repeats.len()), (0, 2), "{again}");
    assert!(
        again.repeats[0].note.object.contains("dated 2026-05-02"),
        "{again}"
    );
    assert_eq!(till(&b), 100_000);
    let taken = ok(b.bring_in_repeats(&bare, again.repeats));
    assert_eq!((taken.created, taken.errors), (2, 0), "{taken}");
    assert_eq!(till(&b), 200_000);
}

/// A voucher of `kind` numbered `number`: Rs 100 more on the till, from counter sales.
fn written(kind: &str, number: &str, guid: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{guid}</GUID><DATE>20260601</DATE>\
         <VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME><VOUCHERNUMBER>{number}</VOUCHERNUMBER>\
         <PARTYLEDGERNAME>Till</PARTYLEDGERNAME>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Till</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-100.00</AMOUNT></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Counter Sales</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>100.00</AMOUNT></LEDGERENTRIES.LIST>\
         </VOUCHER>"
    )
}

// derived: CGST Rules, rule 46(b), makes the serial number a particular of the invoice, so SI/0350
// stays SI/0350. A receipt's number is no such particular, and its automatic type numbers it (the
// import FAQ), so R-9 becomes the year's first receipt, 1. A second SI/0350 in the year cannot
// have that number; no sales number here ends in plain digits, so it becomes 1. Both changes are
// said, with both numbers.
#[test]
fn an_invoice_keeps_its_number_and_every_changed_number_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = shop(dir.path(), "a");
    let path = dir.path().join("numbers.xml");
    let body = [
        written("Sales", "SI/0350", "g-1"),
        written("Receipt", "R-9", "g-2"),
        written("Sales", "SI/0350", "g-3"),
    ]
    .concat();
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>{body}</TALLYMESSAGE>\
             </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    let s = import(&mut api, once(), &path);
    assert_eq!((s.created, s.errors), (3, 0), "{s}");
    let numbers: Vec<String> = books(&api)
        .vouchers
        .values()
        .map(|v| v.number.as_deref().unwrap().to_owned())
        .collect();
    assert_eq!(numbers, ["SI/0350", "1", "1"]);
    let said: Vec<&str> = s.renumbered.iter().map(|n| n.note.as_str()).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].contains("number R-9 in the file and number 1 here"),
        "{said:?}"
    );
    assert!(
        said[1].contains("number SI/0350 in the file and number 1 here"),
        "{said:?}"
    );
    assert!(said[1].contains("already exists"), "{said:?}");
}

fn sheet() -> MappingTemplate {
    let col = |t: &str| SheetColumn::Header(t.to_owned());
    MappingTemplate {
        name: "Till sheet".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: col("Date"),
            voucher_type: col("Type"),
            number: None,
            party: None,
            ledger: col("Ledger"),
            amount: col("Amount"),
            side: col("Side"),
            narration: None,
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    }
}

// derived: the sheet holds two equal receipts of 500 and one of 200: 1,200 in the till. Imported
// again with one new receipt of 50 the first three are named at their rows (2, 4 and 6) and left
// out, so the till holds 1,250. Brought in because the user says so, they add 1,200: 2,450.
#[test]
fn a_sheet_with_no_numbers_is_not_doubled_and_the_repeats_are_the_users_choice() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = shop(dir.path(), "a");
    let mut rows = "Date,Type,Ledger,Amount,Side\n".to_owned();
    let add = |rows: &mut String, amount: u32| {
        rows.push_str("02-05-2026,Receipt,Till,");
        rows.push_str(&amount.to_string());
        rows.push_str(",Dr\n,,Counter Sales,");
        rows.push_str(&amount.to_string());
        rows.push_str(",Cr\n");
    };
    for amount in [500, 500, 200] {
        add(&mut rows, amount);
    }
    let path = dir.path().join("till.csv");
    std::fs::write(&path, &rows).unwrap();
    let first = ok(api.import_sheet(&sheet(), &path));
    assert_eq!((first.created, first.repeats.len()), (3, 0), "{first:?}");
    assert_eq!(till(&api), 120_000);

    add(&mut rows, 50);
    std::fs::write(&path, &rows).unwrap();
    let plan = ok(api.preview_sheet_import(&sheet(), &path));
    let at: Vec<u32> = plan.repeats.iter().map(|r| r.row).collect();
    assert_eq!((at, plan.vouchers.len()), (vec![2, 4, 6], 1));
    let again = ok(api.import_sheet(&sheet(), &path));
    assert_eq!((again.created, again.repeats.len()), (1, 3), "{again:?}");
    assert!(
        again.repeats[0].reason.contains("dated 2026-05-02"),
        "{again:?}"
    );
    assert_eq!(till(&api), 125_000);

    let taken = ok(api.bring_in_sheet_repeats("Till sheet", again.repeats));
    assert_eq!((taken.created, taken.exceptions.len()), (3, 0), "{taken:?}");
    assert_eq!(till(&api), 245_000);
}

// derived: counted as a spreadsheet does, with the empty lines: a title is on row 1, nothing on row
// 2, the headings on row 3, a receipt on rows 4 and 5, nothing on row 6, and a row with an amount
// that is none on row 7. Both ways a file ends its lines give the same rows.
#[test]
fn an_empty_line_of_a_csv_file_is_a_row() {
    let rows = "Till for May\n\nDate,Type,Ledger,Amount,Side\n\
                02-05-2026,Receipt,Till,500,Dr\n,,Counter Sales,500,Cr\n\n\
                03-05-2026,Receipt,Till,five,Dr\n";
    for text in [rows.to_owned(), rows.replace('\n', "\r\n")] {
        let dir = tempfile::tempdir().unwrap();
        let api = shop(dir.path(), "a");
        let path = dir.path().join("till.csv");
        std::fs::write(&path, text).unwrap();
        let template = MappingTemplate {
            header_row: 3,
            ..sheet()
        };
        let plan = ok(api.preview_sheet_import(&template, &path));
        let good: Vec<u32> = plan.vouchers.iter().map(|(row, _)| *row).collect();
        let bad: Vec<u32> = plan.exceptions.iter().map(|e| e.row).collect();
        assert_eq!((good, bad), (vec![4], vec![7]), "{:?}", plan.exceptions);
    }
}

fn masters(api: &mut Api, dir: &Path, ledgers: &str) -> FileImportSummary {
    let path = dir.join("masters.xml");
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>{ledgers}</TALLYMESSAGE>\
             </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    import(
        api,
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &path,
    )
}

fn ledger_xml(name: &str, parent: &str, opening: &str) -> String {
    format!(
        "<LEDGER NAME=\"{name}\"><NAME>{name}</NAME><PARENT>{parent}</PARENT>\
         <OPENINGBALANCE>{opening}</OPENINGBALANCE></LEDGER>"
    )
}

// derived: Till exists with no opening; the file's -48215.50 is a debit of 48,215.50. Counter Sales
// exists too and the file's opening is zero, which loses nothing.
#[test]
fn an_opening_balance_that_ignore_duplicates_leaves_out_is_named_with_its_amount() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = shop(dir.path(), "a");
    let s = masters(
        &mut api,
        dir.path(),
        &[
            ledger_xml("Till", "Cash-in-Hand", "-48215.50"),
            ledger_xml("Counter Sales", "Sales Accounts", "0"),
        ]
        .concat(),
    );
    assert_eq!((s.created, s.ignored), (0, 2), "{s}");
    let note = |name: &str| {
        let found = s.ignored_notes.iter().find(|n| n.object.contains(name));
        found.unwrap().note.clone()
    };
    assert!(
        note("Till").contains("48,215.50 Dr was not brought in"),
        "{s}"
    );
    assert_eq!(
        note("Counter Sales"),
        "a ledger of this name exists; it is kept"
    );
}

// derived: City Bank is under Bank Accounts and the file gives no account number; "till" differs
// from Till only in its capital. Both come in, and each is named once.
#[test]
fn a_bank_ledger_with_no_details_and_a_name_in_other_capitals_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = shop(dir.path(), "a");
    let s = masters(
        &mut api,
        dir.path(),
        &[
            ledger_xml("City Bank", "Bank Accounts", "0"),
            ledger_xml("till", "Cash-in-Hand", "0"),
        ]
        .concat(),
    );
    assert_eq!(s.created, 2, "{s}");
    let said: Vec<String> = s.warnings.iter().map(ToString::to_string).collect();
    let about = |a: &str, b: &str| {
        said.iter()
            .filter(|w| w.contains(a) && w.contains(b))
            .count()
    };
    assert_eq!(about("City Bank", "bank reconciliation"), 1, "{said:?}");
    assert_eq!(about("'till'", "other capitals"), 1, "{said:?}");
    assert_eq!(said.len(), 2, "{said:?}");
}
