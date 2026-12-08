//! S25: the Cheque Register, bank-wise: each bank account with its cheques by status.
//!
//! Source, read 2026-11-29: `help.tallysolutions.com/tally-prime/banking-utilities/cheque-register/`
//! (bank-wise rows with the columns Available Cheques, Unreconciled, Reconciled, Blank, Cancelled
//! and Out of Period; Available Cheques are "still unused and can be issued" and are shown only
//! when a cheque range is set for the bank; Out of Period cheques do not belong to the selected
//! period, such as cheques of the previous year or post-dated ones) and
//! `help.tallysolutions.com/cheque-payments-set-up/` (a cheque range
//! is From Number, To Number and the Name of Cheque Book).
//!
//! Provenance: `derived` from the vouchers below, except where a test says `pending`: the page
//! does not say which date decides Out of Period, nor where a cheque on a cancelled voucher goes.
//!
//! Groups: 1 Bank Accounts (reserved), 2 Sundry Creditors. Ledgers: 11 Alpha Bank, 12 Beta Bank and
//! 13 Gamma Bank (Bank Accounts), 21 Supplier (Sundry Creditors). Alpha Bank has the range 100 to
//! 109 ("Alpha book 1", ten leaves); the others have none.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CompanyId, Date, GroupId, LedgerId, Outcome, Paise, Period, SignedAmount, StateCode, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    Address, BankAllocation, Books, Company, EntityKind, Features, Group, InstrumentKind, Ledger,
    LedgerLine, Masters, NegativeStockPolicy, ReservedGroup, Scenario, Voucher, VoucherMode,
    VoucherStatus,
};
use ledgerly_reports::cheque_register::{ChequeRange, cheque_register};
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams, RowKind,
};
use time::macros::date;

const BANKS: GroupId = GroupId(1);
const CREDITORS: GroupId = GroupId(2);
const ALPHA: LedgerId = LedgerId(11);
const BETA: LedgerId = LedgerId(12);
const GAMMA: LedgerId = LedgerId(13);
const SUPPLIER: LedgerId = LedgerId(21);

fn group(id: GroupId, name: &str, reserved: Option<ReservedGroup>) -> Group {
    Group {
        id,
        name: name.to_owned(),
        aliases: vec![],
        parent: None,
        reserved,
        nature: None,
        affects_gross_profit: false,
        ineligible_itc: None,
        tally: None,
    }
}

fn ledger(id: LedgerId, name: &str, group: GroupId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: vec![],
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    }
}

struct Chq {
    id: u64,
    bank: LedgerId,
    side_cr: bool,
    instrument: InstrumentKind,
    number: &'static str,
    on: Date,
    cleared: Option<Date>,
    status: VoucherStatus,
}

fn chq(id: u64, bank: LedgerId, number: &'static str, on: Date) -> Chq {
    Chq {
        id,
        bank,
        side_cr: true,
        instrument: InstrumentKind::Cheque,
        number,
        on,
        cleared: None,
        status: VoucherStatus::Regular,
    }
}

fn voucher(c: &Chq) -> Voucher {
    let amount = Paise::new(500_000);
    let (bank_amt, other_amt) = if c.side_cr {
        (SignedAmount::cr(amount), SignedAmount::dr(amount))
    } else {
        (SignedAmount::dr(amount), SignedAmount::cr(amount))
    };
    Voucher {
        id: VoucherId(c.id),
        type_id: VoucherTypeId(1),
        number: Some(format!("P-{}", c.id).into()),
        series: None,
        date: c.on,
        supply_date: None,
        payment_date: None,
        status: c.status,
        mode: VoucherMode::AsVoucher,
        party: Some(SUPPLIER),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            LedgerLine {
                ineligible_itc: None,
                ledger: SUPPLIER,
                amount: other_amt,
                bills: vec![].into(),
                cost: vec![].into(),
                bank: None,
            },
            LedgerLine {
                ineligible_itc: None,
                ledger: c.bank,
                amount: bank_amt,
                bills: vec![].into(),
                cost: vec![].into(),
                bank: Some(Box::new(BankAllocation {
                    instrument: c.instrument,
                    instrument_number: Some(c.number.to_owned()),
                    instrument_date: Some(c.on),
                    bank_date: c.cleared,
                    favouring: None,
                })),
            },
        ],
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn books(cheques: &[Chq]) -> Books {
    let mut m = Masters::default();
    for g in [
        group(BANKS, "Bank Accounts", Some(ReservedGroup::BankAccounts)),
        group(CREDITORS, "Sundry Creditors", None),
    ] {
        m.groups.insert(g.id, g);
    }
    for l in [
        ledger(ALPHA, "Alpha Bank", BANKS),
        ledger(BETA, "Beta Bank", BANKS),
        ledger(GAMMA, "Gamma Bank", BANKS),
        ledger(SUPPLIER, "Supplier", CREDITORS),
    ] {
        m.ledgers.insert(l.id, l);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Test Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: vec![],
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Proprietorship,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters: m,
        vouchers: cheques
            .iter()
            .map(|c| (VoucherId(c.id), voucher(c)))
            .collect(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

fn params() -> ReportParams {
    let period = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    ReportParams {
        kind: ReportKind::ChequeRegister,
        period,
        as_of: period.to(),
        scenario: Scenario::Actual,
        detail: Detail::Condensed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn alpha_range() -> Vec<ChequeRange> {
    vec![ChequeRange::new(ALPHA, 100, 109, "Alpha book 1").unwrap()]
}

fn value(out: Outcome<Report>) -> Report {
    match out {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn text(c: &Cell) -> &str {
    let Cell::Text(t) = c else {
        panic!("not a count: {c:?}")
    };
    t
}

fn row<'r>(r: &'r Report, label: &str) -> &'r [Cell] {
    &r.rows.iter().find(|x| x.label == label).unwrap().cells
}

/// The vouchers of the first test: every status once on Alpha Bank, one cheque on Beta Bank.
fn mixed() -> Vec<Chq> {
    let mut v = vec![
        // 100: issued, not cleared.
        chq(1, ALPHA, "100", date!(2026 - 05 - 02)),
        // 101: cleared by the bank on 5 May.
        Chq {
            cleared: Some(date!(2026 - 05 - 05)),
            ..chq(2, ALPHA, "101", date!(2026 - 05 - 03))
        },
        // 102, written with leading zeros, on a cancelled voucher.
        Chq {
            status: VoucherStatus::Cancelled,
            ..chq(3, ALPHA, "000102", date!(2026 - 05 - 04))
        },
        // 103: dated in April 2027, after the period.
        chq(4, ALPHA, "103", date!(2027 - 04 - 10)),
        // 150: outside the range, issued and not cleared.
        chq(5, ALPHA, "150", date!(2026 - 05 - 06)),
        // 104 on a debit line: a cheque received, from the customer's book, not ours.
        Chq {
            side_cr: false,
            ..chq(6, ALPHA, "104", date!(2026 - 05 - 07))
        },
        // 105 by NEFT: not a cheque.
        Chq {
            instrument: InstrumentKind::Neft,
            ..chq(7, ALPHA, "105", date!(2026 - 05 - 08))
        },
        // Beta Bank, no range: cheque 7, not cleared.
        chq(8, BETA, "7", date!(2026 - 06 - 01)),
    ];
    v.sort_by_key(|c| c.id);
    v
}

#[test]
fn each_bank_account_shows_its_cheques_by_status() {
    let r = value(cheque_register(&books(&mixed()), &params(), &alpha_range()).unwrap());
    assert_eq!(r.title, "Cheque Register");
    let labels: Vec<&str> = r.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Available Cheques",
            "Unreconciled",
            "Reconciled",
            "Cancelled",
            "Out of Period"
        ]
    );
    // Gamma Bank has no range and no cheque: no row. Rows in name order.
    let names: Vec<&str> = r.rows.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(names, ["Alpha Bank", "Beta Bank"]);
    assert!(r.rows.iter().all(|x| x.kind == RowKind::Ledger));
    let alpha: Vec<&str> = row(&r, "Alpha Bank").iter().map(text).collect();
    // derived: ten leaves 100..=109 less the four used (100, 101, 102, 103) = 6 available;
    // unreconciled 100 and 150 = 2; reconciled 101 = 1; cancelled 102 = 1; out of period 103 = 1.
    // 104 (received) and 105 (NEFT) are not issued cheques.
    assert_eq!(alpha, ["6", "2", "1", "1", "1"]);
    let beta = row(&r, "Beta Bank");
    // No range is set for Beta Bank, so its available cheques are not known.
    let Cell::Unsupported(u) = &beta[0] else {
        panic!("{:?}", beta[0])
    };
    assert!(u.reason.contains("no cheque range"), "{u:?}");
    let rest: Vec<&str> = beta[1..].iter().map(text).collect();
    assert_eq!(rest, ["1", "0", "0", "0"]);
    // Totals: the counts add up across banks; the available total is not known while one bank
    // has no range.
    assert!(matches!(r.totals[0], Cell::Unsupported(_)));
    let totals: Vec<&str> = r.totals[1..].iter().map(text).collect();
    assert_eq!(totals, ["3", "1", "1", "1"]);
}

#[test]
fn an_unreadable_cheque_number_leaves_the_available_count_unknown() {
    let cheques = vec![
        chq(1, ALPHA, "100", date!(2026 - 05 - 02)),
        chq(2, ALPHA, "10A", date!(2026 - 05 - 03)),
    ];
    let r = value(cheque_register(&books(&cheques), &params(), &alpha_range()).unwrap());
    let alpha = row(&r, "Alpha Bank");
    let Cell::Unsupported(u) = &alpha[0] else {
        panic!("{:?}", alpha[0])
    };
    assert!(u.reason.contains("10A"), "{u:?}");
    // Both are issued cheques, not cleared: derived 2 unreconciled.
    assert_eq!(text(&alpha[1]), "2");
}

#[test]
fn a_cheque_with_no_number_leaves_the_available_count_unknown() {
    // derived: a cheque with no number used some leaf, but which one is not known, so the unused
    // leaves cannot be counted (counting all ten would overstate them).
    let cheques = vec![
        chq(1, ALPHA, "100", date!(2026 - 05 - 02)),
        chq(2, ALPHA, "101", date!(2026 - 05 - 03)),
    ];
    let mut b = books(&cheques);
    let v = b.vouchers.get_mut(&VoucherId(2)).unwrap();
    v.ledger_lines[1].bank.as_mut().unwrap().instrument_number = None;
    let r = value(cheque_register(&b, &params(), &alpha_range()).unwrap());
    let alpha = row(&r, "Alpha Bank");
    let Cell::Unsupported(u) = &alpha[0] else {
        panic!("{:?}", alpha[0])
    };
    assert!(u.reason.contains("P-2"), "{u:?}");
    assert!(u.reason.contains("no cheque number"), "{u:?}");
    // Both are still issued, not cleared: derived 2 unreconciled.
    assert_eq!(text(&alpha[1]), "2");
}

#[test]
fn a_cheque_on_an_optional_voucher_uses_its_leaf_but_is_in_no_column() {
    // pending: the page does not say; the leaf is written on, as `check_leaf` counts it used.
    let cheques = vec![Chq {
        status: VoucherStatus::Optional,
        ..chq(1, ALPHA, "100", date!(2026 - 05 - 02))
    }];
    let r = value(cheque_register(&books(&cheques), &params(), &alpha_range()).unwrap());
    let alpha: Vec<&str> = row(&r, "Alpha Bank").iter().map(text).collect();
    assert_eq!(alpha, ["9", "0", "0", "0", "0"]);
}

#[test]
fn a_bank_with_a_range_and_no_cheque_has_a_row_with_every_leaf_available() {
    let r = value(cheque_register(&books(&[]), &params(), &alpha_range()).unwrap());
    let names: Vec<&str> = r.rows.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(names, ["Alpha Bank"]);
    let alpha: Vec<&str> = row(&r, "Alpha Bank").iter().map(text).collect();
    assert_eq!(alpha, ["10", "0", "0", "0", "0"]);
}

#[test]
fn a_range_must_run_upward_and_comparative_columns_are_unsupported() {
    assert!(ChequeRange::new(ALPHA, 110, 100, "backwards").is_err());
    let mut p = params();
    p.columns = ColumnSpec::Monthly;
    assert!(matches!(
        cheque_register(&books(&[]), &p, &alpha_range()).unwrap(),
        Outcome::Unsupported(_)
    ));
}
