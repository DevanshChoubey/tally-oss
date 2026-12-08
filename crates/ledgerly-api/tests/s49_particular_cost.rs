//! Round s49: the particulars of an accounting invoice keep their cost centres.
//!
//! Sources, read as named: on a ledger with cost centres applicable, accepting the amount opens
//! the cost allocation for that ledger
//! (<https://help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/>,
//! read 2026-11-29); an accounting invoice is the party and the ledgers under Particulars with
//! their amounts (<https://help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/>,
//! read 2026-11-30). The engine builds the party and tax lines of the invoice; the particular it
//! posts is the one typed, with the cost centres typed on it. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    CostCategoryId, CostCentreId, Decimal, DrCr, LedgerId, Paise, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, CostAllocation, CostCategory, CostCentre, GstClassification, Ledger,
    LedgerLine, ReservedGroup, Taxability, VoucherMode,
};
use s23_fixture::{KA_BUYER, company_file, invoice, ok, plain};

const SERVICES: LedgerId = LedgerId(22);
const SALESPEOPLE: CostCategoryId = CostCategoryId(901);
const RAVI: CostCentreId = CostCentreId(911);
const MEERA: CostCentreId = CostCentreId(912);

fn part(centre: CostCentreId, rupees: i64) -> CostAllocation {
    CostAllocation {
        category: SALESPEOPLE,
        centre,
        amount: Paise::new(rupees * 100),
    }
}

/// The fixture company with Service Charges (18%, cost centres applicable) and the centres Ravi
/// and Meera in Salespeople.
fn company() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateLedger(Ledger {
        gst: Some(GstClassification {
            hsn: None,
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
            nature: None,
            reverse_charge: false,
        }),
        cost_centres_applicable: true,
        ..plain(SERVICES, "Service Charges", ReservedGroup::SalesAccounts)
    })));
    ok(api.execute(Command::CreateCostCategory(CostCategory {
        id: SALESPEOPLE,
        name: "Salespeople".to_owned(),
    })));
    for (id, name) in [(RAVI, "Ravi"), (MEERA, "Meera")] {
        ok(api.execute(Command::CreateCostCentre(CostCentre {
            id,
            name: name.to_owned(),
            category: SALESPEOPLE,
            parent: None,
        })));
    }
    (dir, api)
}

#[test]
fn an_accounting_invoice_posts_the_cost_centres_of_its_particular() {
    let (_dir, mut api) = company();
    let particular = LedgerLine {
        ledger: SERVICES,
        amount: SignedAmount {
            amount: Paise::new(1_000_000),
            side: DrCr::Cr,
        },
        bills: Vec::new().into(),
        cost: vec![part(RAVI, 6_000), part(MEERA, 4_000)].into(),
        bank: None,
        ineligible_itc: None,
    };
    let mut v = invoice(
        BaseVoucherKind::Sales,
        VoucherMode::AccountingInvoice,
        KA_BUYER,
        Some(29),
        vec![particular],
    );
    let built = ok(api.invoice_gst(&v));
    // provenance: derived. Service Charges Cr 10,000.00, typed as Ravi 6,000.00 and Meera
    // 4,000.00 (6,000.00 + 4,000.00 = 10,000.00, the line); the engine's particular keeps them.
    let services: Vec<_> = built
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == SERVICES)
        .collect();
    assert_eq!(services.len(), 1);
    assert_eq!(
        services[0].cost.to_vec(),
        vec![part(RAVI, 6_000), part(MEERA, 4_000)]
    );
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some("S/1".to_owned().into());
    v.id = VoucherId(2);
    ok(api.execute(Command::PostVoucher(v)));
}
