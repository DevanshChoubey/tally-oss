//! Round s47: cost centres on an item invoice.
//!
//! Source, read 2026-12-07:
//! <https://help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/>.
//! In a sales invoice in item mode the sales ledger is chosen for the item ("In the Accounting
//! Details screen, select the sales ledger"), and its Cost Centre Allocations take the value of
//! that item; the sales ledger has cost centres applicable. The engine keeps each item line's
//! parts with the line (`LineRefs::cost`); the sales ledger line the invoice posts takes the parts
//! of all its item lines, centre by centre, so the cost centre reports read them as they read any
//! ledger line. All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::Command;
use ledgerly_core::{CostCategoryId, CostCentreId, Outcome, Paise, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, CostAllocation, CostCategory, CostCentre, InventoryLine, Voucher, VoucherMode,
};
use s23_fixture::{KA_BUYER, SALES, company_file, invoice, items, ok};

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

/// One item line of `rupees` to Sales with `cost`.
fn item(rupees: i64, cost: Vec<CostAllocation>) -> InventoryLine {
    let mut line = items(1, rupees * 100, SALES).remove(0);
    line.refs.cost = cost.into();
    line
}

fn with_centres() -> (tempfile::TempDir, ledgerly_api::Api) {
    let (dir, mut api) = company_file();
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

fn sale(lines: Vec<InventoryLine>) -> Voucher {
    let mut v = invoice(
        BaseVoucherKind::Sales,
        VoucherMode::ItemInvoice,
        KA_BUYER,
        Some(29),
        Vec::new(),
    );
    v.inventory_lines = lines.into();
    v
}

#[test]
fn the_sales_line_takes_the_cost_centres_of_its_item_lines_and_is_posted() {
    let (_dir, mut api) = with_centres();
    // provenance: derived. Line 1 is 6,000.00, all Ravi's; line 2 is 4,000.00, 1,000.00 Ravi's
    // and 3,000.00 Meera's. The Sales line is 10,000.00: Ravi 6,000.00 + 1,000.00 = 7,000.00,
    // Meera 3,000.00, which add up to the line.
    let mut v = sale(vec![
        item(6_000, vec![part(RAVI, 6_000)]),
        item(4_000, vec![part(RAVI, 1_000), part(MEERA, 3_000)]),
    ]);
    let built = ok(api.invoice_gst(&v));
    let sales: Vec<_> = built
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == SALES)
        .collect();
    assert_eq!(sales.len(), 1);
    assert_eq!(sales[0].amount.amount, Paise::new(1_000_000));
    assert_eq!(
        sales[0].cost.to_vec(),
        vec![part(RAVI, 7_000), part(MEERA, 3_000)]
    );
    // The party and tax lines take no cost centres.
    assert!(
        built
            .ledger_lines
            .iter()
            .filter(|l| l.ledger != SALES)
            .all(|l| l.cost.is_empty())
    );
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some("S/1".to_owned().into());
    v.id = VoucherId(2);
    ok(api.execute(Command::PostVoucher(v)));
}

#[test]
fn item_lines_with_and_without_cost_centres_on_one_ledger_are_refused_by_name() {
    let (_dir, api) = with_centres();
    // Line 2 has no part: the Sales line's parts in Salespeople would be 6,000.00 of 10,000.00.
    let v = sale(vec![
        item(6_000, vec![part(RAVI, 6_000)]),
        item(4_000, Vec::new()),
    ]);
    match api.invoice_gst(&v).unwrap() {
        Outcome::Unsupported(u) => {
            let text = format!("{} {}", u.what, u.reason);
            assert!(text.contains("Salespeople"), "{text}");
            assert!(text.contains("cost centres"), "{text}");
        }
        Outcome::Value(built) => panic!(
            "expected a refusal, got lines {:?}",
            built
                .ledger_lines
                .iter()
                .map(|l| (l.ledger, l.cost.to_vec()))
                .collect::<Vec<_>>()
        ),
    }
}

#[test]
fn item_lines_with_no_cost_centres_post_as_before() {
    let (_dir, api) = with_centres();
    let v = sale(vec![item(6_000, Vec::new()), item(4_000, Vec::new())]);
    let built = ok(api.invoice_gst(&v));
    assert!(built.ledger_lines.iter().all(|l| l.cost.is_empty()));
}
