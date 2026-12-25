//! A fictional company with payroll ledgers and masters, shared by the s26 payroll tests.

#![allow(
    dead_code,
    unreachable_pub,
    reason = "each test file uses part of the fixture"
)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::payroll::masters::{PayrollConfig, PayrollRegistrations};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    EmployeeGroup, EmployeeGroupId, EmployeeId, EsiDetails, Gender, IncomeType, PanEntry, PayHead,
    PayHeadType, PayrollUnit, PayrollUnitId, PerDayBasis, PfDetails, Rounding, RoundingMethod,
    SalaryDetails, SalaryLine, SalaryOwner, StatutoryType, TaxBasis, TaxRegime,
};
use ledgerly_api::payroll::vouchers::PayrollFill;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, DeductorIncomeTax, StatementContact};
use ledgerly_api::tds::rules::{DeductorOffice, DeductorStatus};
use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, GroupId, LedgerId, Outcome, Paise, Pan, Rate, SignedAmount,
    StateCode, VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Company, EntityKind, Features, Ledger, NegativeStockPolicy, ReservedGroup, TaxDetails,
    TaxLedgerKind,
};
use std::collections::BTreeMap;
use time::OffsetDateTime;
use time::macros::{date, datetime};

pub const BASIC: LedgerId = LedgerId(100);
pub const HRA: LedgerId = LedgerId(101);
pub const CONVEYANCE: LedgerId = LedgerId(102);
pub const PIECE: LedgerId = LedgerId(104);
pub const CANTEEN: LedgerId = LedgerId(110);
pub const PF_EE: LedgerId = LedgerId(120);
pub const ESI_EE: LedgerId = LedgerId(121);
pub const PT: LedgerId = LedgerId(122);
pub const TDS: LedgerId = LedgerId(123);
pub const EPF_ER: LedgerId = LedgerId(130);
pub const EPS_ER: LedgerId = LedgerId(131);
pub const EDLI_ER: LedgerId = LedgerId(132);
pub const ADMIN_ER: LedgerId = LedgerId(133);
pub const ESI_ER: LedgerId = LedgerId(134);
pub const SALARY_PAYABLE: LedgerId = LedgerId(140);
pub const PF_PAYABLE: LedgerId = LedgerId(141);
pub const ESI_PAYABLE: LedgerId = LedgerId(142);
pub const BANK: LedgerId = LedgerId(150);

pub const FACTORY: EmployeeGroupId = EmployeeGroupId(1);
pub const OFFICE: EmployeeGroupId = EmployeeGroupId(2);
pub const PRESENT: AttendanceTypeId = AttendanceTypeId(1);
pub const ABSENT: AttendanceTypeId = AttendanceTypeId(2);
pub const PIECES: AttendanceTypeId = AttendanceTypeId(3);
pub const PCS: PayrollUnitId = PayrollUnitId(1);
pub const RAVI: EmployeeId = EmployeeId(1);
pub const MEERA: EmployeeId = EmployeeId(2);
pub const ARJUN: EmployeeId = EmployeeId(3);

/// A simple unit of work.
pub fn simple_unit(id: PayrollUnitId, symbol: &str, formal_name: &str) -> PayrollUnit {
    PayrollUnit {
        id,
        symbol: symbol.to_owned(),
        formal_name: formal_name.to_owned(),
        decimal_places: 0,
        compound: None,
    }
}

pub fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

/// Paid from the bank ledger `ledger` by NEFT, no reference typed (round s32: a payment draft
/// from a bank ledger takes its transaction type).
pub fn by_neft(ledger: LedgerId) -> ledgerly_api::PaidFrom {
    ledgerly_api::PaidFrom::bank(
        ledger,
        ledgerly_api::PaymentInstrument {
            kind: ledgerly_model::InstrumentKind::Neft,
            number: None,
            date: None,
        },
    )
}

pub fn group_id(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group_id(group)),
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

fn duty(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    let mut l = ledger(id, name, ReservedGroup::DutiesAndTaxes);
    l.tax = Some(TaxDetails {
        kind,
        rate_percent: None,
    });
    l
}

pub fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Fabricators".to_owned(),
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

/// A company file with the payroll ledgers and no payroll masters.
pub fn bare_file() -> (tempfile::TempDir, Api) {
    bare_file_with(&company())
}

/// As [`bare_file`], for `company`.
pub fn bare_file_with(company: &Company) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, company, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    for l in [
        ledger(BASIC, "Basic Pay", ReservedGroup::IndirectExpenses),
        ledger(HRA, "House Rent Allowance", ReservedGroup::IndirectExpenses),
        ledger(CONVEYANCE, "Conveyance", ReservedGroup::IndirectExpenses),
        ledger(PIECE, "Piece Rate Wages", ReservedGroup::IndirectExpenses),
        ledger(
            CANTEEN,
            "Canteen Recovery",
            ReservedGroup::CurrentLiabilities,
        ),
        ledger(
            PF_EE,
            "Employee PF @ 12%",
            ReservedGroup::CurrentLiabilities,
        ),
        ledger(
            ESI_EE,
            "Employee ESI @ 0.75%",
            ReservedGroup::CurrentLiabilities,
        ),
        duty(PT, "Professional Tax", TaxLedgerKind::Other),
        duty(TDS, "TDS on Salary", TaxLedgerKind::Tds),
        ledger(EPF_ER, "Employer EPF", ReservedGroup::IndirectExpenses),
        ledger(
            EPS_ER,
            "Employer EPS @ 8.33%",
            ReservedGroup::IndirectExpenses,
        ),
        ledger(
            EDLI_ER,
            "EDLI Contribution",
            ReservedGroup::IndirectExpenses,
        ),
        ledger(
            ADMIN_ER,
            "PF Admin Charges",
            ReservedGroup::IndirectExpenses,
        ),
        ledger(
            ESI_ER,
            "Employer ESI @ 3.25%",
            ReservedGroup::IndirectExpenses,
        ),
        ledger(
            SALARY_PAYABLE,
            "Salary Payable",
            ReservedGroup::CurrentLiabilities,
        ),
        ledger(PF_PAYABLE, "PF Payable", ReservedGroup::CurrentLiabilities),
        ledger(
            ESI_PAYABLE,
            "ESI Payable",
            ReservedGroup::CurrentLiabilities,
        ),
        ledger(BANK, "State Bank", ReservedGroup::BankAccounts),
    ] {
        let r = api.execute(Command::CreateLedger(l));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    }
    (dir, api)
}

pub fn rupee() -> Rounding {
    Rounding {
        method: RoundingMethod::Normal,
        limit: rs(1),
    }
}

pub fn head(ledger: LedgerId, kind: PayHeadType, calculation: Calculation) -> PayHead {
    PayHead {
        ledger,
        kind,
        income: IncomeType::Fixed,
        affects_net: kind.net_effect().is_some(),
        gratuity: false,
        statutory: None,
        calculation,
        rounding: rupee(),
        taxable: kind.is_earning(),
        nps_salary: false,
        tax_basis: TaxBasis::default(),
        tax_component: ledgerly_api::payroll::rules::masters::TaxComponent::default(),
        payslip_name: String::new(),
        registration: String::new(),
    }
}

pub fn statutory(
    ledger: LedgerId,
    kind: PayHeadType,
    ty: StatutoryType,
    compute: ComputeOn,
) -> PayHead {
    let mut h = head(ledger, kind, Calculation::Statutory { compute });
    h.statutory = Some(ty);
    h
}

pub fn basic_only() -> ComputeOn {
    ComputeOn::Formula {
        add: vec![BASIC],
        subtract: Vec::new(),
    }
}

pub fn employee(id: EmployeeId, name: &str, group: EmployeeGroupId) -> Employee {
    Employee {
        id,
        name: name.to_owned(),
        group: Some(group),
        joined: date!(2026 - 04 - 01),
        number: format!("E{:03}", id.0),
        designation: "Fitter".to_owned(),
        location: "Pune".to_owned(),
        gender: Some(Gender::Male),
        date_of_birth: Some(date!(1990 - 06 - 15)),
        blood_group: String::new(),
        address: String::new(),
        bank: None,
        pan: PanEntry::Pan("ABCPK1234F".to_owned()),
        aadhaar: String::new(),
        pf: PfDetails {
            uan: "100200300400".to_owned(),
            pf_number: format!("MH/PUN/0012345/000/{:07}", id.0),
            eps_member: true,
            eps_number: String::new(),
            joined: Some(date!(2026 - 04 - 01)),
            relieved: None,
            eps_joined: None,
            outside_eps_confirmed: false,
        },
        esi: EsiDetails::default(),
        pran: String::new(),
        pt_state: StateCode::new(27).ok(),
        tax_regime: TaxRegime::Section202,
        resident: true,
        previous_employment: Vec::new(),
        tax_claims: ledgerly_api::payroll::rules::tax_claims::TaxClaims::default(),
        resigned: None,
        leaving_reason: String::new(),
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "takes the outcome straight from the call"
)]
pub fn ok(o: Outcome<()>) {
    assert_eq!(o, Outcome::Value(()));
}

pub fn twelve() -> Rate {
    Rate(Decimal::from(12_u8))
}

/// The bare file with payroll settings, two groups, three attendance types, the pay heads,
/// three employees and their salary details from 1-4-2026.
pub fn payroll_file() -> (tempfile::TempDir, Api) {
    payroll_file_with(&company())
}

/// As [`payroll_file`], for `company`.
pub fn payroll_file_with(company: &Company) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = bare_file_with(company);
    ok(api
        .set_payroll_config(&PayrollConfig {
            pf_rate: twelve(),
            pf_establishment: "MHPUN0012345000".to_owned(),
            esi_employer_code: "31000123450001001".to_owned(),
            pt_registration: "27123456789P".to_owned(),
            registrations: PayrollRegistrations::default(),
        })
        .unwrap());
    for (id, name) in [(FACTORY, "Factory"), (OFFICE, "Office")] {
        ok(api
            .put_employee_group(&EmployeeGroup {
                id,
                name: name.to_owned(),
                under: None,
            })
            .unwrap());
    }
    // The help (create-payroll-units-tally) says to create the units before the production types.
    ok(api
        .put_payroll_unit(&simple_unit(PCS, "Pcs", "Pieces"))
        .unwrap());
    for (id, name, kind, unit) in [
        (PRESENT, "Present", AttendanceKind::AttendanceWithPay, ""),
        (ABSENT, "Absent", AttendanceKind::LeaveWithoutPay, ""),
        (PIECES, "Pieces", AttendanceKind::Production, "Pcs"),
    ] {
        ok(api
            .put_attendance_type(&AttendanceType {
                id,
                name: name.to_owned(),
                under: None,
                kind,
                unit: unit.to_owned(),
            })
            .unwrap());
    }
    for h in [
        head(
            BASIC,
            PayHeadType::Earnings,
            Calculation::OnAttendance {
                attendance: PRESENT,
                period: CalcPeriod::Months,
                per_day: PerDayBasis::CalendarPeriod,
            },
        ),
        head(HRA, PayHeadType::Earnings, Calculation::FlatRate),
        head(CONVEYANCE, PayHeadType::Earnings, Calculation::FlatRate),
        head(
            PIECE,
            PayHeadType::Earnings,
            Calculation::OnProduction { production: PIECES },
        ),
        head(CANTEEN, PayHeadType::Deductions, Calculation::UserDefined),
    ] {
        ok(api.put_pay_head(&h).unwrap());
    }
    (dir, api)
}

pub fn salary(owner: SalaryOwner, from: Date, lines: &[(LedgerId, Option<i64>)]) -> SalaryDetails {
    SalaryDetails {
        owner,
        from,
        lines: lines
            .iter()
            .map(|(pay_head, rate)| SalaryLine {
                pay_head: *pay_head,
                rate: rate.map(rs),
            })
            .collect(),
    }
}

pub fn full_company() -> Company {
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

pub fn tds_details() -> DeductorDetails {
    DeductorDetails {
        tan: "PNEF12345C".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Asha Kulkarni".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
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

/// Form 138: Meera (Office): HRA 1,56,250 and income tax. Ravi (Factory): HRA 20,000 and income tax.
/// TDS is enabled with the deductor details; the salary tax ledger has no TDS role.
pub fn form_138_books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = payroll_file_with(&full_company());
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&tds_details()))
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
    for (group, hra) in [(OFFICE, 156_250), (FACTORY, 20_000)] {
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
pub fn salary_month(api: &mut Api, year: i32, month: u8, on: Date, id: u64) {
    let m = time::Month::try_from(month).unwrap();
    let from = Date::from_calendar_date(year, m, 1).unwrap();
    let to = Date::from_calendar_date(year, m, time::util::days_in_month(m, year)).unwrap();
    let Ok(Outcome::Value(draft)) = api.payroll_draft(&PayrollFill {
        process: Process::Salary,
        from,
        to,
        group: None,
        ledger: SALARY_PAYABLE,
        date: on,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }) else {
        panic!("the salary of {year}-{month} could not be worked");
    };
    let r = api.execute(Command::PostVoucher(draft.voucher));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}
