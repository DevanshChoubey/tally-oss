//! One employee's pay for one month: the calculation types, their order, rounding and the cases
//! Ledgerly refuses.
//!
//! Provenance: `derived` by hand from the product's pay head help (help.tallysolutions.com
//! /tally-prime/payroll/..., read 2026-11-30) and the formulas in `compute.rs`'s module docs
//! ("On Attendance" by months: rate × days ÷ per-day basis; leave without pay: rate less that
//! share; by days: rate × days; "On Production": rate × units; "As Computed Value": the slab
//! holding the base). Each test writes its working.
//!
//! Seen failing (round s26): the six value tests failed on their assertions against a stub
//! that refused every month; the five refusal tests failed with each refusal disabled in turn
//! (calendar month, joining date, days above the basis, a formula head not yet worked, a
//! negative net).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use ledgerly_core::{Date, LedgerId, Outcome, Paise};
use ledgerly_payroll::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    PayHead, PayHeadType, PerDayBasis, SalaryDetails, SalaryLine, SalaryOwner, Slab, SlabRevision,
    SlabValue,
};
use ledgerly_payroll::statutory::{StatutoryContext, TaxToDate};
use ledgerly_payroll::{PayInput, PayWorking, Process, compute_pay};
use rust_decimal::Decimal;
use time::macros::date;

const PRESENT: AttendanceTypeId = AttendanceTypeId(1);
const ABSENT: AttendanceTypeId = AttendanceTypeId(2);
const PIECES: AttendanceTypeId = AttendanceTypeId(3);

fn types() -> BTreeMap<AttendanceTypeId, AttendanceType> {
    [
        (PRESENT, "Present", AttendanceKind::AttendanceWithPay, ""),
        (ABSENT, "Absent", AttendanceKind::LeaveWithoutPay, ""),
        (PIECES, "Pieces", AttendanceKind::Production, "Pcs"),
    ]
    .into_iter()
    .map(|(id, name, kind, unit)| {
        (
            id,
            AttendanceType {
                id,
                name: name.to_owned(),
                under: None,
                kind,
                unit: unit.to_owned(),
            },
        )
    })
    .collect()
}

fn on_attendance(ledger: LedgerId, attendance: AttendanceTypeId, per_day: PerDayBasis) -> PayHead {
    head(
        ledger,
        PayHeadType::Earnings,
        Calculation::OnAttendance {
            attendance,
            period: CalcPeriod::Months,
            per_day,
        },
    )
}

struct Case {
    employee: Employee,
    heads: BTreeMap<LedgerId, PayHead>,
    lines: Vec<SalaryLine>,
    attendance: BTreeMap<AttendanceTypeId, Decimal>,
    user_values: BTreeMap<LedgerId, Paise>,
    from: Date,
    to: Date,
}

impl Case {
    fn new(heads: Vec<(PayHead, Option<Paise>)>) -> Self {
        let lines = heads
            .iter()
            .map(|(h, rate)| SalaryLine {
                pay_head: h.ledger,
                rate: *rate,
            })
            .collect();
        Case {
            employee: employee(1, "Ravi Patil", date!(2026 - 04 - 01)),
            heads: heads.into_iter().map(|(h, _)| (h.ledger, h)).collect(),
            lines,
            attendance: BTreeMap::new(),
            user_values: BTreeMap::new(),
            from: date!(2026 - 11 - 01),
            to: date!(2026 - 11 - 30),
        }
    }

    fn days(mut self, ty: AttendanceTypeId, d: Decimal) -> Self {
        self.attendance.insert(ty, d);
        self
    }

    fn run(&self) -> Outcome<PayWorking> {
        let types = types();
        let details = SalaryDetails {
            owner: SalaryOwner::Employee(self.employee.id),
            from: date!(2026 - 04 - 01),
            lines: self.lines.clone(),
        };
        let ctx = StatutoryContext {
            pf_rate: Some(pct(12, 0)),
            tax_to_date: TaxToDate::default(),
            esi_covered_earlier: None,
        };
        compute_pay(&PayInput {
            employee: &self.employee,
            heads: &self.heads,
            attendance_types: &types,
            details: &details,
            from: self.from,
            to: self.to,
            attendance: &self.attendance,
            user_values: &self.user_values,
            statutory: &ctx,
            process: Process::Salary,
        })
        .unwrap()
    }
}

fn value(o: Outcome<PayWorking>) -> PayWorking {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn d(v: i64) -> Decimal {
    Decimal::from(v)
}

#[test]
fn a_month_of_every_calculation_type_adds_up_to_the_net_salary() {
    // provenance: derived — November 2026 has 30 days.
    // Basic on attendance (Present), 30,000 × 28 ÷ 30 = 28,000.
    // HRA on leave without pay (Absent), 12,000 − 12,000 × 3 ÷ 30 = 12,000 − 1,200 = 10,800.
    // Conveyance flat 1,600. Piece rate 2.50 × 410 Pcs = 1,025.
    // Bonus computed on Basic: slab above 25,000 is a fixed 2,000 (Basic 28,000 is above it).
    // Canteen typed in the voucher: 350.
    // Earnings 28,000 + 10,800 + 1,600 + 1,025 + 2,000 = 43,425; net 43,425 − 350 = 43,075.
    let bonus = head(
        BONUS,
        PayHeadType::Earnings,
        Calculation::Computed {
            compute: basic_only(),
            revisions: vec![SlabRevision {
                from: date!(2026 - 04 - 01),
                slabs: vec![
                    Slab {
                        greater_than: Paise::ZERO,
                        up_to: Some(rs(25_000)),
                        value: SlabValue::Percent(pct(10, 0)),
                    },
                    Slab {
                        greater_than: rs(25_000),
                        up_to: None,
                        value: SlabValue::Amount(rs(2_000)),
                    },
                ],
            }],
        },
    );
    let mut case = Case::new(vec![
        (
            on_attendance(BASIC, PRESENT, PerDayBasis::CalendarPeriod),
            Some(rs(30_000)),
        ),
        (
            on_attendance(HRA, ABSENT, PerDayBasis::CalendarPeriod),
            Some(rs(12_000)),
        ),
        (
            head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
            Some(rs(1_600)),
        ),
        (
            head(
                PIECE,
                PayHeadType::Earnings,
                Calculation::OnProduction { production: PIECES },
            ),
            Some(Paise::new(250)),
        ),
        (bonus, None),
        (
            head(CANTEEN, PayHeadType::Deductions, Calculation::UserDefined),
            None,
        ),
    ])
    .days(PRESENT, d(28))
    .days(ABSENT, d(3))
    .days(PIECES, d(410));
    case.user_values.insert(CANTEEN, rs(350));
    let w = value(case.run());
    assert_eq!(w.amount_of(BASIC), Some(rs(28_000)));
    assert_eq!(w.amount_of(HRA), Some(rs(10_800)));
    assert_eq!(w.amount_of(CONVEYANCE), Some(rs(1_600)));
    assert_eq!(w.amount_of(PIECE), Some(rs(1_025)));
    assert_eq!(w.amount_of(BONUS), Some(rs(2_000)));
    assert_eq!(w.amount_of(CANTEEN), Some(rs(350)));
    assert_eq!(w.earnings, rs(43_425));
    assert_eq!(w.deductions, rs(350));
    assert_eq!(w.net, rs(43_075));
}

#[test]
fn a_percentage_slab_is_worked_on_the_base_and_rounded_by_the_head() {
    // provenance: derived — Basic 31,000 × 29 ÷ 30 = 29,966.666…, normal rounding to the rupee
    // gives 29,967. Bonus 8.33% of Basic 29,967 = 2,496.2511, rounded 2,496.
    let bonus = head(
        BONUS,
        PayHeadType::Earnings,
        Calculation::Computed {
            compute: basic_only(),
            revisions: percent_slab(date!(2026 - 04 - 01), pct(833, 2)),
        },
    );
    let w = value(
        Case::new(vec![
            (
                on_attendance(BASIC, PRESENT, PerDayBasis::CalendarPeriod),
                Some(rs(31_000)),
            ),
            (bonus, None),
        ])
        .days(PRESENT, d(29))
        .run(),
    );
    assert_eq!(w.amount_of(BASIC), Some(rs(29_967)));
    assert_eq!(w.amount_of(BONUS), Some(rs(2_496)));
    assert_eq!(w.net, rs(32_463));
}

#[test]
fn a_user_defined_per_day_basis_divides_by_its_days() {
    // provenance: derived — 26,000 × 24 ÷ 26 = 24,000.
    let w = value(
        Case::new(vec![(
            on_attendance(BASIC, PRESENT, PerDayBasis::UserDefined { days: 26 }),
            Some(rs(26_000)),
        )])
        .days(PRESENT, d(24))
        .run(),
    );
    assert_eq!(w.amount_of(BASIC), Some(rs(24_000)));
}

#[test]
fn a_rate_by_days_is_multiplied_by_the_days() {
    // provenance: derived — overtime 500 a day × 3 days = 1,500.
    let overtime = head(
        OVERTIME,
        PayHeadType::Earnings,
        Calculation::OnAttendance {
            attendance: PRESENT,
            period: CalcPeriod::Days,
            per_day: PerDayBasis::CalendarPeriod,
        },
    );
    let w = value(
        Case::new(vec![(overtime, Some(rs(500)))])
            .days(PRESENT, d(3))
            .run(),
    );
    assert_eq!(w.amount_of(OVERTIME), Some(rs(1_500)));
}

#[test]
fn no_attendance_entered_pays_nothing_on_attendance() {
    // provenance: derived — 30,000 × 0 ÷ 30 = 0; the flat rate still pays 1,600.
    let w = value(
        Case::new(vec![
            (
                on_attendance(BASIC, PRESENT, PerDayBasis::CalendarPeriod),
                Some(rs(30_000)),
            ),
            (
                head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
                Some(rs(1_600)),
            ),
        ])
        .run(),
    );
    assert_eq!(w.amount_of(BASIC), Some(Paise::ZERO));
    assert_eq!(w.net, rs(1_600));
}

#[test]
fn more_days_than_the_month_has_is_refused() {
    // provenance: derived — 31 days present in a 30-day month cannot be paid as a share.
    let o = Case::new(vec![(
        on_attendance(BASIC, PRESENT, PerDayBasis::CalendarPeriod),
        Some(rs(30_000)),
    )])
    .days(PRESENT, d(31))
    .run();
    assert!(o.is_unsupported());
}

#[test]
fn a_period_that_is_not_one_calendar_month_is_refused() {
    let mut case = Case::new(vec![(
        head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
        Some(rs(1_600)),
    )]);
    case.to = date!(2026 - 11 - 15);
    assert!(case.run().is_unsupported());
}

#[test]
fn an_employee_who_joins_after_the_month_is_refused() {
    let mut case = Case::new(vec![(
        head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
        Some(rs(1_600)),
    )]);
    case.employee.joined = date!(2026 - 12 - 01);
    assert!(case.run().is_unsupported());
}

#[test]
fn a_formula_naming_a_later_pay_head_is_refused() {
    // The bonus is listed before Basic, so Basic is not worked when the bonus needs it.
    let bonus = head(
        BONUS,
        PayHeadType::Earnings,
        Calculation::Computed {
            compute: basic_only(),
            revisions: percent_slab(date!(2026 - 04 - 01), pct(10, 0)),
        },
    );
    let o = Case::new(vec![
        (bonus, None),
        (
            head(BASIC, PayHeadType::Earnings, Calculation::FlatRate),
            Some(rs(30_000)),
        ),
    ])
    .run();
    assert!(o.is_unsupported());
}

#[test]
fn deductions_above_the_pay_are_refused() {
    let mut case = Case::new(vec![
        (
            head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
            Some(rs(1_600)),
        ),
        (
            head(CANTEEN, PayHeadType::Deductions, Calculation::UserDefined),
            None,
        ),
    ]);
    case.user_values.insert(CANTEEN, rs(2_000));
    assert!(case.run().is_unsupported());
}

#[test]
fn a_computed_head_on_current_earnings_uses_the_earnings_before_it() {
    // provenance: derived — earnings before the bonus: Basic 20,000 + Conveyance 1,600 = 21,600;
    // 10% = 2,160. A deduction on current earnings after the bonus works on 23,760: 1% = 237.60,
    // rounded to the rupee 238.
    let bonus = head(
        BONUS,
        PayHeadType::Earnings,
        Calculation::Computed {
            compute: ComputeOn::CurrentEarningsTotal,
            revisions: percent_slab(date!(2026 - 04 - 01), pct(10, 0)),
        },
    );
    let welfare = head(
        CANTEEN,
        PayHeadType::Deductions,
        Calculation::Computed {
            compute: ComputeOn::CurrentEarningsTotal,
            revisions: percent_slab(date!(2026 - 04 - 01), pct(1, 0)),
        },
    );
    let w = value(
        Case::new(vec![
            (
                head(BASIC, PayHeadType::Earnings, Calculation::FlatRate),
                Some(rs(20_000)),
            ),
            (
                head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
                Some(rs(1_600)),
            ),
            (bonus, None),
            (welfare, None),
        ])
        .run(),
    );
    assert_eq!(w.amount_of(BONUS), Some(rs(2_160)));
    assert_eq!(w.amount_of(CANTEEN), Some(rs(238)));
    assert_eq!(w.net, rs(23_522));
}
