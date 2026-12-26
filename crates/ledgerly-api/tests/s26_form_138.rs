//! S26: the salary tax deposit with its own challan, and the Form 138 (24Q) statement file.
//!
//! Provenance: `derived`. The records are laid out by hand from Protean's "Form Number 138
//! (24Q) - Q1 to Q3" format, `Form Number 138-24Q - Q1 to Q3_22072026.xlsx` (version 1.1, sheet
//! `File Format_R`), downloaded from <https://tinpan.proteantech.in/downloads/e-tds/> with the
//! user's approval and read 2026-12-01; see `crates/ledgerly-tds/tests/form_138_file.rs` for the
//! field-by-field citations. The salary figures are those of `s26_payroll_reports.rs`: Meera,
//! HRA 1,56,250 a month, tax 13,867 in April and in May (1,66,400 ÷ 12 = 13,866.67 and
//! (1,66,400 − 13,867) ÷ 11 = 13,866.64, each rounded upward to the rupee). Ravi, HRA 20,000 a
//! month: 2,40,000 a year less the 75,000 standard deduction is 1,65,000, below the 4,00,000 of
//! the first slab of section 202, so no tax.
//!
//! Seen failing: every test against the five `Api` methods returning "not built".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; amounts grouped in lakhs"
)]

mod s26_payroll_fixture;

use std::collections::BTreeMap;
use std::fmt::Debug;

use ledgerly_api::payroll::form138::{
    Form138File, Form138Options, SALARY_CHALLAN_KEY, SalaryChallanDetails,
};
use ledgerly_api::payroll::masters::PAY_HEAD_PREFIX;
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{Calculation, PayHeadType, SalaryOwner};
use ledgerly_api::payroll::vouchers::PayrollFill;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Clock, DrCr, Outcome, Paise, UserId, VoucherId};
use ledgerly_store::{Actor, AuditMeta, Event, SqliteStore, Store};
use s26_payroll_fixture::*;
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn counterfoil() -> SalaryChallanDetails {
    SalaryChallanDetails {
        bsr_code: "0510308".to_owned(),
        challan_number: "00417".to_owned(),
        challan_date: date!(2026 - 06 - 07),
        interest: rs(0),
        fee: rs(0),
    }
}

/// April and May posted, their tax paid on 7 June 2026 by challan 00417 (voucher 9301).
fn paid_books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    let draft = value(api.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
        &by_neft(BANK),
        date!(2026 - 06 - 07),
        VoucherId(9301),
    ));
    value(api.execute(Command::PostVoucher(draft)));
    ok(api
        .set_salary_challan(VoucherId(9301), &counterfoil())
        .unwrap());
    (dir, api)
}

fn options() -> Form138Options {
    Form138Options {
        sequence: 1,
        earlier_regular: false,
        previous_token: None,
        on_duty_counted: None,
    }
}

fn record(count: usize, set: &[(usize, &str)]) -> String {
    let mut f = vec![String::new(); count];
    for (n, v) in set {
        f[n - 1] = (*v).to_string();
    }
    f.join("^")
}

/// The salary tax payment debits the salary tax ledger and credits the bank with the April and
/// May tax, 13,867 × 2 = 27,734. Its challan sits under its own key: the TDS stat payments
/// (Form 26Q or 140) do not list it, and nothing is left pending.
#[test]
fn salary_tax_is_paid_by_its_own_challan_apart_from_the_non_salary_payments() {
    let (_dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    let pending: Vec<_> = value(api.pending_salary_tax())
        .into_iter()
        .map(|p| (p.voucher, p.employee, p.name, p.pending))
        .collect();
    assert_eq!(
        pending,
        vec![
            (VoucherId(9101), MEERA, "Meera Shah".to_owned(), rs(13_867)),
            (VoucherId(9102), MEERA, "Meera Shah".to_owned(), rs(13_867)),
        ]
    );
    let draft = value(api.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
        &by_neft(BANK),
        date!(2026 - 06 - 07),
        VoucherId(9301),
    ));
    let lines: Vec<_> = draft
        .ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount.side, l.amount.amount))
        .collect();
    assert_eq!(
        lines,
        vec![(TDS, DrCr::Dr, rs(27_734)), (BANK, DrCr::Cr, rs(27_734))]
    );
    assert!(draft.rare.extra.contains_key(SALARY_CHALLAN_KEY));
    assert!(!draft.rare.extra.contains_key("tds.challan"));
    value(api.execute(Command::PostVoucher(draft)));
    assert_eq!(value(api.pending_salary_tax()), vec![]);
    assert_eq!(value(api.stat_payments(TaxKind::Tds)), vec![]);
    let paid = value(api.salary_tax_payments());
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].amount, rs(27_734));
    assert!(!paid[0].challan.is_complete());
    ok(api
        .set_salary_challan(VoucherId(9301), &counterfoil())
        .unwrap());
    let paid = value(api.salary_tax_payments());
    assert!(paid[0].challan.is_complete());
}

/// A salary tax ledger that is also a TDS duty ledger would let a non-salary stat payment pay
/// the same tax: refused.
#[test]
fn a_salary_tax_ledger_with_a_tds_duty_role_is_refused() {
    let (_dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    assert_eq!(
        api.set_tds_ledger_role(TDS, Some(&TdsLedgerRole::Duty { nature: None }))
            .unwrap(),
        Outcome::Value(())
    );
    let why = refusal(api.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
        &by_neft(BANK),
        date!(2026 - 05 - 07),
        VoucherId(9301),
    ));
    assert!(why.contains("TDS on Salary"), "{why}");
    assert!(why.contains("non-salary"), "{why}");
}

/// Q1 of 2026-27: one challan of 27,734.00 paying Meera's April and May rows, section code 1002
/// (employees other than government employees). Ravi had no tax and is left out by name.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one record per field list, as the format lists them"
)]
fn the_first_quarter_file_holds_each_salary_month_under_its_challan() {
    let (_dir, api) = paid_books();
    let f: Form138File = value(api.form_138_file(1, &options()));
    // Corrected in round s111: the utility stops at a file name of more than 12 characters.
    assert_eq!(f.file_name, "138Q126.txt");
    assert_eq!(f.left_out, vec!["Ravi Patil".to_owned()]);
    let fh = record(
        18,
        &[
            (1, "1"),
            (2, "FH"),
            (3, "SL1"),
            (4, "R"),
            (5, "20072026"),
            (6, "1"),
            (7, "D"),
            (8, "PNEF12345C"),
            (9, "1"),
            (10, "Ledgerly"),
        ],
    );
    let bh = record(
        72,
        &[
            (1, "2"),
            (2, "BH"),
            (3, "1"),
            (4, "1"),
            (5, "138"),
            (13, "PNEF12345C"),
            (15, "AABCF1234E"),
            (16, "202728"),
            (17, "202627"),
            (18, "Q1"),
            (19, "Fictional Fabricators"),
            (20, "India"),
            (21, "Plot 4, MIDC Bhosari"),
            (26, "19"),
            (27, "411026"),
            (28, "accounts@fictional.example"),
            (29, "91"),
            (30, "2027120000"),
            (32, "K"),
            (33, "Asha Kulkarni"),
            (34, "Director"),
            (35, "7 Lake View"),
            (40, "19"),
            (41, "411001"),
            (42, "asha@fictional.example"),
            (43, "India"),
            (44, "91"),
            (45, "9800000001"),
            (47, "27734.00"),
            // Corrected in round s111: the validation utility (FVU 1.2) refuses an empty count of
            // salary details (T-FV-2127), and Protean's sample file 138RQ1.txt has 0.
            (49, "0"),
            (52, "N"),
            (59, "ABCPK1234D"),
        ],
    );
    let cd = record(
        30,
        &[
            (1, "3"),
            (2, "CD"),
            (3, "1"),
            (4, "1"),
            (5, "2"),
            (6, "N"),
            (8, "27734.00"),
            (9, "0.00"),
            (10, "0.00"),
            (11, "0.00"),
            (12, "27734.00"),
            (13, "C"),
            (15, "0510308"),
            (17, "00417"),
            (19, "07062026"),
            (21, "27734.00"),
            (22, "27734.00"),
            (23, "200"),
            (24, "0.00"),
            (25, "0.00"),
        ],
    );
    let dd = |line: &str, serial: &str, on: &str| {
        record(
            45,
            &[
                (1, line),
                (2, "DD"),
                (3, "1"),
                (4, serial),
                (5, "1"),
                (6, "O"),
                (8, "ABCPK1234F"),
                (9, "Meera Shah"),
                (15, "1002"),
                (18, "Y"),
                (19, on),
                (20, "156250.00"),
                (24, "13867.00"),
                (25, "13867.00"),
                (27, on),
                (29, "07062026"),
            ],
        )
    };
    let want: Vec<String> = vec![
        fh,
        bh,
        cd,
        dd("4", "1", "30042026"),
        dd("5", "2", "31052026"),
    ];
    let got: Vec<&str> = f.text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert!(f.text.ends_with("\r\n"));
    assert_eq!(got, want);
}

/// A row belongs to the quarter of its date of deduction, the payroll voucher's date: June's
/// salary posted on 1 July 2026 is not in Q1's file, and Q2's file is refused while its tax is
/// unpaid.
#[test]
fn a_row_belongs_to_the_quarter_of_its_voucher_date() {
    let (_dir, mut api) = paid_books();
    salary_month(&mut api, 2026, 6, date!(2026 - 07 - 01), 9103);
    api.set_clock(Clock::Fixed(datetime!(2026-07-20 10:00 UTC)));
    let q1 = value(api.form_138_file(1, &options()));
    assert_eq!(q1.text.matches("^DD^").count(), 2);
    assert!(!q1.text.contains("01072026"));
    let why = refusal(api.form_138_file(2, &options()));
    assert!(why.contains("Meera Shah"), "{why}");
    assert!(why.contains("2026-07-01"), "{why}");
}

/// The screen's Form 24Q rows follow the same rule as the file: June's salary posted on 1 July
/// is a row of quarter 2, not of quarter 1 (Form 138 DD field 19, "Date of payment / credit ...
/// shall fall within the quarter"). Provenance: `derived` from that field's remark.
///
/// Seen failing: `form_24q` placed rows by the salary period, so quarter 1 listed three rows.
#[test]
fn the_screen_rows_belong_to_the_quarter_of_their_voucher_date() {
    let (_dir, mut api) = paid_books();
    salary_month(&mut api, 2026, 6, date!(2026 - 07 - 01), 9103);
    let q1 = value(api.form_24q(1));
    let q2 = value(api.form_24q(2));
    let dates = |rows: &[ledgerly_api::payroll::reports::TdsRow]| {
        rows.iter()
            .filter(|r| !r.tax_deducted.is_zero())
            .map(|r| r.date)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        dates(&q1),
        vec![date!(2026 - 04 - 30), date!(2026 - 05 - 31)]
    );
    assert_eq!(dates(&q2), vec![date!(2026 - 07 - 01)]);
}

/// What the books do not settle is refused: a challan without its counterfoil, Q4 (not
/// published), an earlier regular statement without its token, and (by the payroll engine) a
/// reimbursement paid with taxed salary.
#[test]
fn a_row_with_an_earning_that_is_not_taxable_refuses_the_file() {
    // provenance: derived; DD field 20 asks for "the Amount paid to Employee", and the published
    // layout does not say whether an exempt earning counts. The head was made exempt after the
    // salaries were posted, which versions before round s111 allowed and which is refused since, so
    // the setting is stored as an older version stored it.
    let (dir, mut api) = paid_books();
    value(api.form_138_file(1, &options()));
    let mut exempt = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    exempt.taxable = false;
    assert!(refusal(api.put_pay_head(&exempt)).contains("create another pay head"));
    drop(api);
    let path = dir.path().join("company.ledgerly");
    SqliteStore::open(&path)
        .unwrap()
        .commit(
            &[Event::SettingChanged {
                key: format!("{PAY_HEAD_PREFIX}{}", HRA.0),
                before: String::new(),
                after: serde_json::to_string(&exempt).unwrap(),
            }],
            &AuditMeta {
                actor: Actor::User(UserId(1)),
                at: OffsetDateTime::UNIX_EPOCH,
                reason: None,
                app_version: "test".to_owned(),
            },
        )
        .unwrap();
    let mut api = Api::open(&path).unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026-07-20 10:00 UTC)));
    let why = refusal(api.form_138_file(1, &options()));
    assert!(why.contains("an earning that is not taxable"), "{why}");
}

#[test]
fn what_the_file_cannot_settle_is_refused() {
    let (_dir, mut api) = paid_books();
    assert!(refusal(api.form_138_file(4, &options())).contains("Q4"));
    let why = refusal(api.form_138_file(
        1,
        &Form138Options {
            earlier_regular: true,
            ..options()
        },
    ));
    assert!(why.contains("token"), "{why}");

    let (_dir2, mut unfilled) = form_138_books();
    salary_month(&mut unfilled, 2026, 4, date!(2026 - 04 - 30), 9101);
    let draft = value(unfilled.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
        &by_neft(BANK),
        date!(2026 - 05 - 07),
        VoucherId(9301),
    ));
    value(unfilled.execute(Command::PostVoucher(draft)));
    let why = refusal(unfilled.form_138_file(1, &options()));
    assert!(why.contains("BSR code"), "{why}");

    // Field 20 for a reimbursement is not settled. The payroll engine already refuses income tax
    // on a working that holds one ("its tax treatment is not built"), so no such row is posted.
    let conveyance = head(
        CONVEYANCE,
        PayHeadType::Reimbursements,
        Calculation::FlatRate,
    );
    ok(api.put_pay_head(&conveyance).unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 06 - 01),
            &[
                (HRA, Some(1_56_250)),
                (CONVEYANCE, Some(1_600)),
                (TDS, None),
            ],
        ))
        .unwrap());
    let why = refusal(api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 06 - 01),
        to: date!(2026 - 06 - 30),
        group: None,
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 06 - 30),
        id: VoucherId(9103),
        user_values: BTreeMap::new(),
    }));
    assert!(why.contains("reimbursement"), "{why}");
    assert_eq!(
        value(api.form_138_file(1, &options()))
            .text
            .matches("^DD^")
            .count(),
        2
    );
}

/// Round s110. Provenance: `derived` from the published format: CD fields 15 and 17 hold a BSR
/// code of 7 digits and a challan number of 5, and a challan's amounts are whole rupees.
#[test]
fn a_salary_challan_that_no_counterfoil_shows_is_refused() {
    let (_dir, mut api) = paid_books();
    let mut wrong = Vec::new();
    for (bsr, number, interest) in [
        ("051030", "00417", rs(0)),
        ("0510308", "417", rs(0)),
        ("0510308", "004170", rs(0)),
        ("0510308", "00417", Paise::new(50)),
    ] {
        let mut c = counterfoil();
        c.bsr_code = bsr.to_owned();
        c.challan_number = number.to_owned();
        c.interest = interest;
        wrong.push(c);
    }
    for c in wrong {
        refusal(api.set_salary_challan(VoucherId(9301), &c));
    }
    assert_eq!(
        value(api.salary_tax_payments())[0]
            .challan
            .challan_number
            .as_deref(),
        Some("00417")
    );
}

/// Round s110. Provenance: `derived`: the tax of May is deducted on 31 May, so a deposit for April
/// and May is not dated 30 May.
#[test]
fn salary_tax_is_not_paid_before_it_is_deducted() {
    let (_dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    let why = refusal(api.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
        &by_neft(BANK),
        date!(2026 - 05 - 30),
        VoucherId(9301),
    ));
    assert!(why.contains("2026-05-31"), "{why}");
}

/// Round s110: April's salary cancelled while its tax is paid would leave the payment covering a
/// deduction that is gone, and April posted again would show the tax as unpaid.
#[test]
fn a_salary_whose_tax_is_paid_is_not_cancelled_before_the_payment() {
    let (_dir, mut api) = paid_books();
    let why = refusal(api.execute(Command::CancelVoucher(VoucherId(9101))));
    assert!(why.contains("salary tax payment"), "{why}");
    refusal(api.execute(Command::DeleteVoucher(VoucherId(9101))));
    value(api.execute(Command::CancelVoucher(VoucherId(9301))));
    // May's tax counts what April paid and deducted, so May goes first.
    let why = refusal(api.execute(Command::CancelVoucher(VoucherId(9101))));
    assert!(why.contains("Salary, May 2026"), "{why}");
    refusal(api.execute(Command::DeleteVoucher(VoucherId(9101))));
    value(api.execute(Command::CancelVoucher(VoucherId(9102))));
    value(api.execute(Command::CancelVoucher(VoucherId(9101))));
}

/// Round s110: two drafts of one month, both worked before either is posted: the second is
/// refused when it is posted.
#[test]
fn one_month_drafted_twice_is_posted_once() {
    let (_dir, mut api) = form_138_books();
    let fill = |id| PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 04 - 01),
        to: date!(2026 - 04 - 30),
        group: None,
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 04 - 30),
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    };
    let one = value(api.payroll_draft(&fill(9101)));
    let two = value(api.payroll_draft(&fill(9102)));
    value(api.execute(Command::PostVoucher(one.voucher)));
    let why = refusal(api.execute(Command::PostVoucher(two.voucher)));
    assert!(why.contains("already processed"), "{why}");
}

/// Round s110: the TDS outstandings said nothing of salary's tax. Provenance: `derived`: tax of
/// 13,867 in April and in May; April's is due on 7 May and May's on 7 June (Rules 2026 r.218), so
/// on 20 May the 13,867 deducted by then is pending and late, and on 7 June 27,734 is pending with
/// April's late. Nothing is left once it is paid.
#[test]
fn the_tds_outstandings_name_the_tax_pending_on_salary() {
    let (_dir, mut api) = form_138_books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    for (on, pending, late) in [
        (date!(2026 - 05 - 07), 13_867, 0),
        (date!(2026 - 05 - 20), 13_867, 13_867),
        (date!(2026 - 06 - 07), 27_734, 13_867),
    ] {
        let o = value(api.tds_outstandings(TaxKind::Tds, on));
        assert_eq!(o.total_pending, rs(0));
        let Outcome::Value(Some(s)) = o.salary else {
            panic!("{:?}", o.salary)
        };
        assert_eq!(
            (s.pending, s.overdue),
            (rs(pending), Some(rs(late))),
            "{on}"
        );
    }
    let (_dir, api) = paid_books();
    let o = value(api.tds_outstandings(TaxKind::Tds, date!(2026 - 06 - 30)));
    assert_eq!(o.salary, Outcome::Value(None));
}

/// Round s111: a payment dated after the day had not been made on it. `derived`: 13,867 a month
/// for April and May, both paid on 7 June: on 6 June 27,734 is still owed.
#[test]
fn salary_tax_paid_after_the_day_is_outstanding_on_it() {
    let (_dir, api) = paid_books();
    let o = value(api.tds_outstandings(TaxKind::Tds, date!(2026 - 06 - 06)));
    let Outcome::Value(Some(s)) = o.salary else {
        panic!("{:?}", o.salary)
    };
    assert_eq!(s.pending, rs(27_734));
}
