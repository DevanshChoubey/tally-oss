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
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, ReceiptCollection, StatementContact, TcsLedgerRole,
    TdsLedgerRole,
};
use ledgerly_api::tds::rules::{
    DeducteeType, DeductorOffice, DeductorStatus, NonResidentAnswers, NonResidentIncome, PayeeAge,
    TcsNature, TdsNature,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, GroupId, Gstin, LedgerId, Outcome, Paise, Pan, Rate,
    SignedAmount, StateCode, VoucherId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    TaxDetails, TaxLedgerKind, Taxability, Voucher, VoucherMode, VoucherStatus, VoucherType,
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
/// A firm in the United Arab Emirates with a PAN, in the non-resident variant.
pub const ABROAD_FIRM: LedgerId = LedgerId(12);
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

/// The scrap buyer of the TCS variant, a company with a PAN.
pub const SCRAP_BUYER: LedgerId = LedgerId(50);
/// The sales ledger for scrap in the TCS variant.
pub const SCRAP_SALES: LedgerId = LedgerId(60);
/// A sales ledger with no nature of goods, in the TCS variant.
pub const SALES: LedgerId = LedgerId(61);
/// The TCS duty ledger of the TCS variant, for any nature.
pub const TCS_PAYABLE: LedgerId = LedgerId(70);
/// Output CGST of the TCS variant.
pub const OUTPUT_CGST: LedgerId = LedgerId(71);
/// Output SGST of the TCS variant.
pub const OUTPUT_SGST: LedgerId = LedgerId(72);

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
        closing_values: Vec::new(),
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
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    Ok(l)
}

fn duty(id: LedgerId, name: &str) -> Result<Ledger, SampleError> {
    duty_of(id, name, TaxLedgerKind::Tds)
}

fn duty_of(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Result<Ledger, SampleError> {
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
            lines: vec!["Chakan, Pune".to_owned()],
            pincode: Some("410501".to_owned()),
            state: Some(state),
            country: String::new(),
        },
        state,
        pan: Some(Pan::parse("ZZZZZ0001Z").map_err(|e| value("pan", &e.to_string()))?),
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    })
}

/// The company as a deductor: the mock's `tds.details`, with the contact details the statement
/// file needs. The e-mail domains are the reserved `.example`; the numbers are fictional.
fn deductor() -> Result<DeductorDetails, SampleError> {
    Ok(DeductorDetails {
        tan: TAN.to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Meera Patwardhan".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: std::collections::BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        seller_years: BTreeMap::new(),
        statement: Box::new(StatementContact {
            branch: "Chakan works".to_owned(),
            email: "accounts@indrayani.example".to_owned(),
            phone_country: "91".to_owned(),
            phone: "2027350000".to_owned(),
            responsible_pan: "ZZZZZ0002Z".to_owned(),
            responsible_address: vec!["Chakan, Pune".to_owned()],
            responsible_state: Some(maharashtra()?),
            responsible_pin: "410501".to_owned(),
            responsible_email: "meera@indrayani.example".to_owned(),
            responsible_country: String::new(),
            responsible_phone_country: "91".to_owned(),
            responsible_mobile: "9800000001".to_owned(),
        }),
        // No source gives the sample a TAN registration number, circle/ward or son/daughter of.
        income_tax: DeductorIncomeTax::default(),
    })
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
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
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: narration.to_owned().into(),
        ledger_lines: vec![
            line(expense, SignedAmount::dr(amount)),
            line(party, SignedAmount::cr(amount)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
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
        age: PayeeAge::NotRecorded,
        non_filer_years: std::collections::BTreeMap::new(),
        non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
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
            &crate::load::paid_by_transfer(BANK),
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
    create_tds_as(path, clock, &company()?)
}

fn create_tds_as(path: &Path, clock: Clock, company: &Company) -> Result<Api, SampleError> {
    let mut api = accept(
        "company",
        Api::create_company(path, company, clock).map_err(api_step("company"))?,
    )?;
    masters(&mut api)?;
    accept(
        "deductor details",
        api.set_deductor_details(TaxKind::Tds, Some(&deductor()?))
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

/// A sales ledger taxable at GST 18%.
fn sales_ledger(id: LedgerId, name: &str) -> Result<Ledger, SampleError> {
    let mut l = ledger(id, name, ReservedGroup::SalesAccounts)?;
    l.gst = Some(GstClassification {
        hsn: None,
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: None,
        reverse_charge: false,
    });
    Ok(l)
}

/// The TDS sample with Deccan Civil Contractors' address in the United Arab Emirates and its
/// answers for a party outside India given (other income, no treaty rate claimed, within the
/// first surcharge threshold), so its next bill is worked under s.195 (2025 Act s.393(2) Table
/// Sl. 17). Its earlier bills keep the workings they were saved with. The mock's
/// `journal.tds-abroad` enters such a bill.
///
/// # Errors
/// As [`create_tds`].
pub fn create_tds_abroad(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut api = create_tds(path, clock)?;
    let books = accept("books", api.books().map_err(api_step("books"))?)?;
    let mut ledger = books
        .masters
        .ledgers
        .get(&CONTRACTOR)
        .cloned()
        .ok_or_else(|| value("ledger", "Deccan Civil Contractors is missing"))?;
    let Some(party) = ledger.party.as_mut() else {
        return Err(value(
            "ledger",
            "Deccan Civil Contractors has no party details",
        ));
    };
    "United Arab Emirates".clone_into(&mut party.address.country);
    accept(
        "Deccan Civil Contractors abroad",
        api.execute(Command::AlterLedger(ledger))
            .map_err(api_step("Deccan Civil Contractors abroad"))?,
    )?;
    accept(
        "answers for a party outside India",
        api.set_tds_non_resident(
            CONTRACTOR,
            NonResidentAnswers {
                income: Some(NonResidentIncome::OtherIncome),
                treaty_claimed: Some(false),
                within_surcharge_threshold: Some(true),
                past_threshold: None,
            },
        )
        .map_err(api_step("answers for a party outside India"))?,
    )?;
    Ok(api)
}

/// The TDS sample with a firm in the United Arab Emirates (Al Noor Fabrication LLC, PAN
/// ZZZFZ0021Z) answered for a sum to a party outside India: a contract bill of 50,000.00 on 14
/// August 2026, worked by the engine under s.393(2) Table Sl. 17, and its stat payment on 7
/// September 2026 with challan 00043. The mock's `tds.return-abroad` and `tds.statement-abroad`.
///
/// # Errors
/// As [`create_tds`].
pub fn create_tds_abroad_return(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut api = create_tds(path, clock)?;
    abroad_firm(&mut api)?;
    post_journal(
        &mut api,
        6,
        (
            14,
            Month::August,
            CONTRACT_CHARGES,
            ABROAD_FIRM,
            50_000,
            "Gantry fabrication, Sharjah yard",
        ),
    )?;
    let what = "stat payment, non-resident";
    let draft = accept(
        what,
        api.stat_payment_draft(
            TaxKind::Tds,
            date!(2026 - 08 - 01),
            date!(2026 - 08 - 31),
            &crate::load::paid_by_transfer(BANK),
            date!(2026 - 09 - 07),
            VoucherId(7),
        )
        .map_err(api_step(what))?,
    )?;
    post(&mut api, what, draft)?;
    accept(
        "challan",
        api.set_challan(VoucherId(7), "0510308", "00043", date!(2026 - 09 - 07))
            .map_err(api_step("challan"))?,
    )?;
    Ok(api)
}

/// Al Noor Fabrication LLC (PAN ZZZFZ0021Z), a firm in the United Arab Emirates, with its
/// deductee role answered for a sum to a party outside India (other income, no treaty claimed,
/// within the surcharge threshold).
fn abroad_firm(api: &mut Api) -> Result<(), SampleError> {
    let mut firm = party(ABROAD_FIRM, "Al Noor Fabrication LLC", Some("ZZZFZ0021Z"))?;
    if let Some(p) = firm.party.as_mut() {
        p.state = None;
        "United Arab Emirates".clone_into(&mut p.address.country);
    }
    accept(
        "ledger Al Noor Fabrication LLC",
        api.execute(Command::CreateLedger(firm))
            .map_err(api_step("ledger Al Noor Fabrication LLC"))?,
    )?;
    let role = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: Vec::new(),
        age: PayeeAge::NotRecorded,
        non_filer_years: std::collections::BTreeMap::new(),
        non_resident: NonResidentAnswers {
            income: Some(NonResidentIncome::OtherIncome),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(true),
            past_threshold: None,
        },
    };
    accept(
        "TDS role",
        api.set_tds_ledger_role(ABROAD_FIRM, Some(&role))
            .map_err(api_step("TDS role"))?,
    )?;
    Ok(())
}

/// The TDS sample's company with its books from 1 April 2025, its masters, deductor details and
/// roles, and Al Noor Fabrication LLC in the United Arab Emirates: a contract bill of 50,000.00
/// on 14 January 2026 (quarter 4 of 2025-26, under the Income-tax Act 1961, so Form 27Q), worked
/// by the engine, and its stat payment on 6 February 2026 with challan 00043. The mock's
/// `tds.statement-27q` (round s31).
///
/// # Errors
/// As [`create_tds`].
pub fn create_tds_abroad_27q(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut company = company()?;
    company.fy_start = date!(2025 - 04 - 01);
    company.books_begin = date!(2025 - 04 - 01);
    let mut api = accept(
        "company",
        Api::create_company(path, &company, clock).map_err(api_step("company"))?,
    )?;
    masters(&mut api)?;
    accept(
        "deductor details",
        api.set_deductor_details(TaxKind::Tds, Some(&deductor()?))
            .map_err(api_step("deductor details"))?,
    )?;
    roles(&mut api)?;
    abroad_firm(&mut api)?;
    post_journal(
        &mut api,
        1,
        (
            14,
            Month::January,
            CONTRACT_CHARGES,
            ABROAD_FIRM,
            50_000,
            "Gantry fabrication, Sharjah yard",
        ),
    )?;
    let what = "stat payment, Form 27Q";
    let draft = accept(
        what,
        api.stat_payment_draft(
            TaxKind::Tds,
            date!(2026 - 01 - 01),
            date!(2026 - 01 - 31),
            &crate::load::paid_by_transfer(BANK),
            date!(2026 - 02 - 06),
            VoucherId(2),
        )
        .map_err(api_step(what))?,
    )?;
    post(&mut api, what, draft)?;
    accept(
        "challan",
        api.set_challan(VoucherId(2), "0510308", "00043", date!(2026 - 02 - 06))
            .map_err(api_step("challan"))?,
    )?;
    Ok(api)
}

/// The TDS sample with TCS enabled as well, on the same company registered for GST in
/// Maharashtra (a sale is entered as a GST invoice): a scrap buyer (a company with a PAN), a
/// Scrap sales ledger, a Sales ledger with no nature of goods (both GST 18%), Output CGST and
/// SGST, and a TCS duty ledger, with their TCS roles. No sale is posted; the mock's
/// `sales-invoice.tcs` types one.
///
/// # Errors
/// As [`create_tds`].
pub fn create_tds_with_tcs(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut company = company()?;
    let first14 = "27AAACI4521K1Z";
    let check = gstin_check_character(first14).ok_or_else(|| value("gstin", first14))?;
    company.registrations = vec![GstRegistration {
        gstin: Gstin::parse(&format!("{first14}{check}"))
            .map_err(|e| value("gstin", &e.to_string()))?,
        state: company.state,
        effective_from: date!(2026 - 04 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    }];
    company.features.gst = true;
    let mut api = create_tds_as(path, clock, &company)?;
    let mut buyer = party(SCRAP_BUYER, "Mula Scrap Traders", Some("ZZZZZ0021Z"))?;
    buyer.group = Some(group_id(ReservedGroup::SundryDebtors)?);
    for l in [
        buyer,
        sales_ledger(SCRAP_SALES, "Scrap sales")?,
        sales_ledger(SALES, "Sales")?,
        duty_of(OUTPUT_CGST, "Output CGST", TaxLedgerKind::Cgst)?,
        duty_of(OUTPUT_SGST, "Output SGST", TaxLedgerKind::Sgst)?,
        duty_of(TCS_PAYABLE, "TCS payable", TaxLedgerKind::Tcs)?,
    ] {
        let what = format!("ledger {}", l.name);
        accept(
            &what,
            api.execute(Command::CreateLedger(l))
                .map_err(api_step(&what))?,
        )?;
    }
    accept(
        "collector details",
        api.set_deductor_details(TaxKind::Tcs, Some(&deductor()?))
            .map_err(api_step("collector details"))?,
    )?;
    for (id, role) in [
        (
            SCRAP_BUYER,
            TcsLedgerRole::Buyer {
                buyer: DeducteeType::Company,
                manufacturing_declaration: false,
                certificates: Vec::new(),
                sale_of_goods: ReceiptCollection::NotApplicable,
                non_filer_years: std::collections::BTreeMap::new(),
            },
        ),
        (
            SCRAP_SALES,
            TcsLedgerRole::Goods {
                nature: TcsNature::Scrap,
            },
        ),
        (TCS_PAYABLE, TcsLedgerRole::Duty { nature: None }),
    ] {
        accept(
            "TCS role",
            api.set_tcs_ledger_role(id, Some(&role))
                .map_err(api_step("TCS role"))?,
        )?;
    }
    Ok(api)
}
