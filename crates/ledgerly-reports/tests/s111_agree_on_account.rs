//! Round s111, review: a party's entries made before it was kept bill by bill are nobody's bill,
//! so they are on account, and every report of its bills comes to its ledger's balance.
//!
//! Provenance: `derived`. The product's help keeps an amount set against no bill "On Account"
//! (<https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/>, read
//! 2026-12-25), and an open bill and an amount on account are both part of what the party owes, so
//! together they are its closing balance. Customer One, in rupees, Dr +, on 30 September 2026:
//!
//! ```text
//!                                                      ledger    bill            no bill
//! opening bill O1 of 1 March                              700    O1    700
//!  5 May  sale, bill by bill still off                  1,000                      1,000
//! 10 May  receipt, bill by bill still off                -300                       -300
//!  1 Jun  sale, New Ref A, due 1 July                   2,000    A   2,000
//!  5 Jun  receipt On Account                             -500                       -500
//! 10 Jun  sale of 900, New Ref B for 600 of it            900    B     600           300
//! 15 Jul  post-dated receipt against A                   -400    A    -400
//! 15 Dec  post-dated receipt against A                      -    after the day
//! 20 Jun  optional sale of 50                               -    not in the books
//!                                                       3,400        2,900           500
//! ```
//!
//! On 30 June the July receipt is not in: 3,800 = 3,300 + 500.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s26_fixture;

use std::collections::BTreeMap;

use ledgerly_core::{
    Date, Decimal, LedgerId, Outcome, Period, Rate, SignedAmount, VoucherId, VoucherTypeId,
};
use ledgerly_model::{
    BillAllocation, BillRefKind, BillWiseConfig, Books, EnterpriseClass, InterestBalances,
    InterestBasis, InterestRate, InterestStyle, InterestTerms, LedgerLine, LineRare, MsmeFact,
    MsmeHistory, OpeningBill, OpeningBills, Posting, RateStart, Voucher, VoucherMode, VoucherRare,
    VoucherStatus,
};
use ledgerly_reports::analysis::AnalysisKind;
use ledgerly_reports::cash_flow_projection::cash_flow_projection;
use ledgerly_reports::layouts::ReportLayout;
use ledgerly_reports::msme::SupplierFacts;
use ledgerly_reports::msme::dues::msme_dues;
use ledgerly_reports::outstanding::outstanding;
use ledgerly_reports::{Cell, ColumnSpec, Detail, Report, ReportKind, ReportParams};
use s26_fixture::*;
use time::macros::date;

fn dr(rupees: i64) -> SignedAmount {
    SignedAmount::dr(rs(rupees))
}

fn cr(rupees: i64) -> SignedAmount {
    SignedAmount::cr(rs(rupees))
}

fn reference(
    kind: BillRefKind,
    name: &str,
    due: Option<Date>,
    amount: SignedAmount,
) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: due,
        credit_days: None,
        amount,
    }
}

/// `amount` on `party` with `bills`, and the other side on `other`.
fn voucher(
    id: u64,
    on: Date,
    type_id: VoucherTypeId,
    (party, other): (LedgerId, LedgerId),
    amount: SignedAmount,
    bills: Vec<BillAllocation>,
) -> Voucher {
    let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
        rare: LineRare::new(),
        ledger,
        amount,
        bills: bills.into(),
        cost: vec![].into(),
    };
    let against = SignedAmount::from_signed(amount.to_signed().unwrap().checked_neg().unwrap());
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(format!("V{id}").into()),
        rare: VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: Some(party),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: Some(on),
        narration: Box::default(),
        ledger_lines: vec![
            line(party, amount, bills),
            line(other, against.unwrap(), vec![]),
        ]
        .into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

/// The fixture's masters with `vouchers` alone, posted line by line.
fn with(vouchers: Vec<Voucher>) -> Books {
    let mut b = books();
    let mut postings: Vec<Posting> = vouchers
        .iter()
        .flat_map(|v| {
            v.ledger_lines.iter().map(|l| Posting {
                voucher: v.id,
                date: v.date,
                ledger: l.ledger,
                amount: l.amount,
                status: v.status,
                type_id: v.type_id,
            })
        })
        .collect();
    postings.sort_by_key(|p| (p.date, p.voucher));
    b.postings = postings.into();
    let map: BTreeMap<VoucherId, Voucher> = vouchers.into_iter().map(|v| (v.id, v)).collect();
    b.vouchers = map.into();
    b
}

fn bill_wise(b: &mut Books, id: LedgerId) {
    b.masters.ledgers.get_mut(&id).unwrap().bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
}

/// The entries of the module's comment.
fn entries() -> Vec<Voucher> {
    let sold = (CUSTOMER, SALES);
    let received = (CUSTOMER, BANK);
    let new = |name, due, n| vec![reference(BillRefKind::New, name, due, dr(n))];
    let against = |n| vec![reference(BillRefKind::Against, "A", None, cr(n))];
    let due = Some(date!(2026 - 07 - 01));
    let on_account = vec![reference(BillRefKind::OnAccount, "", None, cr(500))];
    let mut all = vec![
        voucher(
            31,
            date!(2026 - 05 - 05),
            SALES_TYPE,
            sold,
            dr(1_000),
            vec![],
        ),
        voucher(
            32,
            date!(2026 - 05 - 10),
            RECEIPT,
            received,
            cr(300),
            vec![],
        ),
        voucher(
            33,
            date!(2026 - 06 - 01),
            SALES_TYPE,
            sold,
            dr(2_000),
            new("A", due, 2_000),
        ),
        voucher(
            34,
            date!(2026 - 06 - 05),
            RECEIPT,
            received,
            cr(500),
            on_account,
        ),
        voucher(
            35,
            date!(2026 - 06 - 10),
            SALES_TYPE,
            sold,
            dr(900),
            new("B", None, 600),
        ),
        voucher(
            36,
            date!(2026 - 07 - 15),
            RECEIPT,
            received,
            cr(400),
            against(400),
        ),
        voucher(
            37,
            date!(2026 - 12 - 15),
            RECEIPT,
            received,
            cr(100),
            against(100),
        ),
        voucher(38, date!(2026 - 06 - 20), SALES_TYPE, sold, dr(50), vec![]),
    ];
    all[5].status = VoucherStatus::PostDated;
    all[6].status = VoucherStatus::PostDated;
    all[7].status = VoucherStatus::Optional;
    all
}

/// The books of the module's comment.
fn customer() -> Books {
    let mut b = with(entries());
    bill_wise(&mut b, CUSTOMER);
    b.masters.ledgers.get_mut(&CUSTOMER).unwrap().opening = dr(700);
    let opening = OpeningBills {
        ledger: CUSTOMER,
        bills: vec![OpeningBill {
            name: "O1".to_owned(),
            date: date!(2026 - 03 - 01),
            due_date: None,
            amount: dr(700),
            forex: None,
        }],
    };
    b.masters.opening_bills.insert(CUSTOMER, opening);
    b
}

fn on(kind: ReportKind, day: Date) -> ReportParams {
    ReportParams {
        period: Period::new(date!(2026 - 04 - 01), day).unwrap(),
        as_of: day,
        ..params(kind, Detail::Detailed)
    }
}

fn value(out: Outcome<Report>) -> Report {
    match out {
        Outcome::Value(report) => report,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// Rupees of the total of the column `label`, debit positive.
fn total(report: &Report, label: &str) -> i64 {
    let at = report
        .columns
        .iter()
        .position(|c| c.label == label)
        .unwrap();
    match &report.totals[at] {
        Cell::Amount(a) => a.to_signed().unwrap().get() / 100,
        cell => {
            assert_eq!(*cell, Cell::Empty, "{label}");
            0
        }
    }
}

#[test]
fn the_outstandings_by_either_ageing_come_to_the_ledgers_balance() {
    let b = customer();
    for (day, bills, balance) in [
        (date!(2026 - 06 - 30), 3_300, 3_800),
        (date!(2026 - 09 - 30), 2_900, 3_400),
    ] {
        for columns in [
            ColumnSpec::Single,
            ColumnSpec::Layout(ReportLayout::AgeByBillDate),
        ] {
            for groups in [vec![], vec![SUNDRY_DEBTORS]] {
                let mut p = on(ReportKind::Outstanding { receivable: true }, day);
                p.columns = columns.clone();
                p.filter.groups = groups;
                let report = value(outstanding(&b, &p, true).unwrap());
                assert_eq!(total(&report, "Pending"), bills, "{day} {columns:?}");
                assert_eq!(total(&report, "On account"), 500, "{day} {columns:?}");
                assert_eq!(total(&report, "Net outstanding"), balance, "{day}");
            }
        }
    }
    // Before any bill: 700 opening + 1,000 of 5 May.
    let p = on(
        ReportKind::Outstanding { receivable: true },
        date!(2026 - 05 - 05),
    );
    let report = value(outstanding(&b, &p, true).unwrap());
    assert_eq!(total(&report, "On account"), 1_000);
    assert_eq!(total(&report, "Net outstanding"), 1_700);
}

#[test]
fn the_projection_says_what_is_on_account() {
    let b = customer();
    let kind = AnalysisKind::CashFlowProjection {
        cash: false,
        overdue: false,
    };
    let p = on(ReportKind::Analysis(kind), date!(2026 - 09 - 30));
    let report = value(cash_flow_projection(&b, &p, false, false).unwrap());
    // 700 of O1 and 600 of B have no due date; the 1,600 left on A was due on 1 July.
    // 1,300 + 1,600 + 500 = 3,400, the ledger's balance.
    for note in [
        "Left out, overdue bills: receivable 1,600.00, payable 0.00.",
        "Left out, bills without a due date: receivable 1,300.00, payable 0.00.",
        "Left out, amounts on account: receivable 500.00, payable 0.00.",
    ] {
        assert!(report.notes.iter().any(|n| n == note), "{:?}", report.notes);
    }
}

#[test]
fn interest_bill_by_bill_reads_the_same_bills_and_amounts() {
    let b = customer();
    let day = date!(2026 - 09 - 30);
    let read = ledgerly_engine::bills::bill_histories(&b, CUSTOMER, day).unwrap();
    let sum = |moves: &[ledgerly_engine::bills::BillMove]| -> i64 {
        moves.iter().map(|m| m.amount.get() / 100).sum()
    };
    let bills: i64 = read.bills.iter().map(|bill| sum(&bill.moves)).sum();
    assert_eq!((bills, sum(&read.on_account)), (2_900, 500));
    let terms = InterestTerms {
        basis: InterestBasis::Balance,
        count_day_added: false,
        count_day_deducted: false,
        balances: InterestBalances::All,
        rates: vec![InterestRate {
            start: RateStart::Always,
            percent: Rate(Decimal::new(365, 1)),
            style: InterestStyle::Year365,
        }],
        rounding: None,
        free_bills: Vec::new(),
    };
    let period = Period::new(date!(2026 - 04 - 01), day).unwrap();
    let found = ledgerly_engine::interest::ledger_interest(&b, CUSTOMER, &terms, period).unwrap();
    assert_eq!(found.closing, dr(3_400));
}

// A payment of 1,000 to a micro supplier names bill X for 400 of it. The other 600 pay no bill the
// books name, so the report says so, as for a payment that names none.
#[test]
fn what_a_payment_to_a_micro_supplier_leaves_unallocated_is_not_passed_over() {
    let bought = vec![reference(BillRefKind::New, "X", None, cr(1_000))];
    let paid = vec![reference(BillRefKind::Against, "X", None, dr(400))];
    let mut b = with(vec![
        voucher(
            31,
            date!(2026 - 05 - 05),
            PURCHASE_TYPE,
            (SUPPLIER, PURCHASES),
            cr(1_000),
            bought,
        ),
        voucher(
            32,
            date!(2026 - 08 - 10),
            PAYMENT,
            (SUPPLIER, BANK),
            dr(1_000),
            paid,
        ),
    ]);
    bill_wise(&mut b, SUPPLIER);
    let fact = MsmeFact {
        from: date!(2026 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-MH-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: None,
    };
    let facts = SupplierFacts::from([(SUPPLIER, MsmeHistory::new(vec![fact]).unwrap())]);
    let p = on(
        ReportKind::Analysis(AnalysisKind::MsmeDues),
        date!(2026 - 09 - 30),
    );
    let report = value(msme_dues(&b, &p, &facts).unwrap());
    let row = report.rows.iter().find(|r| r.label == "X").unwrap();
    let at = report.columns.iter().position(|c| c.label == "Unpaid");
    assert_eq!(row.cells[at.unwrap()], Cell::Signed(rs(600)));
    assert!(
        report.notes.iter().any(|n| n.contains("V32")),
        "{:?}",
        report.notes
    );
}
