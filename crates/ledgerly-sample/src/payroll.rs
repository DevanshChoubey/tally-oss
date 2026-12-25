//! A fourth small fictional company: Krishna Valley Pump Assembly, Satara, which runs payroll.
//! It is the company of the mock's `payroll.*` states (`design/mock-v2/index.html`, `PAYCO`).
//!
//! One unit of work, Pcs (Pieces, no decimal places). Two employee groups: the Factory (Ravi
//! Patil and Arjun Rao, Basic on attendance, HRA, PF, ESI and Maharashtra professional tax) and
//! the Office (Meera Shah, a flat salary with income tax). The Factory's salary is posted for October and November 2026, with November's PF and
//! ESI contributions. The Office's salary is posted from April to October, which leaves its
//! November salary to process. Every payroll voucher is drafted by [`Api::payroll_draft`] and
//! posted through the API, so every figure on screen is the engine's. PANs use the fake pattern
//! `ZZZZZ####Z`.

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_api::payroll::form138::SalaryChallanDetails;
use ledgerly_api::payroll::masters::{PayrollConfig, PayrollRegistrations};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{
    AttendanceKind, AttendanceType, AttendanceTypeId, CalcPeriod, Calculation, ComputeOn, Employee,
    EmployeeGroup, EmployeeGroupId, EmployeeId, EsiDetails, Gender, IncomeType, PanEntry, PayHead,
    PayHeadType, PayrollUnit, PayrollUnitId, PerDayBasis, PfDetails, Rounding, RoundingMethod,
    SalaryDetails, SalaryLine, SalaryOwner, StatutoryType, TaxBasis, TaxRegime,
};
use ledgerly_api::payroll::vouchers::{AttendanceEntry, AttendanceVoucher, PayrollFill};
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
use time::Month;
use time::macros::date;

use crate::SampleError;

/// The name of the payroll sample company.
pub const NAME: &str = "Krishna Valley Pump Assembly";

/// Basic pay, on attendance (Factory).
pub const BASIC: LedgerId = LedgerId(10);
/// House rent allowance, flat (Factory).
pub const HRA: LedgerId = LedgerId(11);
/// Staff salary, flat (Office).
pub const STAFF_SALARY: LedgerId = LedgerId(12);
/// The employee's PF.
pub const PF_EE: LedgerId = LedgerId(20);
/// The employee's ESI.
pub const ESI_EE: LedgerId = LedgerId(21);
/// Professional tax.
pub const PT: LedgerId = LedgerId(22);
/// Income tax on salary.
pub const TDS: LedgerId = LedgerId(23);
/// The employer's EPF.
pub const EPF_ER: LedgerId = LedgerId(30);
/// The employer's EPS.
pub const EPS_ER: LedgerId = LedgerId(31);
/// EDLI.
pub const EDLI_ER: LedgerId = LedgerId(32);
/// PF admin charges.
pub const ADMIN_ER: LedgerId = LedgerId(33);
/// The employer's ESI.
pub const ESI_ER: LedgerId = LedgerId(34);
/// Salary payable.
pub const SALARY_PAYABLE: LedgerId = LedgerId(40);
/// PF payable.
pub const PF_PAYABLE: LedgerId = LedgerId(41);
/// ESI payable.
pub const ESI_PAYABLE: LedgerId = LedgerId(42);
/// The bank.
pub const BANK: LedgerId = LedgerId(50);

/// The Factory group.
pub const FACTORY: EmployeeGroupId = EmployeeGroupId(1);
/// The Office group.
pub const OFFICE: EmployeeGroupId = EmployeeGroupId(2);
/// Attendance: present.
pub const PRESENT: AttendanceTypeId = AttendanceTypeId(1);
/// Leave without pay: absent.
pub const ABSENT: AttendanceTypeId = AttendanceTypeId(2);
/// The unit of work Pcs (Pieces), for production counted in pieces.
pub const PIECES_UNIT: PayrollUnitId = PayrollUnitId(1);
/// Ravi Patil, Factory.
pub const RAVI: EmployeeId = EmployeeId(1);
/// Arjun Rao, Factory.
pub const ARJUN: EmployeeId = EmployeeId(2);
/// Meera Shah, Office.
pub const MEERA: EmployeeId = EmployeeId(3);

fn value(field: &str, reason: &str) -> SampleError {
    SampleError::Value {
        field: field.to_owned(),
        reason: reason.to_owned(),
    }
}

fn api_step(what: &str) -> impl FnOnce(ledgerly_api::ApiError) -> SampleError + '_ {
    move |e| SampleError::Api {
        what: what.to_owned(),
        source: Box::new(e),
    }
}

fn accept<T>(what: &str, outcome: Outcome<T>) -> Result<T, SampleError> {
    match outcome {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => Err(SampleError::Unsupported {
            what: format!("{what}: {}", u.what),
            reason: u.reason,
        }),
    }
}

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn maharashtra() -> Result<StateCode, SampleError> {
    StateCode::new(27).map_err(|e| value("state", &e.to_string()))
}

fn group_id(group: ReservedGroup) -> Result<GroupId, SampleError> {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .map(|g| g.id)
        .ok_or_else(|| value("group", "a reserved group is missing from the seed groups"))
}

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Result<Ledger, SampleError> {
    Ok(Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group_id(group)?),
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
    })
}

fn duty(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Result<Ledger, SampleError> {
    let mut l = ledger(id, name, ReservedGroup::DutiesAndTaxes)?;
    l.tax = Some(TaxDetails {
        kind,
        rate_percent: None,
    });
    Ok(l)
}

fn company() -> Result<Company, SampleError> {
    let state = maharashtra()?;
    Ok(Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: NAME.to_owned(),
        mailing_name: None,
        address: Address {
            lines: vec!["MIDC Satara".to_owned()],
            pincode: None,
            state: Some(state),
            country: String::new(),
        },
        state,
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    })
}

fn ledgers(api: &mut Api) -> Result<(), SampleError> {
    use ReservedGroup::{BankAccounts, CurrentLiabilities, IndirectExpenses};
    for l in [
        ledger(BASIC, "Basic Pay", IndirectExpenses)?,
        ledger(HRA, "House Rent Allowance", IndirectExpenses)?,
        ledger(STAFF_SALARY, "Staff Salary", IndirectExpenses)?,
        ledger(PF_EE, "Employee PF @ 12%", CurrentLiabilities)?,
        ledger(ESI_EE, "Employee ESI @ 0.75%", CurrentLiabilities)?,
        duty(PT, "Professional Tax", TaxLedgerKind::Other)?,
        duty(TDS, "TDS on Salary", TaxLedgerKind::Tds)?,
        ledger(EPF_ER, "Employer EPF", IndirectExpenses)?,
        ledger(EPS_ER, "Employer EPS @ 8.33%", IndirectExpenses)?,
        ledger(EDLI_ER, "EDLI Contribution", IndirectExpenses)?,
        ledger(ADMIN_ER, "PF Admin Charges", IndirectExpenses)?,
        ledger(ESI_ER, "Employer ESI @ 3.25%", IndirectExpenses)?,
        ledger(SALARY_PAYABLE, "Salary Payable", CurrentLiabilities)?,
        ledger(PF_PAYABLE, "PF Payable", CurrentLiabilities)?,
        ledger(ESI_PAYABLE, "ESI Payable", CurrentLiabilities)?,
        ledger(BANK, "Krishna Sahakari Bank A/c", BankAccounts)?,
    ] {
        let what = format!("ledger {}", l.name);
        accept(
            &what,
            api.execute(Command::CreateLedger(l))
                .map_err(api_step(&what))?,
        )?;
    }
    Ok(())
}

fn config() -> PayrollConfig {
    PayrollConfig {
        pf_rate: Rate(Decimal::from(12_u8)),
        pf_establishment: "MHSTA0045678000".to_owned(),
        esi_employer_code: "31000456780001001".to_owned(),
        pt_registration: "27987654321P".to_owned(),
        registrations: PayrollRegistrations::default(),
    }
}

fn rupee() -> Rounding {
    Rounding {
        method: RoundingMethod::Normal,
        limit: rs(1),
    }
}

fn head(ledger: LedgerId, kind: PayHeadType, calculation: Calculation) -> PayHead {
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

fn statutory(
    ledger: LedgerId,
    kind: PayHeadType,
    ty: StatutoryType,
    compute: ComputeOn,
) -> PayHead {
    let mut h = head(ledger, kind, Calculation::Statutory { compute });
    h.statutory = Some(ty);
    h
}

fn pay_heads() -> Vec<PayHead> {
    let ee = PayHeadType::EmployeeStatutoryDeductions;
    let er = PayHeadType::EmployerStatutoryContributions;
    let gross = ComputeOn::CurrentEarningsTotal;
    let mut tds = head(TDS, ee, Calculation::IncomeTaxSlab);
    tds.statutory = Some(StatutoryType::IncomeTax);
    tds.rounding = Rounding {
        method: RoundingMethod::Upward,
        limit: rs(1),
    };
    vec![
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
        head(STAFF_SALARY, PayHeadType::Earnings, Calculation::FlatRate),
        statutory(
            PF_EE,
            ee,
            StatutoryType::PfAccount,
            ComputeOn::Formula {
                add: vec![BASIC],
                subtract: Vec::new(),
            },
        ),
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
    ]
}

fn employee(
    id: EmployeeId,
    name: &str,
    group: EmployeeGroupId,
    designation: &str,
    pan: &str,
) -> Result<Employee, SampleError> {
    let factory = group == FACTORY;
    Ok(Employee {
        id,
        name: name.to_owned(),
        group: Some(group),
        joined: date!(2026 - 04 - 01),
        number: format!("E{:03}", id.0),
        designation: designation.to_owned(),
        location: "Satara".to_owned(),
        gender: Some(if id == MEERA {
            Gender::Female
        } else {
            Gender::Male
        }),
        date_of_birth: Some(if factory {
            date!(1991 - 03 - 12)
        } else {
            date!(1984 - 08 - 23)
        }),
        blood_group: String::new(),
        address: String::new(),
        bank: None,
        pan: PanEntry::Pan(pan.to_owned()),
        aadhaar: String::new(),
        pf: PfDetails {
            uan: if factory {
                format!("10045678000{}", id.0)
            } else {
                String::new()
            },
            pf_number: if factory {
                format!("MH/STA/0045678/000/{:07}", id.0)
            } else {
                String::new()
            },
            eps_member: factory,
            eps_number: String::new(),
            joined: factory.then_some(date!(2026 - 04 - 01)),
            relieved: None,
            eps_joined: None,
            outside_eps_confirmed: false,
        },
        esi: EsiDetails {
            esi_number: if factory {
                format!("31004567{:02}", id.0)
            } else {
                String::new()
            },
            ..EsiDetails::default()
        },
        pran: String::new(),
        pt_state: Some(maharashtra()?),
        tax_regime: TaxRegime::Section202,
        resident: true,
        previous_employment: Vec::new(),
        tax_claims: ledgerly_api::payroll::rules::tax_claims::TaxClaims::default(),
        resigned: None,
        leaving_reason: String::new(),
    })
}

fn salary(owner: SalaryOwner, lines: &[(LedgerId, Option<i64>)]) -> SalaryDetails {
    SalaryDetails {
        owner,
        from: date!(2026 - 04 - 01),
        lines: lines
            .iter()
            .map(|(pay_head, rate)| SalaryLine {
                pay_head: *pay_head,
                rate: rate.map(rs),
            })
            .collect(),
    }
}

fn masters(api: &mut Api) -> Result<(), SampleError> {
    let ok = |what: &str,
              r: Result<Outcome<()>, ledgerly_api::ApiError>|
     -> Result<(), SampleError> { accept(what, r.map_err(api_step(what))?) };
    ok("payroll settings", api.set_payroll_config(&config()))?;
    for (id, name) in [(FACTORY, "Factory"), (OFFICE, "Office")] {
        ok(
            "employee group",
            api.put_employee_group(&EmployeeGroup {
                id,
                name: name.to_owned(),
                under: None,
            }),
        )?;
    }
    // Units of work come before the types (help.tallysolutions.com/create-payroll-units-tally/).
    ok(
        "unit of work",
        api.put_payroll_unit(&PayrollUnit {
            id: PIECES_UNIT,
            symbol: "Pcs".to_owned(),
            formal_name: "Pieces".to_owned(),
            decimal_places: 0,
            compound: None,
        }),
    )?;
    for (id, name, kind) in [
        (PRESENT, "Present", AttendanceKind::AttendanceWithPay),
        (ABSENT, "Absent", AttendanceKind::LeaveWithoutPay),
    ] {
        ok(
            "attendance type",
            api.put_attendance_type(&AttendanceType {
                id,
                name: name.to_owned(),
                under: None,
                kind,
                unit: String::new(),
            }),
        )?;
    }
    for h in pay_heads() {
        ok("pay head", api.put_pay_head(&h))?;
    }
    for e in [
        employee(RAVI, "Ravi Patil", FACTORY, "Fitter", "ZZZZZ0101Z")?,
        employee(ARJUN, "Arjun Rao", FACTORY, "Welder", "ZZZZZ0102Z")?,
        employee(
            MEERA,
            "Meera Shah",
            OFFICE,
            "Accounts Manager",
            "ZZZZZ0103Z",
        )?,
    ] {
        ok("employee", api.put_employee(&e))?;
    }
    ok(
        "factory salary details",
        api.put_salary_details(&salary(
            SalaryOwner::Group(FACTORY),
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
        )),
    )?;
    ok(
        "office salary details",
        api.put_salary_details(&salary(
            SalaryOwner::Group(OFFICE),
            &[(STAFF_SALARY, Some(156_250)), (TDS, None)],
        )),
    )
}

fn month(m: Month) -> Result<(Date, Date), SampleError> {
    let from = Date::from_calendar_date(2026, m, 1).map_err(|e| value("month", &e.to_string()))?;
    let to = Date::from_calendar_date(2026, m, m.length(2026))
        .map_err(|e| value("month", &e.to_string()))?;
    Ok((from, to))
}

fn attendance(
    api: &mut Api,
    number: u64,
    date: Date,
    entries: &[(EmployeeId, AttendanceTypeId, i64)],
) -> Result<(), SampleError> {
    let what = "attendance voucher";
    accept(
        what,
        api.put_attendance_voucher(&AttendanceVoucher {
            number,
            date,
            narration: String::new(),
            entries: entries
                .iter()
                .map(|(employee, attendance_type, days)| AttendanceEntry {
                    employee: *employee,
                    attendance_type: *attendance_type,
                    value: Decimal::from(*days),
                })
                .collect(),
        })
        .map_err(api_step(what))?,
    )
}

/// The fill for a process, a month and a group, as the payroll voucher's auto-fill takes it.
#[must_use]
pub fn fill(
    process: Process,
    (from, to): (Date, Date),
    group: Option<EmployeeGroupId>,
    id: u64,
) -> PayrollFill {
    let ledger = match process {
        Process::Salary => SALARY_PAYABLE,
        Process::PfContribution => PF_PAYABLE,
        Process::EsiContribution | Process::NpsContribution => ESI_PAYABLE,
    };
    PayrollFill {
        process,
        from,
        to,
        group,
        ledger,
        date: to,
        id: VoucherId(id),
        user_values: BTreeMap::new(),
    }
}

fn post(api: &mut Api, f: &PayrollFill) -> Result<(), SampleError> {
    let what = format!("payroll voucher {}", f.id.0);
    let draft = accept(&what, api.payroll_draft(f).map_err(api_step(&what))?)?;
    accept(
        &what,
        api.execute(Command::PostVoucher(draft.voucher))
            .map_err(api_step(&what))?,
    )?;
    Ok(())
}

/// The month of the Office salary left to process in the sample: November 2026.
pub const OPEN_MONTH: (Date, Date) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));

/// Builds Krishna Valley Pump Assembly in a new file at `path`, with the payroll masters, the
/// attendance for October and November, and the payroll vouchers. The file must not exist.
///
/// # Errors
/// [`SampleError`] when the API or the engine refuses a step.
pub fn create_payroll(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    create_payroll_as(path, clock, &company()?)
}

fn create_payroll_as(path: &Path, clock: Clock, company: &Company) -> Result<Api, SampleError> {
    let mut api = create_payroll_masters_as(path, clock, company)?;
    masters(&mut api)?;
    let (oct, nov) = (month(Month::October)?, month(Month::November)?);
    attendance(
        &mut api,
        1,
        oct.1,
        &[(RAVI, PRESENT, 31), (ARJUN, PRESENT, 31)],
    )?;
    attendance(
        &mut api,
        2,
        nov.1,
        &[
            (RAVI, PRESENT, 30),
            (ARJUN, PRESENT, 27),
            (ARJUN, ABSENT, 3),
        ],
    )?;
    let mut id = 1;
    for m in [
        Month::April,
        Month::May,
        Month::June,
        Month::July,
        Month::August,
        Month::September,
        Month::October,
    ] {
        post(
            &mut api,
            &fill(Process::Salary, month(m)?, Some(OFFICE), id),
        )?;
        id += 1;
    }
    for (process, m, group) in [
        (Process::Salary, oct, Some(FACTORY)),
        (Process::Salary, nov, Some(FACTORY)),
        (Process::PfContribution, nov, None),
        (Process::EsiContribution, nov, Some(FACTORY)),
    ] {
        post(&mut api, &fill(process, m, group, id))?;
        id += 1;
    }
    Ok(api)
}

/// Builds the same company with its ledgers only and no payroll settings: the mock's
/// `payroll.not-set`.
///
/// # Errors
/// As [`create_payroll`].
pub fn create_payroll_masters(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    create_payroll_masters_as(path, clock, &company()?)
}

fn create_payroll_masters_as(
    path: &Path,
    clock: Clock,
    company: &Company,
) -> Result<Api, SampleError> {
    let mut api = accept(
        "company",
        Api::create_company(path, company, clock).map_err(api_step("company"))?,
    )?;
    ledgers(&mut api)?;
    Ok(api)
}

/// The company's TAN in [`create_payroll_filed`] (fictional).
pub const TAN: &str = "PNEK07788D";

/// The BSR code of the salary challans in [`create_payroll_filed`] (fictional).
pub const SALARY_BSR: &str = "0004329";

/// The salary tax payments of [`create_payroll_filed`], one per month of April to September
/// 2026: the month paid for, the payment and challan date (the 7th of the next month, Rules
/// 2026 r.218), the payment's voucher id and the challan serial number (fictional).
pub const SALARY_CHALLANS: [(Month, Date, u64, &str); 6] = [
    (Month::April, date!(2026 - 05 - 07), 12, "00101"),
    (Month::May, date!(2026 - 06 - 07), 13, "00102"),
    (Month::June, date!(2026 - 07 - 07), 14, "00103"),
    (Month::July, date!(2026 - 08 - 07), 15, "00104"),
    (Month::August, date!(2026 - 09 - 07), 16, "00105"),
    (Month::September, date!(2026 - 10 - 07), 17, "00106"),
];

fn deductor() -> Result<DeductorDetails, SampleError> {
    Ok(DeductorDetails {
        tan: TAN.to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Sunil Jadhav".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        seller_years: BTreeMap::new(),
        statement: Box::new(StatementContact {
            branch: String::new(),
            email: "accounts@krishnavalley.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2162240000".to_owned(),
            responsible_pan: "ZZZZZ0202Z".to_owned(),
            responsible_address: vec!["MIDC Satara".to_owned()],
            responsible_state: Some(maharashtra()?),
            responsible_pin: "415004".to_owned(),
            responsible_email: "sunil@krishnavalley.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000002".to_owned(),
        }),
        income_tax: DeductorIncomeTax::default(),
    })
}

/// Builds the payroll sample of [`create_payroll`] with what the Form 138 (24Q) file needs: the
/// company's PAN and PIN code, TDS enabled with the deductor details, and Meera Shah's salary
/// tax of April to September paid by a salary challan a month ([`SALARY_CHALLANS`], each with
/// its counterfoil). October's tax is left unpaid: the mock's `payroll.salary-tax-pay`.
///
/// # Errors
/// As [`create_payroll`].
pub fn create_payroll_filed(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut company = company()?;
    company.pan = Some(Pan::parse("ZZZZZ0201Z").map_err(|e| value("pan", &e.to_string()))?);
    company.address.pincode = Some("415004".to_owned());
    let mut api = create_payroll_as(path, clock, &company)?;
    accept(
        "deductor details",
        api.set_deductor_details(TaxKind::Tds, Some(&deductor()?))
            .map_err(api_step("deductor details"))?,
    )?;
    for (m, on, id, challan) in SALARY_CHALLANS {
        let (from, to) = month(m)?;
        let what = format!("salary tax payment {id}");
        let draft = accept(
            &what,
            api.salary_tax_payment_draft(
                from,
                to,
                &crate::load::paid_by_transfer(BANK),
                on,
                VoucherId(id),
            )
            .map_err(api_step(&what))?,
        )?;
        accept(
            &what,
            api.execute(Command::PostVoucher(draft))
                .map_err(api_step(&what))?,
        )?;
        accept(
            &what,
            api.set_salary_challan(
                VoucherId(id),
                &SalaryChallanDetails {
                    bsr_code: SALARY_BSR.to_owned(),
                    challan_number: challan.to_owned(),
                    challan_date: on,
                    interest: Paise::ZERO,
                    fee: Paise::ZERO,
                },
            )
            .map_err(api_step(&what))?,
        )?;
    }
    Ok(api)
}
