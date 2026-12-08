//! A fictional company with TDS and TCS masters, shared by the s25 TDS tests.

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

use std::collections::BTreeMap;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, ReceiptCollection, TcsLedgerRole, TdsLedgerRole,
};
use ledgerly_api::tds::rules::{
    DeducteeType, DeductorOffice, DeductorStatus, PayeeAge, TcsNature, TdsNature,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, Pan, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup, TaxDetails, TaxLedgerKind,
    Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

pub const BUILDER: LedgerId = LedgerId(10);
pub const CONSULTANT_NO_PAN: LedgerId = LedgerId(11);
pub const CONTRACT: LedgerId = LedgerId(20);
pub const PROFESSIONAL: LedgerId = LedgerId(21);
pub const TDS_CONTRACT: LedgerId = LedgerId(30);
pub const TDS_ANY: LedgerId = LedgerId(31);
pub const BANK: LedgerId = LedgerId(40);
pub const SCRAP_BUYER: LedgerId = LedgerId(50);
pub const SCRAP_SALES: LedgerId = LedgerId(60);
pub const IGST: LedgerId = LedgerId(61);
pub const TCS_ANY: LedgerId = LedgerId(70);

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

fn state() -> StateCode {
    StateCode::new(27).unwrap()
}

fn group_id(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

pub fn vtype(base: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

pub fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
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
    }
}

fn party(id: LedgerId, name: &str, group: ReservedGroup, pan: Option<&str>) -> Ledger {
    let mut l = ledger(id, name, group);
    l.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: pan.map(|p| Pan::parse(p).unwrap()),
        state: Some(state()),
        address: Address::default(),
        price_level: None,
    });
    l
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
        state: state(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

pub fn deductor() -> DeductorDetails {
    DeductorDetails {
        tan: "PNEF12345C".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Asha Kulkarni".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: std::collections::BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: ledgerly_api::tds::masters::GovernmentDetails::default(),
        seller_years: BTreeMap::new(),
        statement: Box::default(),
        income_tax: DeductorIncomeTax::default(),
    }
}

/// A company file with the masters only; TDS and TCS not yet enabled.
pub fn bare_file() -> (tempfile::TempDir, Api) {
    bare_file_with(&company())
}

/// As [`bare_file`], for `company`.
pub fn bare_file_with(company: &Company) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, company, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    for l in [
        party(
            BUILDER,
            "Shah Builders",
            ReservedGroup::SundryCreditors,
            Some("AAAFS1234K"),
        ),
        party(
            CONSULTANT_NO_PAN,
            "Rao Consultants",
            ReservedGroup::SundryCreditors,
            None,
        ),
        ledger(
            CONTRACT,
            "Contract Charges",
            ReservedGroup::IndirectExpenses,
        ),
        ledger(
            PROFESSIONAL,
            "Professional Fees",
            ReservedGroup::IndirectExpenses,
        ),
        duty(TDS_CONTRACT, "TDS on Contracts", TaxLedgerKind::Tds),
        duty(TDS_ANY, "TDS Payable", TaxLedgerKind::Tds),
        ledger(BANK, "State Bank", ReservedGroup::BankAccounts),
        party(
            SCRAP_BUYER,
            "Metal Recyclers",
            ReservedGroup::SundryDebtors,
            Some("AABCM1234F"),
        ),
        ledger(SCRAP_SALES, "Scrap Sales", ReservedGroup::SalesAccounts),
        duty(IGST, "Output IGST", TaxLedgerKind::Igst),
        duty(TCS_ANY, "TCS Payable", TaxLedgerKind::Tcs),
    ] {
        let r = api.execute(Command::CreateLedger(l));
        assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
    }
    (dir, api)
}

/// The company file with TDS and TCS enabled and every ledger's role set.
pub fn tds_file() -> (tempfile::TempDir, Api) {
    tds_file_with(&company(), &deductor())
}

/// As [`tds_file`], for `company` with `details` for both taxes.
pub fn tds_file_with(company: &Company, details: &DeductorDetails) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = bare_file_with(company);
    for kind in [TaxKind::Tds, TaxKind::Tcs] {
        assert_eq!(
            api.set_deductor_details(kind, Some(details)).unwrap(),
            Outcome::Value(())
        );
    }
    let tds = [
        (
            BUILDER,
            TdsLedgerRole::Deductee {
                deductee: DeducteeType::Firm,
                certificates: Vec::new(),
                age: PayeeAge::NotRecorded,
                // Setup: answered "not a specified person" for 2024-25, so books from that year
                // are worked at the provision rate (s.206AB applies to 31-3-2025).
                non_filer_years: BTreeMap::from([(2024, false)]),
                non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
            },
        ),
        (
            CONSULTANT_NO_PAN,
            TdsLedgerRole::Deductee {
                deductee: DeducteeType::Firm,
                certificates: Vec::new(),
                age: PayeeAge::NotRecorded,
                // Setup: answered "not a specified person" for 2024-25, so books from that year
                // are worked at the provision rate (s.206AB applies to 31-3-2025).
                non_filer_years: BTreeMap::from([(2024, false)]),
                non_resident: ledgerly_api::tds::rules::NonResidentAnswers::default(),
            },
        ),
        (
            CONTRACT,
            TdsLedgerRole::Expense {
                nature: TdsNature::Contractor,
            },
        ),
        (
            PROFESSIONAL,
            TdsLedgerRole::Expense {
                nature: TdsNature::ProfessionalFees,
            },
        ),
        (
            TDS_CONTRACT,
            TdsLedgerRole::Duty {
                nature: Some(TdsNature::Contractor),
            },
        ),
        (TDS_ANY, TdsLedgerRole::Duty { nature: None }),
    ];
    for (id, role) in tds {
        assert_eq!(
            api.set_tds_ledger_role(id, Some(&role)).unwrap(),
            Outcome::Value(())
        );
    }
    let tcs = [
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
        (TCS_ANY, TcsLedgerRole::Duty { nature: None }),
    ];
    for (id, role) in tcs {
        assert_eq!(
            api.set_tcs_ledger_role(id, Some(&role)).unwrap(),
            Outcome::Value(())
        );
    }
    (dir, api)
}

pub fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

pub fn voucher(id: u64, base: BaseVoucherKind, on: Date, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(base),
        number: Some(id.to_string().into()),
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines,
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// A journal: Dr `expense`, Cr `party`, `rupees` each.
pub fn journal(id: u64, on: Date, expense: LedgerId, party: LedgerId, rupees: i64) -> Voucher {
    voucher(
        id,
        BaseVoucherKind::Journal,
        on,
        vec![
            line(expense, SignedAmount::dr(rs(rupees))),
            line(party, SignedAmount::cr(rs(rupees))),
        ],
    )
}

pub fn applied(api: &Api, v: Voucher) -> Voucher {
    match api.apply_tds(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("TDS unsupported: {u:?}"),
    }
}

pub fn post(api: &mut Api, v: Voucher) {
    let r = api.execute(Command::PostVoucher(v));
    assert!(matches!(r, Ok(Outcome::Value(_))), "{r:?}");
}

pub fn amount_on(v: &Voucher, ledger: LedgerId) -> Option<SignedAmount> {
    v.ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .map(|l| l.amount)
}
