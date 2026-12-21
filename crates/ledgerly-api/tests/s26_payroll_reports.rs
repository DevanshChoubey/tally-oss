//! S26: payroll reports over posted payroll vouchers: pay slip, pay sheet, attendance sheet,
//! payroll statement, the PF, ESI and professional tax statements, and Form 24Q and Form 16
//! data.
//!
//! Provenance: `derived` by hand from the rule packs' sources (EPF Scheme para 29 and the EPS
//! 8.33%, EDLI and admin rates in `pf.rs`; ESI rule 51 rates in `esi.rs`; the Maharashtra
//! schedule in `pt.rs`; the Income-tax Act 2025 sections in `income_tax.rs`; all read
//! 2026-11-30) and the report columns in the product's help (Single Pay Slip, Pay Sheet,
//! Payroll Statement, Attendance Sheet, Monthly Statement - PF and - ESI, Professional Tax
//! Statement, read 2026-11-30). October 2026 has 31 days, November 30. Each test writes its
//! working.
//!
//! Seen failing (round s26): with the report data always refused and the attendance sheet
//! empty, all eight failed (seven on `expected a value`, the attendance sheet on its
//! assertion). With the real module, the PF statement test failed when the check for a missing
//! PF contribution month was removed. The Form 16 test failed when the check for a complete
//! year was removed.
//! The two totals tests failed on their assertions (0 and `None`) with `pf_totals` and the
//! others returning zero and no employer total.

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

use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    Calculation, ComputeOn, EmployeeId, PayHeadType, Rounding, RoundingMethod, SalaryOwner,
    StatutoryType,
};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher, PayrollFill};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Date, Decimal, LedgerId, Outcome, Paise, VoucherId};
use s26_payroll_fixture::*;
use time::macros::date;

fn value<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn refused<T: Debug>(out: Result<Outcome<T>, ApiError>) {
    match out {
        Ok(Outcome::Unsupported(_)) => {}
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

fn d(n: i64) -> Decimal {
    Decimal::from(n)
}

/// Factory (Ravi, Arjun): Basic 12,000 on attendance, HRA 4,000, PF, ESI and Maharashtra PT,
/// with the employer's PF and ESI heads. Office (Meera): HRA 1,56,250 and income tax.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file();
    for (id, name, group) in [
        (RAVI, "Ravi Patil", FACTORY),
        (ARJUN, "Arjun Rao", FACTORY),
        (MEERA, "Meera Shah", OFFICE),
    ] {
        let mut e = employee(id, name, group);
        if group == FACTORY {
            e.esi.esi_number = format!("31001234{:02}", id.0);
        }
        ok(api.put_employee(&e).unwrap());
    }
    let ee = PayHeadType::EmployeeStatutoryDeductions;
    let er = PayHeadType::EmployerStatutoryContributions;
    let gross = ComputeOn::CurrentEarningsTotal;
    let mut tds = head(TDS, ee, Calculation::IncomeTaxSlab);
    tds.statutory = Some(StatutoryType::IncomeTax);
    tds.rounding = Rounding {
        method: RoundingMethod::Upward,
        limit: rs(1),
    };
    for h in [
        statutory(PF_EE, ee, StatutoryType::PfAccount, basic_only()),
        statutory(
            ESI_EE,
            ee,
            StatutoryType::EmployeeStateInsurance,
            gross.clone(),
        ),
        statutory(PT, ee, StatutoryType::ProfessionalTax, gross.clone()),
        statutory(EPF_ER, er, StatutoryType::PfAccount, ComputeOn::PfGross),
        statutory(EPS_ER, er, StatutoryType::EpsAccount, ComputeOn::PfGross),
        statutory(
            EDLI_ER,
            er,
            StatutoryType::EdliContribution,
            ComputeOn::PfGross,
        ),
        statutory(
            ADMIN_ER,
            PayHeadType::EmployerOtherCharges,
            StatutoryType::AdminCharges,
            ComputeOn::PfGross,
        ),
        statutory(ESI_ER, er, StatutoryType::EmployeeStateInsurance, gross),
        tds,
    ] {
        ok(api.put_pay_head(&h).unwrap());
    }
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
            date!(2026 - 04 - 01),
            &[
                (BASIC, Some(12_000)),
                (HRA, Some(4_000)),
                (PF_EE, None),
                (ESI_EE, None),
                (PT, None),
                (EPF_ER, None),
                (EPS_ER, None),
                (EDLI_ER, None),
                (ADMIN_ER, None),
                (ESI_ER, None),
            ],
        ))
        .unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 04 - 01),
            &[(HRA, Some(1_56_250)), (TDS, None)],
        ))
        .unwrap());
    (dir, api)
}

fn attendance(api: &mut Api, number: u64, date: Date, entries: &[(EmployeeId, Mark, i64)]) {
    ok(api
        .put_attendance_voucher(&AttendanceVoucher {
            number,
            date,
            narration: String::new(),
            entries: entries
                .iter()
                .map(|(employee, ty, value)| AttendanceEntry {
                    employee: *employee,
                    attendance_type: ty.id(),
                    value: d(*value),
                })
                .collect(),
        })
        .unwrap());
}

#[derive(Clone, Copy)]
enum Mark {
    Present,
    Absent,
}

impl Mark {
    fn id(self) -> ledgerly_api::payroll::rules::masters::AttendanceTypeId {
        match self {
            Mark::Present => PRESENT,
            Mark::Absent => ABSENT,
        }
    }
}

fn post(api: &mut Api, process: Process, month: (Date, Date), ledger: LedgerId, id: u64) {
    let draft = value(api.payroll_draft(&PayrollFill {
        process,
        from: month.0,
        to: month.1,
        group: match process {
            Process::PfContribution => None,
            Process::Salary | Process::EsiContribution | Process::NpsContribution => Some(FACTORY),
        },
        ledger,
        date: month.1,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
}

const OCT: (Date, Date) = (date!(2026 - 10 - 01), date!(2026 - 10 - 31));
const NOV: (Date, Date) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));

/// October: both present 31 days. November: Ravi present 30, Arjun present 27 and absent 3.
/// The factory's salary posted for both months; the PF and ESI contributions for November.
fn factory_books() -> (tempfile::TempDir, Api) {
    use Mark::{Absent, Present};
    let (dir, mut api) = file();
    attendance(
        &mut api,
        1,
        OCT.1,
        &[(RAVI, Present, 31), (ARJUN, Present, 31)],
    );
    attendance(
        &mut api,
        2,
        NOV.1,
        &[
            (RAVI, Present, 30),
            (ARJUN, Present, 27),
            (ARJUN, Absent, 3),
        ],
    );
    post(&mut api, Process::Salary, OCT, SALARY_PAYABLE, 9001);
    post(&mut api, Process::Salary, NOV, SALARY_PAYABLE, 9002);
    post(&mut api, Process::PfContribution, NOV, PF_PAYABLE, 9003);
    post(&mut api, Process::EsiContribution, NOV, ESI_PAYABLE, 9004);
    (dir, api)
}

#[test]
fn the_pay_slip_shows_the_month_and_the_year_to_date() {
    // provenance: derived — Ravi, November: Basic 12,000 (30 of 30 days), HRA 4,000; PF 12% of
    // 12,000 = 1,440; ESI 0.75% of 16,000 = 120; PT (Maharashtra, man above 10,000) 200.
    // Deductions 1,760, net 14,240. October the same, so the year to date (salary first
    // processed for October) doubles each: 24,000, 8,000, 2,880, 240, 400; present 31 + 30 = 61.
    let (_dir, api) = factory_books();
    let slip = value(api.pay_slip(RAVI, NOV.0, NOV.1));
    let lines: Vec<(LedgerId, Paise, Paise)> = slip
        .lines
        .iter()
        .map(|l| (l.pay_head, l.amount, l.year_to_date))
        .collect();
    assert_eq!(
        lines,
        vec![
            (BASIC, rs(12_000), rs(24_000)),
            (HRA, rs(4_000), rs(8_000)),
            (PF_EE, rs(1_440), rs(2_880)),
            (ESI_EE, rs(120), rs(240)),
            (PT, rs(200), rs(400)),
        ]
    );
    assert_eq!(
        (slip.earnings, slip.deductions, slip.net),
        (rs(16_000), rs(1_760), rs(14_240))
    );
    assert_eq!(slip.attendance.get(&PRESENT), Some(&d(30)));
    assert_eq!(slip.attendance_year_to_date.get(&PRESENT), Some(&d(61)));
    // No salary processed for December: refused, not a nil slip.
    refused(api.pay_slip(RAVI, date!(2026 - 12 - 01), date!(2026 - 12 - 31)));
}

#[test]
fn the_year_to_date_lists_a_pay_head_paid_only_earlier() {
    // provenance: derived — Meera: Conveyance 1,000 in April only, HRA 20,000 in both months. May's
    // slip counts 41,000 for the year, so it has to list the 1,000.
    let (_dir, mut api) = file();
    for (from, to, id, lines) in [
        (
            date!(2026 - 04 - 01),
            date!(2026 - 04 - 30),
            9101,
            vec![(HRA, Some(20_000)), (CONVEYANCE, Some(1_000))],
        ),
        (
            date!(2026 - 05 - 01),
            date!(2026 - 05 - 31),
            9102,
            vec![(HRA, Some(20_000))],
        ),
    ] {
        ok(api
            .put_salary_details(&salary(SalaryOwner::Group(OFFICE), from, &lines))
            .unwrap());
        let draft = value(api.payroll_draft(&PayrollFill {
            process: Process::Salary,
            from,
            to,
            group: Some(OFFICE),
            ledger: SALARY_PAYABLE,
            date: to,
            id: VoucherId(id),
            user_values: BTreeMap::new(),
        }));
        value(api.execute(Command::PostVoucher(draft.voucher)));
    }
    let slip = value(api.pay_slip(MEERA, date!(2026 - 05 - 01), date!(2026 - 05 - 31)));
    let lines: Vec<(LedgerId, Paise, Paise)> = slip
        .lines
        .iter()
        .map(|l| (l.pay_head, l.amount, l.year_to_date))
        .collect();
    assert_eq!(
        lines,
        vec![
            (HRA, rs(20_000), rs(40_000)),
            (CONVEYANCE, Paise::ZERO, rs(1_000))
        ]
    );
}

#[test]
fn a_salary_its_contributions_were_worked_from_is_not_cancelled_first() {
    // provenance: derived — November's PF (9003) and ESI (9004) contributions pay the employees of
    // its salary (9002). October's salary has none and no income tax follows it: it is cancelled.
    let (_dir, mut api) = factory_books();
    match api.execute(Command::CancelVoucher(VoucherId(9002))) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.reason.contains("PF Contribution"), "{}", u.reason);
            assert!(u.reason.contains("ESI Contribution"), "{}", u.reason);
        }
        other => panic!("{other:?}"),
    }
    refused(api.execute(Command::DeleteVoucher(VoucherId(9002))));
    for id in [9001, 9003, 9004, 9002] {
        value(api.execute(Command::CancelVoucher(VoucherId(id))));
    }
}

#[test]
fn a_pay_head_posted_keeps_its_type() {
    // provenance: derived — HRA as a deduction would turn the posted earnings into deductions in
    // every report. Its rounding changes nothing posted, and is saved.
    let (_dir, mut api) = factory_books();
    let deduction = head(HRA, PayHeadType::Deductions, Calculation::FlatRate);
    refused(api.put_pay_head(&deduction));
    let mut hra = head(HRA, PayHeadType::Earnings, Calculation::FlatRate);
    hra.rounding.method = RoundingMethod::Upward;
    ok(api.put_pay_head(&hra).unwrap());
}

#[test]
fn the_pay_sheet_lists_each_employee_by_pay_head() {
    // provenance: derived — Arjun, November: Basic 12,000 × 27 / 30 = 10,800; HRA 4,000;
    // earnings 14,800; PF 12% of 10,800 = 1,296; ESI 0.75% of 14,800 = 111.00; PT 200;
    // deductions 1,607; net 13,193. Ravi as on his slip. Totals: Basic 22,800, HRA 8,000,
    // PF 2,736, ESI 231, PT 400; earnings 30,800, deductions 3,367, net 27,433.
    let (_dir, api) = factory_books();
    let sheet = value(api.pay_sheet(NOV.0, NOV.1, Some(FACTORY)));
    assert_eq!(sheet.pay_heads, vec![BASIC, HRA, PF_EE, ESI_EE, PT]);
    let row = |e: EmployeeId| sheet.rows.iter().find(|r| r.employee == e).unwrap();
    assert_eq!(
        row(ARJUN).amounts,
        vec![
            Some(rs(10_800)),
            Some(rs(4_000)),
            Some(rs(1_296)),
            Some(rs(111)),
            Some(rs(200))
        ]
    );
    assert_eq!(
        (row(ARJUN).earnings, row(ARJUN).deductions, row(ARJUN).net),
        (rs(14_800), rs(1_607), rs(13_193))
    );
    assert_eq!(row(RAVI).net, rs(14_240));
    assert_eq!(
        sheet.totals,
        vec![rs(22_800), rs(8_000), rs(2_736), rs(231), rs(400)]
    );
    assert_eq!(
        (sheet.earnings, sheet.deductions, sheet.net),
        (rs(30_800), rs(3_367), rs(27_433))
    );
    // The office has no salary processed: no rows.
    assert_eq!(
        value(api.pay_sheet(NOV.0, NOV.1, Some(OFFICE))).rows.len(),
        0
    );
}

#[test]
fn the_attendance_sheet_adds_up_the_attendance_vouchers() {
    // provenance: derived — November's voucher: Ravi present 30; Arjun present 27, absent 3.
    // Columns are the types Present, Absent, Pieces; totals 57, 3, 0.
    let (_dir, api) = factory_books();
    let sheet = api.attendance_sheet(NOV.0, NOV.1, None).unwrap();
    assert_eq!(sheet.types, vec![PRESENT, ABSENT, PIECES]);
    assert_eq!(
        sheet.rows,
        vec![
            (RAVI, vec![d(30), d(0), d(0)]),
            (ARJUN, vec![d(27), d(3), d(0)])
        ]
    );
    assert_eq!(sheet.totals, vec![d(57), d(3), d(0)]);
}

#[test]
fn the_payroll_statement_gives_one_pay_head_by_employee() {
    // provenance: derived — PF over October and November: Ravi 1,440 + 1,440 = 2,880; Arjun
    // 1,440 (October, 31 of 31 days) + 1,296 = 2,736; total 5,616. EDLI is the
    // establishment's (60 + 54 = 114, not split by employee): refused.
    let (_dir, api) = factory_books();
    let s = value(api.payroll_statement(PF_EE, OCT.0, NOV.1, None));
    let rows: Vec<(EmployeeId, Paise)> = s.rows.iter().map(|r| (r.employee, r.amount)).collect();
    assert_eq!(rows, vec![(RAVI, rs(2_880)), (ARJUN, rs(2_736))]);
    assert_eq!(s.total, rs(5_616));
    refused(api.payroll_statement(EDLI_ER, NOV.0, NOV.1, None));
}

#[test]
fn the_pf_statement_gives_wages_and_both_shares() {
    // provenance: derived — Ravi: PF wages 12,000, employee 1,440; EPS 8.33% = 999.60 → 1,000;
    // EPF 1,440 − 1,000 = 440. Arjun: wages 10,800, employee 1,296; EPS 899.64 → 900; EPF 1,296
    // − 900 = 396. October has no PF contribution voucher: the employer's shares are not
    // shown for October and November together.
    let (_dir, api) = factory_books();
    let rows = value(api.pf_statement(NOV.0, NOV.1, None));
    let got: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.employee,
                r.worked_days,
                r.earned_wages,
                r.employee_share,
                r.eps,
                r.epf,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (
                RAVI,
                d(30),
                rs(12_000),
                rs(1_440),
                Some(rs(1_000)),
                Some(rs(440))
            ),
            (
                ARJUN,
                d(27),
                rs(10_800),
                rs(1_296),
                Some(rs(900)),
                Some(rs(396))
            ),
        ]
    );
    assert_eq!(rows[0].pf_number, "MH/PUN/0012345/000/0000001");
    let both = value(api.pf_statement(OCT.0, NOV.1, None));
    assert_eq!(both[0].employee_share, rs(2_880));
    assert_eq!((both[0].eps, both[0].epf), (None, None));
}

#[test]
fn the_esi_and_pt_statements_give_wages_and_contributions() {
    // provenance: derived — ESI wages 16,000 and 14,800: employee 0.75% = 120 and 111.00;
    // employer 3.25% = 520 and 481.00. PT on the same wages: 200 each.
    let (_dir, api) = factory_books();
    let esi: Vec<_> = value(api.esi_statement(NOV.0, NOV.1, None))
        .into_iter()
        .map(|r| {
            (
                r.employee,
                r.esi_number,
                r.earned_wages,
                r.employee_share,
                r.employer_share,
            )
        })
        .collect();
    assert_eq!(
        esi,
        vec![
            (
                RAVI,
                "3100123401".to_owned(),
                rs(16_000),
                rs(120),
                Some(rs(520))
            ),
            (
                ARJUN,
                "3100123403".to_owned(),
                rs(14_800),
                rs(111),
                Some(rs(481))
            ),
        ]
    );
    let pt: Vec<_> = value(api.pt_statement(NOV.0, NOV.1, None))
        .into_iter()
        .map(|r| (r.employee, r.worked_days, r.gross_wages, r.value))
        .collect();
    assert_eq!(
        pt,
        vec![
            (RAVI, d(30), rs(16_000), rs(200)),
            (ARJUN, d(27), rs(14_800), rs(200))
        ]
    );
}

fn office_month(api: &mut Api, year: i32, month: u8, id: u64) {
    let m = time::Month::try_from(month).unwrap();
    let from = Date::from_calendar_date(year, m, 1).unwrap();
    let to = Date::from_calendar_date(year, m, time::util::days_in_month(m, year)).unwrap();
    let draft = value(api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from,
        to,
        group: Some(OFFICE),
        ledger: SALARY_PAYABLE,
        date: to,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
}

/// The tax year's months in order: April 2026 to March 2027.
const YEAR: [(i32, u8); 12] = [
    (2026, 4),
    (2026, 5),
    (2026, 6),
    (2026, 7),
    (2026, 8),
    (2026, 9),
    (2026, 10),
    (2026, 11),
    (2026, 12),
    (2027, 1),
    (2027, 2),
    (2027, 3),
];

#[test]
fn form_24q_lists_each_salary_payment_of_the_quarter() {
    // provenance: derived — Meera, HRA 1,56,250: April's tax 1,66,400 ÷ 12 = 13,866.67, upward
    // 13,867; May (1,66,400 − 13,867) ÷ 11 = 13,866.64, upward 13,867 (see
    // s26_payroll_statutory.rs).
    let (_dir, mut api) = file();
    office_month(&mut api, 2026, 4, 9101);
    office_month(&mut api, 2026, 5, 9102);
    let rows: Vec<_> = value(api.form_24q(1))
        .into_iter()
        .map(|r| (r.employee, r.pan, r.date, r.amount_paid, r.tax_deducted))
        .collect();
    let pan = "ABCPK1234F".to_owned();
    assert_eq!(
        rows,
        vec![
            (
                MEERA,
                pan.clone(),
                date!(2026 - 04 - 30),
                rs(1_56_250),
                rs(13_867)
            ),
            (MEERA, pan, date!(2026 - 05 - 31), rs(1_56_250), rs(13_867)),
        ]
    );
    assert_eq!(value(api.form_24q(2)).len(), 0);
    refused(api.form_24q(5));
}

#[test]
fn form_16_is_the_years_computation_once_march_is_posted() {
    // provenance: derived — Meera: 1,56,250 × 12 = 18,75,000 less 75,000 = 18,00,000; tax
    // 1,60,000; cess 6,400; the year 1,66,400. Each month (1,66,400 − deducted) ÷ months left
    // including this one, upward to the rupee: April to November 13,867 (13,866.67, .64, .60,
    // .56, .50, .43, .33, .20); December (1,66,400 − 1,10,936) ÷ 4 = 13,866; January 41,598 ÷
    // 3 = 13,866; February 27,732 ÷ 2 = 13,866; March 13,866. Quarters: 41,601, 41,601,
    // 41,600, 41,598; deducted 1,66,400, nothing left to deduct.
    let (_dir, mut api) = file();
    for (i, (y, m)) in YEAR.iter().enumerate() {
        if *m == 3 {
            refused(api.form_16(MEERA));
        }
        office_month(&mut api, *y, *m, 9200 + i as u64);
    }
    let f = value(api.form_16(MEERA));
    let paid = rs(4_68_750);
    assert_eq!(
        f.quarters,
        vec![
            (1, paid, rs(41_601)),
            (2, paid, rs(41_601)),
            (3, paid, rs(41_600)),
            (4, paid, rs(41_598))
        ]
    );
    assert_eq!(f.computation.gross, rs(18_75_000));
    assert_eq!(f.computation.total_income, rs(18_00_000));
    assert_eq!(f.computation.annual, rs(1_66_400));
    assert_eq!(f.deducted, rs(1_66_400));
    assert_eq!(f.computation.monthly, Decimal::ZERO);
}

/// The office's salary for every month of [`YEAR`] but those of `skip`, `june` dated apart.
fn office_year(skip: &[u8], june: Date) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = file();
    // A flat 20,000 and no income tax head, which would refuse a skipped month by itself.
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 04 - 01),
            &[(HRA, Some(20_000))],
        ))
        .unwrap());
    for (i, (y, m)) in YEAR.iter().enumerate() {
        if skip.contains(m) {
            continue;
        }
        let month = time::Month::try_from(*m).unwrap();
        let from = Date::from_calendar_date(*y, month, 1).unwrap();
        let to = Date::from_calendar_date(*y, month, month.length(*y)).unwrap();
        let draft = value(api.payroll_draft(&PayrollFill {
            process: Process::Salary,
            from,
            to,
            group: Some(OFFICE),
            ledger: SALARY_PAYABLE,
            date: if *m == 6 { june } else { to },
            id: VoucherId(9300 + i as u64),
            user_values: BTreeMap::new(),
        }));
        value(api.execute(Command::PostVoucher(draft.voucher)));
    }
    (dir, api)
}

#[test]
fn form_16_places_a_salary_in_the_quarter_of_its_voucher_date() {
    // provenance: derived — June's 20,000 paid on 2 July is deducted in quarter 2, as Form 24Q and
    // the statement file have it: 40,000, 80,000, 60,000, 60,000.
    let (_dir, api) = office_year(&[], date!(2026 - 07 - 02));
    let paid: Vec<Paise> = value(api.form_16(MEERA))
        .quarters
        .iter()
        .map(|q| q.1)
        .collect();
    assert_eq!(paid, vec![rs(40_000), rs(80_000), rs(60_000), rs(60_000)]);
}

#[test]
fn form_16_is_refused_with_a_month_between_not_posted() {
    // provenance: derived — with May and June unposted the year would be 2,00,000 for 2,40,000.
    let (_dir, api) = office_year(&[5, 6], date!(2026 - 06 - 30));
    match api.form_16(MEERA) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("May 2026"), "{}", u.reason),
        other => panic!("{other:?}"),
    }
}

#[test]
fn form_24q_lists_a_march_salary_paid_in_april() {
    // provenance: derived — Form 138 DD field 19: the date of payment or credit falls within the
    // quarter. The salary for March 2026 dated 5 April 2026 is a row of quarter 1 of 2026-27, as
    // the statement file has it.
    let (_dir, mut api) = file();
    let mut meera = employee(MEERA, "Meera Shah", OFFICE);
    meera.joined = date!(2026 - 03 - 01);
    ok(api.put_employee(&meera).unwrap());
    ok(api
        .put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            date!(2026 - 03 - 01),
            &[(HRA, Some(20_000))],
        ))
        .unwrap());
    let draft = value(api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from: date!(2026 - 03 - 01),
        to: date!(2026 - 03 - 31),
        group: Some(OFFICE),
        ledger: SALARY_PAYABLE,
        date: date!(2026 - 04 - 05),
        id: VoucherId(9101),
        user_values: BTreeMap::new(),
    }));
    value(api.execute(Command::PostVoucher(draft.voucher)));
    let rows = value(api.form_24q(1));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].amount_paid, rs(20_000));
}

#[test]
fn the_statement_totals_add_up_each_column() {
    // provenance: derived — PF wages 12,000 + 10,800 = 22,800; employee 1,440 + 1,296 = 2,736;
    // EPS 1,000 + 900 = 1,900; EPF 440 + 396 = 836. ESI wages 16,000 + 14,800 = 30,800;
    // employee 120 + 111 = 231; employer 520 + 481 = 1,001. PT wages 30,800; tax 200 + 200 =
    // 400. October and November together: no PF contribution voucher for October, so the
    // employer's columns have no total.
    use ledgerly_api::payroll::reports::{esi_totals, pf_totals, pt_totals};
    let (_dir, api) = factory_books();
    let pf = pf_totals(&value(api.pf_statement(NOV.0, NOV.1, None))).unwrap();
    assert_eq!(
        (pf.earned_wages, pf.employee_share, pf.eps, pf.epf),
        (rs(22_800), rs(2_736), Some(rs(1_900)), Some(rs(836)))
    );
    let both = pf_totals(&value(api.pf_statement(OCT.0, NOV.1, None))).unwrap();
    assert_eq!((both.eps, both.epf), (None, None));
    let esi = esi_totals(&value(api.esi_statement(NOV.0, NOV.1, None))).unwrap();
    assert_eq!(
        (esi.earned_wages, esi.employee_share, esi.employer_share),
        (rs(30_800), rs(231), Some(rs(1_001)))
    );
    let pt = pt_totals(&value(api.pt_statement(NOV.0, NOV.1, None))).unwrap();
    assert_eq!((pt.gross_wages, pt.value), (rs(30_800), rs(400)));
}

#[test]
fn the_form_24q_totals_add_up_the_quarter() {
    // provenance: derived — April and May: 1,56,250 × 2 = 3,12,500 paid; 13,867 × 2 = 27,734.
    use ledgerly_api::payroll::reports::tds_totals;
    let (_dir, mut api) = file();
    office_month(&mut api, 2026, 4, 9101);
    office_month(&mut api, 2026, 5, 9102);
    let t = tds_totals(&value(api.form_24q(1))).unwrap();
    assert_eq!((t.amount_paid, t.tax_deducted), (rs(3_12_500), rs(27_734)));
}
