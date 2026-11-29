//! A third small fictional company: Indrayani Steel Fabricators, a Pune company that deducts TDS
//! on contract work and professional fees. It is the company of the mock's `tds.*` states
//! (`design/mock-v2/index.html`, `TDSCO`).
//!
//! Its tax year 2026-27 holds four journal vouchers and one statutory payment. Every voucher is
//! worked out by [`Api::apply_tds`] and posted through the API, so every figure on screen is the
//! engine's. The PAN uses the fake pattern `ZZZZZ####Z`.

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, TdsLedgerRole};
use ledgerly_api::tds::rules::{DeducteeType, DeductorOffice, DeductorStatus, TdsNature};
use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, Pan, SignedAmount, StateCode,
    VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup, TaxDetails, TaxLedgerKind,
    Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::{Month, macros::date};

use crate::SampleError;

/// The name of the TDS sample company.
pub const NAME: &str = "Indrayani Steel Fabricators";

/// Its fictional TAN.
pub const TAN: &str = "PNEI04521K";

/// The contractor, a firm with a PAN.
pub const CONTRACTOR: LedgerId = LedgerId(10);
/// The consultant, a firm with no PAN.
pub const CONSULTANT: LedgerId = LedgerId(11);
/// The expense ledger for contract work.
pub const CONTRACT_CHARGES: LedgerId = LedgerId(20);
/// The expense ledger for professional fees.
pub const PROFESSIONAL_FEES: LedgerId = LedgerId(21);
/// The TDS duty ledger for contract work.
pub const TDS_ON_CONTRACTS: LedgerId = LedgerId(30);
/// The TDS duty ledger for any nature.
pub const TDS_PAYABLE: LedgerId = LedgerId(31);
/// The bank.
pub const BANK: LedgerId = LedgerId(40);

/// The journal vouchers: day, month, expense ledger, party, rupees and narration.
const JOURNALS: [(u8, Month, LedgerId, LedgerId, i64, &str); 4] = [
    (
        12,
        Month::August,
        CONTRACT_CHARGES,
        CONTRACTOR,
        45_000,
        "Fabrication shed civil work",
    ),
    (
        18,
        Month::September,
        PROFESSIONAL_FEES,
        CONSULTANT,
        60_000,
        "Structural design, September",
    ),
    (
        9,
        Month::October,
        CONTRACT_CHARGES,
        CONTRACTOR,
        25_000,
        "Yard paving",
    ),
    (
        4,
        Month::November,
        CONTRACT_CHARGES,
        CONTRACTOR,
        40_000,
        "Crane bay foundation",
    ),
];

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

fn voucher_type(base: BaseVoucherKind) -> Result<VoucherType, SampleError> {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .ok_or_else(|| value("voucher type", "a base voucher type is missing"))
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
    })
}

fn party(id: LedgerId, name: &str, pan: Option<&str>) -> Result<Ledger, SampleError> {
    let mut l = ledger(id, name, ReservedGroup::SundryCreditors)?;
    let pan = match pan {
        Some(p) => Some(Pan::parse(p).map_err(|e| value("pan", &e.to_string()))?),
        None => None,
    };
    l.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan,
        state: Some(maharashtra()?),
        address: Address::default(),
        price_level: None,
    });
    Ok(l)
}

fn duty(id: LedgerId, name: &str) -> Result<Ledger, SampleError> {
    let mut l = ledger(id, name, ReservedGroup::DutiesAndTaxes)?;
    l.tax = Some(TaxDetails {
        kind: TaxLedgerKind::Tds,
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
            lines: vec!["Chakan, Pune".to_owned()],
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
    })
}

/// The company as a deductor: the mock's `tds.details`.
fn deductor() -> DeductorDetails {
    DeductorDetails {
        tan: TAN.to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Meera Patwardhan".to_owned(),
        responsible_designation: "Director".to_owned(),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new(),
        cost: Vec::new(),
        bank: None,
    }
}

fn journal(
    id: u64,
    (day, month, expense, party, rupees, narration): (u8, Month, LedgerId, LedgerId, i64, &str),
) -> Result<Voucher, SampleError> {
    let on =
        Date::from_calendar_date(2026, month, day).map_err(|e| value("date", &e.to_string()))?;
    let amount = Paise::new(rupees * 100);
    Ok(Voucher {
        id: VoucherId(id),
        type_id: voucher_type(BaseVoucherKind::Journal)?.id,
        number: None,
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: narration.to_owned(),
        ledger_lines: vec![
            line(expense, SignedAmount::dr(amount)),
            line(party, SignedAmount::cr(amount)),
        ],
        inventory_lines: Vec::new(),
        gst: None,
        tally: None,
        extra: BTreeMap::new(),
        price_level: None,
        forex: Vec::new(),
        additional_costs: Vec::new(),
    })
}

/// Journal and payment numbers read `JV/0001` and `PY/0001`, as in the mock.
fn number_types(api: &mut Api) -> Result<(), SampleError> {
    for (base, prefix) in [
        (BaseVoucherKind::Journal, "JV/"),
        (BaseVoucherKind::Payment, "PY/"),
    ] {
        let mut vt = voucher_type(base)?;
        prefix.clone_into(&mut vt.numbering.prefix);
        vt.numbering.width = 4;
        let what = format!("voucher type {}", vt.name);
        accept(
            &what,
            api.execute(Command::AlterVoucherType(vt))
                .map_err(api_step(&what))?,
        )?;
    }
    Ok(())
}

fn masters(api: &mut Api) -> Result<(), SampleError> {
    for l in [
        party(CONTRACTOR, "Deccan Civil Contractors", Some("ZZZZZ0011Z"))?,
        party(CONSULTANT, "Sahil Joshi & Associates", None)?,
        ledger(
            CONTRACT_CHARGES,
            "Contract charges",
            ReservedGroup::IndirectExpenses,
        )?,
        ledger(
            PROFESSIONAL_FEES,
            "Professional fees",
            ReservedGroup::IndirectExpenses,
        )?,
        duty(TDS_ON_CONTRACTS, "TDS on contracts")?,
        duty(TDS_PAYABLE, "TDS payable")?,
        ledger(BANK, "Bhima Co-op Bank A/c", ReservedGroup::BankAccounts)?,
    ] {
        let what = format!("ledger {}", l.name);
        accept(
            &what,
            api.execute(Command::CreateLedger(l))
                .map_err(api_step(&what))?,
        )?;
    }
    number_types(api)
}

fn roles(api: &mut Api) -> Result<(), SampleError> {
    let firm = || TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: Vec::new(),
    };
    for (id, role) in [
        (CONTRACTOR, firm()),
        (CONSULTANT, firm()),
        (
            CONTRACT_CHARGES,
            TdsLedgerRole::Expense {
                nature: TdsNature::Contractor,
            },
        ),
        (
            PROFESSIONAL_FEES,
            TdsLedgerRole::Expense {
                nature: TdsNature::ProfessionalFees,
            },
        ),
        (
            TDS_ON_CONTRACTS,
            TdsLedgerRole::Duty {
                nature: Some(TdsNature::Contractor),
            },
        ),
        (TDS_PAYABLE, TdsLedgerRole::Duty { nature: None }),
    ] {
        accept(
            "TDS role",
            api.set_tds_ledger_role(id, Some(&role))
                .map_err(api_step("TDS role"))?,
        )?;
    }
    Ok(())
}

fn post(api: &mut Api, what: &str, v: Voucher) -> Result<(), SampleError> {
    accept(
        what,
        api.execute(Command::PostVoucher(v))
            .map_err(api_step(what))?,
    )?;
    Ok(())
}

fn post_journal(
    api: &mut Api,
    id: u64,
    entry: (u8, Month, LedgerId, LedgerId, i64, &str),
) -> Result<(), SampleError> {
    let what = format!("journal {id}");
    let v = journal(id, entry)?;
    let applied = accept(&what, api.apply_tds(v).map_err(api_step(&what))?)?;
    post(api, &what, applied)
}

/// The stat payment of the August deduction on 5 September 2026, with its challan.
fn pay_august(api: &mut Api, id: u64) -> Result<(), SampleError> {
    let what = "stat payment";
    let draft = accept(
        what,
        api.stat_payment_draft(
            TaxKind::Tds,
            date!(2026 - 08 - 01),
            date!(2026 - 08 - 31),
            BANK,
            date!(2026 - 09 - 05),
            VoucherId(id),
        )
        .map_err(api_step(what))?,
    )?;
    post(api, what, draft)?;
    accept(
        "challan",
        api.set_challan(VoucherId(id), "0510308", "00042", date!(2026 - 09 - 05))
            .map_err(api_step("challan"))?,
    )
}

/// Builds Indrayani Steel Fabricators in a new file at `path`, with TDS enabled, the roles set,
/// and the year's vouchers posted. The file must not exist.
///
/// # Errors
/// [`SampleError`] when the API or the engine refuses a step.
pub fn create_tds(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut api = accept(
        "company",
        Api::create_company(path, &company()?, clock).map_err(api_step("company"))?,
    )?;
    masters(&mut api)?;
    accept(
        "deductor details",
        api.set_deductor_details(TaxKind::Tds, Some(&deductor()))
            .map_err(api_step("deductor details"))?,
    )?;
    roles(&mut api)?;
    let [first, second, third, fourth] = JOURNALS;
    post_journal(&mut api, 1, first)?;
    pay_august(&mut api, 2)?;
    post_journal(&mut api, 3, second)?;
    post_journal(&mut api, 4, third)?;
    post_journal(&mut api, 5, fourth)?;
    Ok(api)
}

/// Builds the same company with its ledgers only and TDS not enabled: the mock's
/// `tds.not-enabled`.
///
/// # Errors
/// As [`create_tds`].
pub fn create_tds_not_enabled(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut api = accept(
        "company",
        Api::create_company(path, &company()?, clock).map_err(api_step("company"))?,
    )?;
    masters(&mut api)?;
    Ok(api)
}
