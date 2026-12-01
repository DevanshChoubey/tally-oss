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
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    Calculation, PayHeadType, Rounding, RoundingMethod, SalaryOwner, StatutoryType,
};
use ledgerly_api::payroll::vouchers::PayrollFill;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, StatementContact, TdsLedgerRole,
};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Clock, Date, DrCr, Outcome, Pan, StateCode, VoucherId};
use ledgerly_model::{Address, Company};
use ledgerly_tds::{DeductorOffice, DeductorStatus};
use s26_payroll_fixture::*;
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

fn full_company() -> Company {
    let mut c = company();
    c.pan = Some(Pan::parse("AABCF1234E").unwrap());
    c.address = Address {
        lines: vec!["Plot 4, MIDC Bhosari".to_owned()],
        pincode: Some("411026".to_owned()),
        state: Some(StateCode::new(27).unwrap()),
        country: String::new(),
    };
    c
}

fn details() -> DeductorDetails {
    DeductorDetails {
        tan: "PNEF12345C".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Asha Kulkarni".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: BTreeMap::new(),
        bank: false,
        seller_years: BTreeMap::new(),
        income_tax: DeductorIncomeTax::default(),
        statement: Box::new(StatementContact {
            branch: String::new(),
            email: "accounts@fictional.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027120000".to_owned(),
            responsible_pan: "ABCPK1234D".to_owned(),
            responsible_address: vec!["7 Lake View".to_owned()],
            responsible_state: Some(StateCode::new(27).unwrap()),
            responsible_pin: "411001".to_owned(),
            responsible_email: "asha@fictional.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
    }
}

/// Meera (Office): HRA 1,56,250 and income tax. Ravi (Factory): HRA 20,000 and income tax.
/// TDS is enabled with the deductor details; the salary tax ledger has no TDS role.
fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file_with(&full_company());
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&details()))
            .unwrap(),
        Outcome::Value(())
    );
    for (id, name, group) in [(RAVI, "Ravi Patil", FACTORY), (MEERA, "Meera Shah", OFFICE)] {
        ok(api.put_employee(&employee(id, name, group)).unwrap());
    }
    let mut tds = head(
        TDS,
        PayHeadType::EmployeeStatutoryDeductions,
        Calculation::IncomeTaxSlab,
    );
    tds.statutory = Some(StatutoryType::IncomeTax);
    tds.rounding = Rounding {
        method: RoundingMethod::Upward,
        limit: rs(1),
    };
    ok(api.put_pay_head(&tds).unwrap());
    for (group, hra) in [(OFFICE, 1_56_250), (FACTORY, 20_000)] {
        ok(api
            .put_salary_details(&salary(
                SalaryOwner::Group(group),
                date!(2026 - 04 - 01),
                &[(HRA, Some(hra)), (TDS, None)],
            ))
            .unwrap());
    }
    api.set_clock(Clock::Fixed(datetime!(2026-07-20 10:00 UTC)));
    (dir, api)
}

/// Posts the salary of every employee for `year`-`month`, dated `on`.
fn salary_month(api: &mut Api, year: i32, month: u8, on: Date, id: u64) {
    let m = time::Month::try_from(month).unwrap();
    let from = Date::from_calendar_date(year, m, 1).unwrap();
    let to = Date::from_calendar_date(year, m, time::util::days_in_month(m, year)).unwrap();
    let draft = value(api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from,
        to,
        group: None,
        ledger: SALARY_PAYABLE,
        date: on,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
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
    let (dir, mut api) = books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    salary_month(&mut api, 2026, 5, date!(2026 - 05 - 31), 9102);
    let draft = value(api.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 05 - 31),
        BANK,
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
    let (_dir, mut api) = books();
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
        BANK,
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
    assert!(draft.extra.contains_key(SALARY_CHALLAN_KEY));
    assert!(!draft.extra.contains_key("tds.challan"));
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
    let (_dir, mut api) = books();
    salary_month(&mut api, 2026, 4, date!(2026 - 04 - 30), 9101);
    assert_eq!(
        api.set_tds_ledger_role(TDS, Some(&TdsLedgerRole::Duty { nature: None }))
            .unwrap(),
        Outcome::Value(())
    );
    let why = refusal(api.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
        BANK,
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
    assert_eq!(f.file_name, "PNEF12345C_138_Q1_2026-27.txt");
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

/// What the books do not settle is refused: a challan without its counterfoil, Q4 (not
/// published), an earlier regular statement without its token, and (by the payroll engine) a
/// reimbursement paid with taxed salary.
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

    let (_dir2, mut unfilled) = books();
    salary_month(&mut unfilled, 2026, 4, date!(2026 - 04 - 30), 9101);
    let draft = value(unfilled.salary_tax_payment_draft(
        date!(2026 - 04 - 01),
        date!(2026 - 04 - 30),
        BANK,
        date!(2026 - 05 - 07),
        VoucherId(9301),
    ));
    value(unfilled.execute(Command::PostVoucher(draft)));
    let why = refusal(unfilled.form_138_file(1, &options()));
    assert!(why.contains("BSR code"), "{why}");

    // Field 20 for a reimbursement or a non-taxable earning is not settled. The payroll engine
    // already refuses income tax on a working that holds either ("its tax treatment is not
    // built", "exemptions are not built"), so no such row reaches the file; the file's own
    // check stays behind it.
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
