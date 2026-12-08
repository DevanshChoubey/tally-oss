//! The sample company with cost centres: Godavari Drip & Pump Works as [`crate::create`] builds
//! it, with cost centres switched on and three journals allocated to them. It is the company of
//! the mock's `cost-centres.*` and `payment.cost-centres` states (`design/mock-v2/index.html`,
//! `COST_ALLOC`).
//!
//! On top of the sample: the cost category Primary Cost Category; the centres Branches, Nashik and
//! Pune (under Branches) and Head Office; Freight inward, Staff welfare and Discount received
//! marked as taking cost centres; and three journals against Cash, posted through the API so every
//! figure on screen is the engine's:
//!
//! - 18 Nov 2026, Freight inward Dr 12,000.00: Pune 7,500.00, Nashik 4,500.00;
//! - 19 Nov 2026, Staff welfare Dr 6,000.00: Head Office 6,000.00;
//! - 20 Nov 2026, Discount received Cr 2,000.00: Pune 2,000.00.
//!
//! Journals, not payments, so the next payment and receipt numbers of the sample stay as they are.

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, CostCategoryId, CostCentreId, Date, LedgerId, Outcome, Paise, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, CostAllocation, CostCategory, CostCentre, LedgerLine,
    NegativeStockPolicy, Voucher, VoucherMode, VoucherStatus,
};
use time::macros::date;

use crate::SampleError;

/// The name of the cost category.
pub const CATEGORY: &str = "Primary Cost Category";

const PRIMARY: CostCategoryId = CostCategoryId(1);
const BRANCHES: CostCentreId = CostCentreId(1);
const NASHIK: CostCentreId = CostCentreId(2);
const PUNE: CostCentreId = CostCentreId(3);
const HEAD_OFFICE: CostCentreId = CostCentreId(4);

/// The ledgers that take cost centres.
const COST_LEDGERS: [&str; 3] = ["Freight inward", "Staff welfare", "Discount received"];

fn step(what: &str) -> impl FnOnce(ledgerly_api::ApiError) -> SampleError + '_ {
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

fn run(api: &mut Api, what: &str, cmd: Command) -> Result<(), SampleError> {
    accept(what, api.execute(cmd).map_err(step(what))?).map(|_| ())
}

fn books(api: &Api) -> Result<Books, SampleError> {
    accept(
        "reading the books",
        api.books().map_err(step("reading the books"))?,
    )
}

fn ledger_named(books: &Books, name: &str) -> Result<LedgerId, SampleError> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
        .ok_or_else(|| SampleError::Value {
            field: "cost centre sample".to_owned(),
            reason: format!("the sample has no ledger named {name}"),
        })
}

fn line(ledger: LedgerId, amount: SignedAmount, cost: Vec<CostAllocation>) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: cost.into(),
        bank: None,
    }
}

fn alloc(centre: CostCentreId, rupees: i64) -> CostAllocation {
    CostAllocation {
        category: PRIMARY,
        centre,
        amount: Paise::new(rupees.saturating_mul(100)),
    }
}

/// A journal of `id` on `on`: `ledger` on `side` for `rupees`, allocated as `cost`, against Cash.
fn journal(
    books: &Books,
    id: u64,
    on: Date,
    expense: (LedgerId, bool, i64),
    cost: Vec<CostAllocation>,
    cash: LedgerId,
) -> Result<Voucher, SampleError> {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal && t.active)
        .map(|t| t.id)
        .ok_or_else(|| SampleError::Value {
            field: "cost centre sample".to_owned(),
            reason: "the sample has no journal voucher type".to_owned(),
        })?;
    let (ledger, debit, rupees) = expense;
    let amount = Paise::new(rupees.saturating_mul(100));
    let (this, other) = if debit {
        (SignedAmount::dr(amount), SignedAmount::cr(amount))
    } else {
        (SignedAmount::cr(amount), SignedAmount::dr(amount))
    };
    Ok(Voucher {
        id: VoucherId(id),
        type_id,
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
        narration: Box::default(),
        ledger_lines: vec![line(ledger, this, cost), line(cash, other, Vec::new())],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    })
}

/// Builds the sample company with cost centres in a new file at `path`. The file must not exist.
///
/// # Errors
/// [`SampleError`] when the seed is bad, or the API or the engine refuses a step.
pub fn create_with_cost_centres(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let seed = crate::parsed()?;
    let mut api =
        crate::load::build_with(&seed, path, clock, NegativeStockPolicy::Block, true, true)?.api;
    run(
        &mut api,
        "cost category",
        Command::CreateCostCategory(CostCategory {
            id: PRIMARY,
            name: CATEGORY.to_owned(),
        }),
    )?;
    for (id, name, parent) in [
        (BRANCHES, "Branches", None),
        (NASHIK, "Nashik", Some(BRANCHES)),
        (PUNE, "Pune", Some(BRANCHES)),
        (HEAD_OFFICE, "Head Office", None),
    ] {
        run(
            &mut api,
            name,
            Command::CreateCostCentre(CostCentre {
                id,
                name: name.to_owned(),
                category: PRIMARY,
                parent,
            }),
        )?;
    }
    let b = books(&api)?;
    for name in COST_LEDGERS {
        let id = ledger_named(&b, name)?;
        if let Some(l) = b.masters.ledgers.get(&id) {
            let mut l = l.clone();
            l.cost_centres_applicable = true;
            run(&mut api, name, Command::AlterLedger(l))?;
        }
    }
    let b = books(&api)?;
    let cash = ledger_named(&b, "Cash")?;
    let next = b.vouchers.keys().map(|v| v.0).max().unwrap_or(0);
    let journals = [
        journal(
            &b,
            next.saturating_add(1),
            date!(2026 - 11 - 18),
            (ledger_named(&b, "Freight inward")?, true, 12_000),
            vec![alloc(PUNE, 7_500), alloc(NASHIK, 4_500)],
            cash,
        )?,
        journal(
            &b,
            next.saturating_add(2),
            date!(2026 - 11 - 19),
            (ledger_named(&b, "Staff welfare")?, true, 6_000),
            vec![alloc(HEAD_OFFICE, 6_000)],
            cash,
        )?,
        journal(
            &b,
            next.saturating_add(3),
            date!(2026 - 11 - 20),
            (ledger_named(&b, "Discount received")?, false, 2_000),
            vec![alloc(PUNE, 2_000)],
            cash,
        )?,
    ];
    for v in journals {
        run(&mut api, "cost centre journal", Command::PostVoucher(v))?;
    }
    Ok(api)
}
