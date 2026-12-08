//! A second, small fictional company: Sahyadri Agro Implements, a Nashik maker registered under
//! the composition levy (CGST Act s.10), the company of the mock's `gst.cmp08` states
//! (`design/mock-v2/index.html`, `COMP`).
//!
//! Its July to September 2026 quarter holds three bills of supply and one credit note, posted
//! through the API like the main sample, so every figure on screen is the engine's. The GSTIN
//! uses the fake PAN pattern `ZZZZZ####Z`, with its check character worked out.

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_api::{Api, Command, CompositionCategory};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::{Month, macros::date};

use crate::SampleError;

/// The name of the composition sample company.
pub const NAME: &str = "Sahyadri Agro Implements";

/// Its fictional GSTIN (Maharashtra, fake PAN `ZZZZZ0009Z`, check character `H`).
pub const GSTIN: &str = "27ZZZZZ0009Z1ZH";

/// The customer ledger: counter sales to unregistered buyers.
const COUNTER: LedgerId = LedgerId(10);
/// The sales ledger, HSN 3917 (tubes, pipes and hoses of plastics).
const SALES: LedgerId = LedgerId(20);

/// The bills of supply of the quarter: day, month and amount in paise. With the credit note, the
/// mock's figures: 1,18,400.00 + 86,950.00 + 42,200.00 - 3,200.00 = 2,44,350.00.
const BILLS: [(u8, Month, i64); 3] = [
    (14, Month::July, 11_840_000),
    (22, Month::August, 8_695_000),
    (18, Month::September, 4_220_000),
];

/// The credit note of the quarter, against the 18 September bill.
const CREDIT: (u8, Month, i64) = (25, Month::September, 320_000);

/// Maharashtra.
fn maharashtra() -> Result<StateCode, SampleError> {
    StateCode::new(27).map_err(|e| value("state", &e.to_string()))
}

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

fn group_id(group: ReservedGroup) -> Result<GroupId, SampleError> {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .map(|g| g.id)
        .ok_or_else(|| value("group", "a reserved group is missing from the seed groups"))
}

fn voucher_type(base: BaseVoucherKind) -> Result<VoucherTypeId, SampleError> {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .map(|t| t.id)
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

fn company() -> Result<Company, SampleError> {
    let state = maharashtra()?;
    let gstin = Gstin::parse(GSTIN).map_err(|e| value("gstin", &e.to_string()))?;
    Ok(Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: NAME.to_owned(),
        mailing_name: None,
        address: Address {
            lines: vec!["Nashik".to_owned()],
            pincode: None,
            state: Some(state),
            country: String::new(),
        },
        state,
        pan: None,
        registrations: vec![GstRegistration {
            gstin,
            state,
            effective_from: date!(2026 - 04 - 01),
            composition: true,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    })
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

/// A bill of supply (no tax line) or, with `credit`, a credit note against the sales ledger.
fn voucher(
    id: u64,
    (day, month, paise): (u8, Month, i64),
    credit: bool,
) -> Result<Voucher, SampleError> {
    let on =
        Date::from_calendar_date(2026, month, day).map_err(|e| value("date", &e.to_string()))?;
    let amount = Paise::new(paise);
    let (base, lines) = if credit {
        (
            BaseVoucherKind::CreditNote,
            vec![
                line(SALES, SignedAmount::dr(amount)),
                line(COUNTER, SignedAmount::cr(amount)),
            ],
        )
    } else {
        (
            BaseVoucherKind::Sales,
            vec![
                line(COUNTER, SignedAmount::dr(amount)),
                line(SALES, SignedAmount::cr(amount)),
            ],
        )
    };
    Ok(Voucher {
        id: VoucherId(id),
        type_id: voucher_type(base)?,
        number: None,
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(COUNTER),
        place_of_supply: Some(maharashtra()?),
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
    })
}

/// Builds Sahyadri Agro Implements in a new file at `path`, with its CMP-02 category
/// (Manufacturer) recorded. The file must not exist.
///
/// # Errors
/// [`SampleError`] when the API or the engine refuses a step.
pub fn create_composition(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    build(path, clock, Some(CompositionCategory::Manufacturer))
}

/// Builds the same company with no composition category recorded, as a company file made before
/// the category was asked for: the mock's `gst.cmp08-no-category`.
///
/// # Errors
/// As [`create_composition`].
pub fn create_composition_without_category(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    build(path, clock, None)
}

fn build(
    path: &Path,
    clock: Clock,
    category: Option<CompositionCategory>,
) -> Result<Api, SampleError> {
    let mut api = accept(
        "company",
        Api::create_company(path, &company()?, clock).map_err(api_step("company"))?,
    )?;
    let mut counter = ledger(COUNTER, "Counter sales", ReservedGroup::SundryDebtors)?;
    counter.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(maharashtra()?),
        address: Address::default(),
        price_level: None,
    });
    let mut sales = ledger(SALES, "Sales", ReservedGroup::SalesAccounts)?;
    sales.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("3917").map_err(|e| value("hsn", &e.to_string()))?),
        taxability: Taxability::Taxable,
        // A composition taxpayer charges no tax on a bill of supply (CGST Act s.10(4)); no rate
        // is recorded.
        rate_percent: None,
        nature: None,
        reverse_charge: false,
    });
    for l in [counter, sales] {
        let what = format!("ledger {}", l.name);
        accept(
            &what,
            api.execute(Command::CreateLedger(l))
                .map_err(api_step(&what))?,
        )?;
    }
    let mut id = 1;
    for bill in BILLS {
        let what = format!("bill of supply {id}");
        let v = voucher(id, bill, false)?;
        accept(
            &what,
            api.execute(Command::PostVoucher(v))
                .map_err(api_step(&what))?,
        )?;
        id += 1;
    }
    let what = "credit note";
    let v = voucher(id, CREDIT, true)?;
    accept(
        what,
        api.execute(Command::PostVoucher(v))
            .map_err(api_step(what))?,
    )?;
    if let Some(category) = category {
        api.set_composition_category(category)
            .map_err(api_step("composition category"))?;
    }
    Ok(api)
}
