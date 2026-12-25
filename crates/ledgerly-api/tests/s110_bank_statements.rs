//! Round s110: statements that overlap, statements written newest line first, and vouchers with no
//! bank details of their own, each tried as CSV, XLSX and MT940.
//!
//! Provenance (`derived`): the company and its statements are written here. The balances are worked
//! out by hand in the comments. What a repeated line may do follows
//! <https://help.tallysolutions.com/faq-banking-tally/> (read 2026-12-21): when the details of a
//! voucher to be created exist in the books, the product asks before it goes on.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Write as _;
use std::path::PathBuf;

use ledgerly_api::{
    Api, ApiError, BankDetail, BankLineVoucher, BookedLine, Candidate, Command, CommandResult,
    incomplete_banks,
};
use ledgerly_core::{
    BankStatementId, Clock, CompanyId, Date, GroupId, Gstin, LedgerId, Outcome, Paise,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankAllocation, BankDetails, BaseVoucherKind, Books, Company, EntityKind, Features,
    GstRegistration, InstrumentKind, Ledger, LedgerLine, MatchKind, NegativeStockPolicy,
    ReservedGroup, TaxDetails, TaxLedgerKind, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);
const CHARGES: LedgerId = LedgerId(11);
const OTHER_BANK: LedgerId = LedgerId(12);

/// The three kinds of statement file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Csv,
    Xlsx,
    Mt940,
}

const KINDS: [Kind; 3] = [Kind::Csv, Kind::Xlsx, Kind::Mt940];

impl Kind {
    fn format(self) -> &'static str {
        match self {
            Kind::Csv => "generic-csv-split",
            Kind::Xlsx => "generic-xlsx-split",
            Kind::Mt940 => "generic-mt940",
        }
    }

    /// The row of the file's `n`th line, from 0: a sheet has one row of headers, the MT940 file
    /// below three fields before its first `:61:`.
    fn row(self, n: u32) -> u32 {
        match self {
            Kind::Csv | Kind::Xlsx => n + 2,
            Kind::Mt940 => n + 4,
        }
    }
}

/// A line: the date, what it adds to the balance (paise), the balance after it, the reference.
type Line = (Date, i64, i64, &'static str);

fn rupees(paise: i64) -> String {
    format!("{}.{:02}", paise / 100, paise % 100)
}

fn dmy(d: Date) -> String {
    format!("{:02}/{:02}/{}", d.day(), u8::from(d.month()), d.year())
}

fn yymmdd(d: Date) -> String {
    format!(
        "{:02}{:02}{:02}",
        d.year() % 100,
        u8::from(d.month()),
        d.day()
    )
}

/// The two amount cells of a line: withdrawal, deposit.
fn cells(change: i64) -> (String, String) {
    if change < 0 {
        (rupees(-change), String::new())
    } else {
        (String::new(), rupees(change))
    }
}

/// `lines`, in the order given, as a file of `kind`. Only the MT940 file states `opening` and
/// `closing`.
fn file(kind: Kind, opening: (Date, i64), closing: (Date, i64), lines: &[Line]) -> Vec<u8> {
    match kind {
        Kind::Csv => {
            let mut text = "Date,Value Date,Narration,Ref,Withdrawal,Deposit,Balance\n".to_owned();
            for (on, change, after, reference) in lines {
                let (out, back) = cells(*change);
                let day = dmy(*on);
                let after = rupees(*after);
                writeln!(
                    text,
                    "{day},{day},BANK LINE,{reference},{out},{back},{after}"
                )
                .unwrap();
            }
            text.into_bytes()
        }
        Kind::Xlsx => {
            let mut wb = rust_xlsxwriter::Workbook::new();
            let sheet = wb.add_worksheet();
            let heads = [
                "Date",
                "Narration",
                "Reference",
                "Withdrawal",
                "Deposit",
                "Balance",
            ];
            for (col, head) in (0_u16..).zip(heads) {
                sheet.write_string(0, col, head).unwrap();
            }
            for (row, (on, change, after, reference)) in (1_u32..).zip(lines) {
                let (out, back) = cells(*change);
                let texts = [
                    dmy(*on),
                    "BANK LINE".to_owned(),
                    (*reference).to_owned(),
                    out,
                    back,
                    rupees(*after),
                ];
                for (col, text) in (0_u16..).zip(texts) {
                    if !text.is_empty() {
                        sheet.write_string(row, col, text).unwrap();
                    }
                }
            }
            wb.save_to_buffer().unwrap()
        }
        Kind::Mt940 => {
            let comma = |paise: i64| rupees(paise).replace('.', ",");
            let mut text = format!(
                ":20:S1\r\n:25:0123456789\r\n:60F:C{}INR{}\r\n",
                yymmdd(opening.0),
                comma(opening.1)
            );
            for (on, change, _, reference) in lines {
                let side = if *change < 0 { 'D' } else { 'C' };
                let amount = comma(change.abs());
                let day = yymmdd(*on);
                write!(text, ":61:{day}{side}{amount}NTRFNONREF//{reference}\r\n").unwrap();
            }
            write!(
                text,
                ":62F:C{}INR{}\r\n",
                yymmdd(closing.0),
                comma(closing.1)
            )
            .unwrap();
            text.into_bytes()
        }
    }
}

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
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn voucher_type(kind: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == kind)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, under: ReservedGroup, bank: Option<BankDetails>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(under)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn details(ifsc: &str) -> BankDetails {
    BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: ifsc.to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    }
}

fn committed(out: Result<Outcome<CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

/// Two banks with details, and an expense ledger.
fn setup() -> (tempfile::TempDir, PathBuf, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    for l in [
        ledger(
            BANK,
            "First Bank",
            ReservedGroup::BankAccounts,
            Some(details("TEST0000001")),
        ),
        ledger(
            CHARGES,
            "Bank charges",
            ReservedGroup::IndirectExpenses,
            None,
        ),
        ledger(
            OTHER_BANK,
            "Second Bank",
            ReservedGroup::BankAccounts,
            Some(details("TEST0000002")),
        ),
    ] {
        committed(api.execute(Command::CreateLedger(l)));
    }
    (dir, path, api)
}

fn import(api: &mut Api, kind: Kind, bytes: &[u8]) -> BankStatementId {
    match api.import_bank_statement(bytes, kind.format(), BANK) {
        Ok(Outcome::Value(id)) => id,
        other => panic!("{kind:?}: the statement imports, got {other:?}"),
    }
}

fn charge(row: u32) -> BankLineVoucher {
    BankLineVoucher {
        row,
        ledger: CHARGES,
        narration: "SMS charges".to_owned(),
    }
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap()
}

/// What the vouchers debit to Bank charges.
fn charged(api: &Api) -> Paise {
    let mut total = Paise::ZERO;
    for v in books(api).vouchers.values() {
        for l in v.ledger_lines.iter().filter(|l| l.ledger == CHARGES) {
            total = total.checked_add(l.amount.to_signed().unwrap()).unwrap();
        }
    }
    total
}

fn in_books(api: &Api, statement: BankStatementId) -> Vec<BookedLine> {
    api.bank_lines_in_books(statement).unwrap().value().unwrap()
}

fn suggestions(api: &Api, statement: BankStatementId) -> Vec<Candidate> {
    api.bank_suggestions(statement, &[])
        .unwrap()
        .value()
        .unwrap()
}

fn refused(out: Result<Outcome<CommandResult>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// 1 to 15 April: 1000.00 + 500.00 = 1500.00, - 118.00 = 1382.00.
fn first_file(kind: Kind) -> Vec<u8> {
    file(
        kind,
        (date!(2026 - 04 - 01), 100_000),
        (date!(2026 - 04 - 15), 138_200),
        &[
            (date!(2026 - 04 - 02), 50_000, 150_000, "N1"),
            (date!(2026 - 04 - 15), -11_800, 138_200, "C1"),
        ],
    )
}

/// 15 to 30 April: 1500.00 - 118.00 = 1382.00 (the charge of the first file), - 118.00 = 1264.00.
fn second_file(kind: Kind) -> Vec<u8> {
    file(
        kind,
        (date!(2026 - 04 - 15), 150_000),
        (date!(2026 - 04 - 30), 126_400),
        &[
            (date!(2026 - 04 - 15), -11_800, 138_200, "C1"),
            (date!(2026 - 04 - 28), -11_800, 126_400, "C2"),
        ],
    )
}

fn check_overlap(first: Kind, second: Kind) {
    let (_dir, _path, mut api) = setup();
    let one = import(&mut api, first, &first_file(first));
    committed(api.voucher_from_bank_line(one, &charge(first.row(1))));
    // One charge of 118.00.
    assert_eq!(charged(&api), Paise::new(11_800), "{first:?} {second:?}");
    let two = import(&mut api, second, &second_file(second));
    let (repeated, new) = (second.row(0), second.row(1));
    assert_eq!(
        in_books(&api, two),
        vec![BookedLine {
            row: repeated,
            vouchers: vec![VoucherId(1)],
            certain: true,
        }],
        "{first:?} {second:?}"
    );
    assert_eq!(suggestions(&api, two), Vec::new());
    let why = refused(api.voucher_from_bank_line(two, &charge(repeated)));
    assert!(why.contains("of 15 Apr 2026"), "{why}");
    assert_eq!(charged(&api), Paise::new(11_800), "nothing is booked twice");
    // The charge of the 28th is another one: 118.00 + 118.00 = 236.00.
    committed(api.voucher_from_bank_line(two, &charge(new)));
    assert_eq!(charged(&api), Paise::new(23_600));
}

#[test]
fn a_line_booked_from_one_statement_is_not_booked_again_from_the_next() {
    for kind in KINDS {
        check_overlap(kind, kind);
    }
}

#[test]
fn the_overlap_is_found_between_files_of_two_kinds() {
    check_overlap(Kind::Csv, Kind::Mt940);
    check_overlap(Kind::Mt940, Kind::Xlsx);
    check_overlap(Kind::Xlsx, Kind::Csv);
}

#[test]
fn the_person_can_say_that_a_repeated_line_is_another_transaction() {
    let (_dir, _path, mut api) = setup();
    let one = import(&mut api, Kind::Csv, &first_file(Kind::Csv));
    committed(api.voucher_from_bank_line(one, &charge(3)));
    let two = import(&mut api, Kind::Csv, &second_file(Kind::Csv));
    committed(api.voucher_from_repeated_bank_line(two, &charge(2)));
    assert_eq!(charged(&api), Paise::new(23_600));
    assert_eq!(
        in_books(&api, two),
        Vec::new(),
        "the line has its own match"
    );
}

#[test]
fn several_lines_at_once_do_not_take_a_repeated_one() {
    let (_dir, _path, mut api) = setup();
    let one = import(&mut api, Kind::Csv, &first_file(Kind::Csv));
    committed(api.voucher_from_bank_line(one, &charge(3)));
    let two = import(&mut api, Kind::Csv, &second_file(Kind::Csv));
    let out = api
        .vouchers_from_bank_lines(two, &[charge(2), charge(3)])
        .unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)), "{out:?}");
    assert_eq!(charged(&api), Paise::new(11_800));
}

#[test]
fn two_equal_charges_on_one_day_are_both_booked_and_both_known_afterwards() {
    for kind in KINDS {
        let (_dir, _path, mut api) = setup();
        let on = date!(2026 - 04 - 15);
        // 1500.00 - 118.00 = 1382.00, - 118.00 = 1264.00, with nothing but the balance to tell
        // them apart.
        let pair = [(on, -11_800, 138_200, "SMS"), (on, -11_800, 126_400, "SMS")];
        let one = import(
            &mut api,
            kind,
            &file(kind, (on, 150_000), (on, 126_400), &pair),
        );
        committed(api.voucher_from_bank_line(one, &charge(kind.row(0))));
        committed(api.voucher_from_bank_line(one, &charge(kind.row(1))));
        assert_eq!(charged(&api), Paise::new(23_600), "{kind:?}");
        // The next file starts on the same day and adds 1264.00 - 5.00 = 1259.00.
        let later = date!(2026 - 04 - 20);
        let [a, b] = pair;
        let longer = [a, b, (later, -500, 125_900, "X")];
        let two = import(
            &mut api,
            kind,
            &file(kind, (on, 150_000), (later, 125_900), &longer),
        );
        assert_eq!(
            in_books(&api, two),
            vec![
                BookedLine {
                    row: kind.row(0),
                    vouchers: vec![VoucherId(1)],
                    certain: true,
                },
                BookedLine {
                    row: kind.row(1),
                    vouchers: vec![VoucherId(2)],
                    certain: true,
                },
            ],
            "{kind:?}"
        );
    }
}

/// A payment of 118.00 on 15 April from the bank to Bank charges; its bank line has `allocation`.
fn payment(id: u64, allocation: Option<BankAllocation>) -> Voucher {
    let line = |ledger, amount, bank| LedgerLine {
        rare: ledgerly_model::LineRareFields {
            bank,
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let amount = Paise::new(11_800);
    Voucher {
        id: VoucherId(id),
        type_id: voucher_type(BaseVoucherKind::Payment),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 04 - 15),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(CHARGES, SignedAmount::dr(amount), None),
            line(BANK, SignedAmount::cr(amount), allocation),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn allocation(bank_date: Option<Date>) -> BankAllocation {
    BankAllocation {
        instrument: InstrumentKind::Neft,
        instrument_number: None,
        instrument_date: None,
        bank_date,
        favouring: None,
    }
}

#[test]
fn a_line_like_a_voucher_dated_by_hand_asks() {
    // The voucher has the line's amount, side and date, and its bank date was typed, so nothing
    // says whether it is this line.
    let (_dir, _path, mut api) = setup();
    let dated = payment(1, Some(allocation(Some(date!(2026 - 04 - 15)))));
    committed(api.execute(Command::PostVoucher(dated)));
    let one = import(&mut api, Kind::Csv, &first_file(Kind::Csv));
    assert_eq!(
        in_books(&api, one),
        vec![BookedLine {
            row: 3,
            vouchers: vec![VoucherId(1)],
            certain: false,
        }]
    );
    let why = refused(api.voucher_from_bank_line(one, &charge(3)));
    assert!(why.contains("may be in the books already"), "{why}");
    committed(api.voucher_from_repeated_bank_line(one, &charge(3)));
    assert_eq!(charged(&api), Paise::new(23_600));
}

/// The bank dates of voucher `id`, as (ledger, bank date), for the lines that have bank details.
fn bank_dates(api: &Api, id: VoucherId) -> Vec<(LedgerId, Option<Date>)> {
    books(api)
        .vouchers
        .get(&id)
        .unwrap()
        .ledger_lines
        .iter()
        .filter_map(|l| Some((l.ledger, l.rare.bank.as_ref()?.bank_date)))
        .collect()
}

fn confirm_only(api: &mut Api, statement: BankStatementId) {
    let found = suggestions(api, statement);
    let [candidate] = found.as_slice() else {
        panic!("one suggestion expected, got {found:?}")
    };
    assert_eq!(candidate.kind, MatchKind::Exact);
    committed(api.confirm_bank_match(statement, candidate));
}

#[test]
fn a_voucher_with_no_bank_details_is_matched_as_offered() {
    // As an import leaves it: the bank line has no bank details.
    let (_dir, path, mut api) = setup();
    committed(api.execute(Command::PostVoucher(payment(1, None))));
    let one = import(&mut api, Kind::Csv, &first_file(Kind::Csv));
    confirm_only(&mut api, one);
    let expected = vec![(BANK, Some(date!(2026 - 04 - 15)))];
    assert_eq!(bank_dates(&api, VoucherId(1)), expected);
    drop(api);
    let api = Api::open(&path).unwrap();
    assert_eq!(
        bank_dates(&api, VoucherId(1)),
        expected,
        "after opening again"
    );
}

#[test]
fn a_transfer_is_dated_on_the_bank_of_the_statement_only() {
    // 118.00 from First Bank to Second Bank. First Bank's statement says when First Bank paid it,
    // and nothing about when Second Bank received it.
    let (_dir, _path, mut api) = setup();
    let mut transfer = payment(1, Some(allocation(None)));
    transfer.type_id = voucher_type(BaseVoucherKind::Contra);
    for l in &mut transfer.ledger_lines {
        if l.ledger == CHARGES {
            l.ledger = OTHER_BANK;
            l.rare = ledgerly_model::LineRareFields {
                bank: Some(allocation(None)),
                ..ledgerly_model::LineRareFields::EMPTY
            }
            .into();
        }
    }
    committed(api.execute(Command::PostVoucher(transfer)));
    let one = import(&mut api, Kind::Csv, &first_file(Kind::Csv));
    confirm_only(&mut api, one);
    assert_eq!(
        bank_dates(&api, VoucherId(1)),
        vec![(OTHER_BANK, None), (BANK, Some(date!(2026 - 04 - 15)))]
    );
}

#[test]
fn a_newest_first_statement_is_stored_oldest_first() {
    for kind in KINDS {
        let (_dir, _path, mut api) = setup();
        // From the last line up: 1000.00 + 500.00 = 1500.00, - 300.00 = 1200.00, - 10.00 =
        // 1190.00; the last two on one day.
        let lines = [
            (date!(2026 - 04 - 12), -1_000, 119_000, "C"),
            (date!(2026 - 04 - 12), -30_000, 120_000, "B"),
            (date!(2026 - 04 - 05), 50_000, 150_000, "A"),
        ];
        let bytes = file(
            kind,
            (date!(2026 - 04 - 01), 100_000),
            (date!(2026 - 04 - 12), 119_000),
            &lines,
        );
        let _id = import(&mut api, kind, &bytes);
        let held = api.bank_statements(BANK);
        let [(_, statement)] = held.as_slice() else {
            panic!("one statement expected")
        };
        let stored: Vec<(u32, Option<&str>)> = statement
            .lines()
            .iter()
            .map(|l| (l.row, l.reference.as_deref()))
            .collect();
        assert_eq!(
            stored,
            vec![
                (kind.row(2), Some("A")),
                (kind.row(1), Some("B")),
                (kind.row(0), Some("C")),
            ],
            "{kind:?}"
        );
        assert_eq!(statement.opening(), Paise::new(100_000), "{kind:?}");
        assert_eq!(statement.closing(), Paise::new(119_000), "{kind:?}");
    }
}

#[test]
fn a_statement_whose_balance_proves_neither_order_is_refused_naming_the_order() {
    for kind in [Kind::Csv, Kind::Xlsx] {
        let (_dir, _path, mut api) = setup();
        // Down: 1500.00 - 300.00 is 1200.00, not 1199.00. Up: 1199.00 + 500.00 is not 1500.00.
        let bytes = file(
            kind,
            (date!(2026 - 04 - 01), 100_000),
            (date!(2026 - 04 - 12), 119_900),
            &[
                (date!(2026 - 04 - 05), 50_000, 150_000, "A"),
                (date!(2026 - 04 - 12), -30_000, 119_900, "B"),
            ],
        );
        let why = match api.import_bank_statement(&bytes, kind.format(), BANK) {
            Err(e) => e.to_string(),
            Ok(other) => panic!("{kind:?}: expected a refusal, got {other:?}"),
        };
        assert!(why.contains("oldest first or newest first"), "{why}");
        assert_eq!(api.bank_statements(BANK).len(), 0, "nothing is kept");
    }
}

#[test]
fn a_bank_account_without_bank_details_is_listed_with_what_it_lacks() {
    let (_dir, _path, mut api) = setup();
    committed(api.execute(Command::CreateLedger(ledger(
        LedgerId(13),
        "Imported Bank",
        ReservedGroup::BankAccounts,
        None,
    ))));
    committed(api.execute(Command::CreateLedger(ledger(
        LedgerId(14),
        "Cash",
        ReservedGroup::CashInHand,
        None,
    ))));
    let found = incomplete_banks(&books(&api));
    let [only] = found.as_slice() else {
        panic!("one account expected, got {found:?}")
    };
    assert_eq!(only.name, "Imported Bank");
    assert!(only.closed);
    assert_eq!(
        only.missing,
        vec![
            BankDetail::AccountNumber,
            BankDetail::IfsCode,
            BankDetail::BankName
        ]
    );
}

// derived: each GSTIN pays its own tax (CGST Act s.25(4) and s.49(1)), so a payment on the CGST
// ledger is of one of the company's two, and a bank line cannot say which. Bank charges carry no
// GST and are booked as before; with one GSTIN the payment is its own.
#[test]
fn a_payment_of_gst_is_not_booked_from_a_bank_line_for_two_gstins() {
    let cgst = LedgerId(13);
    let bytes = first_file(Kind::Csv);
    for several in [true, false] {
        let (_dir, _path, mut api) = setup();
        let tax = TaxDetails {
            kind: TaxLedgerKind::Cgst,
            rate_percent: None,
        };
        committed(api.execute(Command::CreateLedger(Ledger {
            tax: Some(tax),
            ..ledger(cgst, "CGST", ReservedGroup::DutiesAndTaxes, None)
        })));
        let mut own = books(&api).company;
        for text in ["27ABCDE1234F1Z0", "29ABCDE1234F1ZW"] {
            let gstin = Gstin::parse(text).unwrap();
            own.registrations.push(GstRegistration {
                state: gstin.state().unwrap(),
                gstin,
                effective_from: date!(2026 - 04 - 01),
                composition: false,
                type_changes: Vec::new(),
                address: None,
            });
        }
        own.registrations.truncate(if several { 2 } else { 1 });
        own.features.gst = true;
        assert!(matches!(api.alter_company(&own), Ok(Outcome::Value(()))));
        let id = import(&mut api, Kind::Csv, &bytes);
        let paid = BankLineVoucher {
            ledger: cgst,
            ..charge(Kind::Csv.row(1))
        };
        let out = api.voucher_from_bank_line(id, &paid);
        if several {
            let why = refused(out);
            assert!(why.contains("which GSTIN"), "{why}");
            committed(api.voucher_from_bank_line(id, &charge(Kind::Csv.row(1))));
        } else {
            committed(out);
        }
    }
}

// Round s111. derived: with the GSTIN chosen the payment on the CGST ledger is that registration's
// (CGST Act s.25(4) and s.49(1)) and is booked; a voucher with no GST records none, as before.
#[test]
fn a_payment_of_gst_is_booked_from_a_bank_line_for_the_gstin_chosen() {
    let cgst = LedgerId(13);
    let bytes = first_file(Kind::Csv);
    let own = Gstin::parse("29ABCDE1234F1ZW").unwrap();
    for (paid_to, recorded) in [(cgst, Some(own.clone())), (CHARGES, None)] {
        let (_dir, _path, mut api) = setup();
        let tax = TaxDetails {
            kind: TaxLedgerKind::Cgst,
            rate_percent: None,
        };
        committed(api.execute(Command::CreateLedger(Ledger {
            tax: Some(tax),
            ..ledger(cgst, "CGST", ReservedGroup::DutiesAndTaxes, None)
        })));
        let mut company = books(&api).company;
        for text in ["27ABCDE1234F1Z0", "29ABCDE1234F1ZW"] {
            let gstin = Gstin::parse(text).unwrap();
            company.registrations.push(GstRegistration {
                state: gstin.state().unwrap(),
                gstin,
                effective_from: date!(2026 - 04 - 01),
                composition: false,
                type_changes: Vec::new(),
                address: None,
            });
        }
        company.features.gst = true;
        assert!(matches!(
            api.alter_company(&company),
            Ok(Outcome::Value(()))
        ));
        let id = import(&mut api, Kind::Csv, &bytes);
        let paid = BankLineVoucher {
            ledger: paid_to,
            ..charge(Kind::Csv.row(1))
        };
        committed(api.voucher_from_bank_line_of(id, &paid, Some(&own), false));
        let books = books(&api);
        let made: Vec<_> = books.vouchers.values().collect();
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].rare.gst_registration, recorded);
    }
}
