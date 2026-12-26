//! Round s111: the Cheque Register to a day and the bank reconciliation as at that day say the
//! same of every cheque. A cheque the bank cleared later than the register's last day is
//! Unreconciled on it.
//!
//! Sources, read 2026-12-25: <https://help.tallysolutions.com/cheque-register/> ("Correct Period
//! is selected to view the Cheque Register"; Unreconciled are "transactions that are not
//! complete", Reconciled are "complete"; Available are "still unused and can be issued") and
//! <https://help.tallysolutions.com/bank-recon-reports/> (seen for a period that ends earlier,
//! "any unreconciled transactions that are reconciled after the 'to date' of the report" are shown
//! apart as reconciled in a later period, not as reconciled in this one).
//!
//! Provenance (`derived`): the company below is written here and the counts are taken by hand.
//!
//! | Voucher | Dated | Cheque | Of | Bank date |
//! |---|---|---|---|---|
//! | 1 paid 1,000 | 10 Mar 2026 | 101 | 10 Mar | 6 Apr 2026 |
//! | 2 paid 2,000 | 31 Mar 2026 | 102 | 31 Mar | 31 Mar 2026 |
//! | 3 paid 4,000 | 30 Mar 2026 | 103 | 8 Apr (post-dated) | none |
//! | 4 received 8,000 | 20 Mar 2026 | 900 | 20 Mar | 2 Apr 2026 |
//! | 5 paid 16,000 | 3 Apr 2026 | 104 | 28 Mar | none |

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{
    Api, ApiError, ChequeRange, Command, CommandResult, ExportFormat, ReportKind,
    default_report_params,
};
use ledgerly_core::{
    BankStatementId, Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, Period,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankAllocation, BankDetails, BankMatch, BaseVoucherKind, Company, EntityKind,
    Features, InstrumentKind, Ledger, LedgerLine, MatchKind, NegativeStockPolicy, ReservedGroup,
    Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{Cell, Report, ReportParams};
use time::OffsetDateTime;
use time::macros::date;

const BANK: LedgerId = LedgerId(10);
const RENT: LedgerId = LedgerId(11);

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
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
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

fn line(ledger: LedgerId, amount: SignedAmount, cheque: Option<(&str, Date)>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRareFields {
            bank: cheque.map(|(number, on)| BankAllocation {
                instrument: InstrumentKind::Cheque,
                instrument_number: Some(number.to_owned()),
                instrument_date: Some(on),
                bank_date: None,
                favouring: None,
            }),
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
        ledger,
        amount,
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

/// A cheque of `rupees` with `number` dated `of`, on a voucher dated `on`.
fn cheque(id: u64, paid: bool, on: Date, number: &str, of: Date, rupees: i64) -> Voucher {
    let amount = Paise::new(rupees * 100);
    let (at_bank, other, kind) = if paid {
        (
            SignedAmount::cr(amount),
            SignedAmount::dr(amount),
            BaseVoucherKind::Payment,
        )
    } else {
        (
            SignedAmount::dr(amount),
            SignedAmount::cr(amount),
            BaseVoucherKind::Receipt,
        )
    };
    Voucher {
        id: VoucherId(id),
        type_id: voucher_type(kind),
        number: Some(format!("V-{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(RENT, other, None),
            line(BANK, at_bank, Some((number, of))),
        ]
        .into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn committed(out: Result<Outcome<CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn clear(api: &mut Api, voucher: u64, on: Date) {
    committed(api.execute(Command::ConfirmBankMatch(BankMatch {
        statement: BankStatementId(1),
        statement_lines: vec![u32::try_from(voucher).unwrap()],
        vouchers: vec![VoucherId(voucher)],
        kind: MatchKind::Exact,
        bank_date: on,
        ledger: Some(BANK),
    })));
}

fn setup() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let details = BankDetails {
        account_number: "0123456789".to_owned(),
        ifsc: "TEST0000001".to_owned(),
        bank_name: "Test Bank".to_owned(),
        branch: "Main".to_owned(),
    };
    committed(api.execute(Command::CreateLedger(ledger(
        BANK,
        "First Bank",
        ReservedGroup::BankAccounts,
        Some(details),
    ))));
    committed(api.execute(Command::CreateLedger(ledger(
        RENT,
        "Rent",
        ReservedGroup::IndirectExpenses,
        None,
    ))));
    let march = |day| Date::from_calendar_date(2026, time::Month::March, day).unwrap();
    for v in [
        cheque(1, true, march(10), "101", march(10), 1_000),
        cheque(2, true, march(31), "102", march(31), 2_000),
        cheque(3, true, march(30), "103", date!(2026 - 04 - 08), 4_000),
        cheque(4, false, march(20), "900", march(20), 8_000),
        cheque(5, true, date!(2026 - 04 - 03), "104", march(28), 16_000),
    ] {
        committed(api.execute(Command::PostVoucher(v)));
    }
    clear(&mut api, 1, date!(2026 - 04 - 06));
    clear(&mut api, 2, date!(2026 - 03 - 31));
    clear(&mut api, 4, date!(2026 - 04 - 02));
    assert!(matches!(
        api.add_cheque_range(ChequeRange::new(BANK, 101, 110, "Book 1").unwrap()),
        Ok(Outcome::Value(()))
    ));
    (dir, api)
}

fn params(api: &Api, from: Date, to: Date) -> ReportParams {
    let books = api.books().unwrap().value().unwrap();
    let mut p = default_report_params(ReportKind::ChequeRegister, &books).unwrap();
    p.period = Period::new(from, to).unwrap();
    p.as_of = to;
    p
}

/// Available, Unreconciled, Reconciled, Cancelled, Out of Period of the one bank.
fn counts(r: &Report) -> Vec<String> {
    let text = |c: &Cell| match c {
        Cell::Text(t) => t.clone(),
        other => panic!("not a count: {other:?}"),
    };
    let row: Vec<String> = r.rows[0].cells.iter().map(text).collect();
    // One bank, so the totals are its own.
    assert_eq!(row, r.totals.iter().map(text).collect::<Vec<_>>());
    row
}

fn register(api: &Api, from: Date, to: Date) -> Report {
    api.report(&params(api, from, to)).unwrap().value().unwrap()
}

/// The cheques (numbers) not yet cleared as at `on`: received, and paid.
fn uncleared(api: &Api, on: Date) -> (Vec<String>, Vec<String>) {
    let brs = api.brs(BANK, on).unwrap().value().unwrap();
    let numbers = |items: &[ledgerly_bank::brs::BrsItem]| {
        items
            .iter()
            .map(|i| i.instrument_number.clone().unwrap())
            .collect()
    };
    (
        numbers(&brs.uncleared_deposits),
        numbers(&brs.uncleared_payments),
    )
}

const YEAR: Date = date!(2025 - 04 - 01);
const MARCH_END: Date = date!(2026 - 03 - 31);
const APRIL_END: Date = date!(2026 - 04 - 30);

#[test]
fn a_cheque_cleared_after_the_last_day_is_unreconciled_on_it() {
    let (_dir, api) = setup();
    // As at 31 March the bank has cleared neither 101 (6 April) nor the deposit 900 (2 April);
    // 103 is in the books of 30 March and is not cleared; 104 is not in the books until 3 April.
    let (deposits, payments) = uncleared(&api, MARCH_END);
    assert_eq!(deposits, ["900"]);
    assert_eq!(payments, ["101", "103"]);
    // The register to 31 March: 101 unreconciled; 102 reconciled, cleared on the last day itself;
    // 103, of 8 April, and 104, in the books from 3 April, out of the period. The deposit is on
    // another's cheque. Of the ten leaves 101 to 110 four are used: 10 - 4 = 6.
    let r = register(&api, YEAR, MARCH_END);
    assert_eq!(counts(&r), ["6", "1", "1", "0", "2"]);
}

#[test]
fn both_show_it_cleared_a_month_later() {
    let (_dir, api) = setup();
    let (deposits, payments) = uncleared(&api, APRIL_END);
    assert_eq!(deposits, Vec::<String>::new());
    assert_eq!(payments, ["103", "104"]);
    // 101 and 102 reconciled, 103 and 104 not.
    let r = register(&api, YEAR, APRIL_END);
    assert_eq!(counts(&r), ["6", "2", "2", "0", "0"]);
    // The day before the bank cleared 101, and the day it did. 104 is in the books; 103 is of the
    // 8th.
    let r = register(&api, YEAR, date!(2026 - 04 - 05));
    assert_eq!(counts(&r), ["6", "2", "1", "0", "1"]);
    let r = register(&api, YEAR, date!(2026 - 04 - 06));
    assert_eq!(counts(&r), ["6", "1", "2", "0", "1"]);
    // April alone holds the cheques of April, post-dated 103 and 104 of a voucher of 3 April;
    // those of March are out of it. No cheque is in neither month.
    let r = register(&api, date!(2026 - 04 - 01), APRIL_END);
    assert_eq!(counts(&r), ["6", "2", "0", "0", "2"]);
}

#[test]
fn the_print_and_the_export_say_the_same_with_what_the_columns_mean() {
    let (dir, api) = setup();
    let p = params(&api, YEAR, MARCH_END);
    let csv = dir.path().join("register.csv");
    assert!(matches!(
        api.export_report(&p, ExportFormat::Csv, &csv),
        Ok(Outcome::Value(()))
    ));
    let csv = std::fs::read_to_string(csv).unwrap();
    assert!(csv.contains("First Bank,6,1,1,0,2"), "{csv}");
    let says = "cleared by the period's last day";
    assert!(csv.contains(says), "{csv}");
    // The PDF is not compressed: its words can be read.
    let pdf = api.print_report(&p).unwrap().value().unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    assert!(pdf.contains("(First Bank)"));
    assert!(pdf.contains("Reconciled cheques were"), "no note in print");
}
