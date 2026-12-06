//! Round s34: the Cost category box of the cost centres popup is typed and picked (mock state
//! `payment.cost-category-pick`).
//!
//! The allocation selects the Cost Category, then the centres and the amount of each
//! (help.tallysolutions.com/allocate-payments-to-cost-centre/, "Record Transactions Using Cost
//! Category for Parallel Allocation", read 2026-12-06), and a transaction may be allocated "in
//! parallel" to more than one set of cost centres
//! (<https://help.tallysolutions.com/docs/te9rel66/Advanced_Features/Advanced_Accounting_Features/C_Catg.htm>,
//! read 2026-12-06). So with more
//! than one category the popup opens on the box; the category chosen for a part is the one its
//! centres belong to, and the parts under it join it. The engine checks that each category's
//! parts add up to the line (`ledgerly-model` `validate.rs`, `check_cost`).
//!
//! Provenance (`derived`): the cost centres sample (ledgerly-sample `cost_centres.rs`) with a
//! second category, Projects, and its centre Ozar pump house, as in
//! `s33_cost_category_alteration.rs`. A payment of 20-11-2026 from Saptagiri Commercial Bank:
//! Freight inward 6,500.00. Primary Cost Category: Pune 4,000.00 + Nashik 2,500.00 = 6,500.00;
//! Projects: Ozar pump house 6,500.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
use ledgerly_core::{Clock, CostCategoryId, CostCentreId, FinancialYear, Outcome, Paise};
use ledgerly_model::{BaseVoucherKind, Books, CostAllocation, CostCategory, CostCentre};
use time::OffsetDateTime;
use time::macros::date;

const PRIMARY: CostCategoryId = CostCategoryId(1);
const NASHIK: CostCentreId = CostCentreId(2);
const PUNE: CostCentreId = CostCentreId(3);
const PROJECTS: CostCategoryId = CostCategoryId(2);
const OZAR: CostCentreId = CostCentreId(5);

fn part(category: CostCategoryId, centre: CostCentreId, rupees: i64) -> CostAllocation {
    CostAllocation {
        category,
        centre,
        amount: Paise::new(rupees * 100),
    }
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn run(api: &mut Api, cmd: Command) {
    match api.execute(cmd).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The cost centres sample with the second category, Projects, and its centre Ozar pump house.
fn company(dir: &tempfile::TempDir) -> Api {
    let mut api = ledgerly_sample::cost_centres::create_with_cost_centres(
        &dir.path().join("c.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    run(
        &mut api,
        Command::CreateCostCategory(CostCategory {
            id: PROJECTS,
            name: "Projects".to_owned(),
        }),
    );
    run(
        &mut api,
        Command::CreateCostCentre(CostCentre {
            id: OZAR,
            name: "Ozar pump house".to_owned(),
            category: PROJECTS,
            parent: None,
        }),
    );
    api
}

/// F5, the bank account, then Freight inward for 6,500.00 and Enter on the amount.
fn freight_line(b: &Books) -> VoucherEntryScreen {
    let t = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let Outcome::Value(mut s) = VoucherEntryScreen::open(
        b,
        t,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 11 - 20),
    )
    .unwrap() else {
        panic!("the payment opens")
    };
    s.set_ledger_text(0, "Saptagiri Commercial Bank");
    s.submit(&b.masters);
    if s.focus() == Field::Mode {
        "NEFT".clone_into(&mut s.draft_mut().mode_text);
        s.submit(&b.masters);
        s.submit(&b.masters);
        s.submit(&b.masters);
    }
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, "Freight inward");
    s.submit(&b.masters);
    s.set_amount_text(1, "6500");
    s.submit(&b.masters);
    s
}

/// Types part `k`: its centre and its amount.
fn type_part(s: &mut VoucherEntryScreen, b: &Books, k: usize, centre: &str, amount: &str) {
    assert_eq!(s.focus(), Field::CostCentre(k), "{:?}", s.error_text());
    s.set_cost_centre_text(k, centre);
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostAmount(k), "{:?}", s.error_text());
    s.set_cost_amount_text(k, amount);
    s.submit(&b.masters);
}

/// Accepts the parts with Enter on the empty centre `k` and saves: the payment's cost parts.
fn accept_and_save(s: &mut VoucherEntryScreen, b: &Books, k: usize) -> ledgerly_model::Voucher {
    assert_eq!(s.focus(), Field::CostCentre(k), "{:?}", s.error_text());
    s.submit(&b.masters);
    s.save(&b.masters);
    s.take_save_request()
        .unwrap_or_else(|| panic!("{:?}", s.error_text()))
}

#[test]
fn with_two_categories_the_cost_centres_open_on_the_category_box() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let b = books_of(&api);
    let s = freight_line(&b);
    assert_eq!(s.focus(), Field::CostCategory, "{:?}", s.error_text());
    assert_eq!(s.cost_category_box(&b.masters), "Primary Cost Category");
    assert_eq!(
        s.cost_category_labels(&b.masters),
        ["Primary Cost Category", "Projects"]
    );
}

#[test]
fn proj_typed_lists_projects_and_enter_allocates_to_its_centres() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let b = books_of(&api);
    let mut s = freight_line(&b);
    s.set_cost_category_text("Proj");
    assert_eq!(s.cost_category_labels(&b.masters), ["Projects"]);
    s.submit(&b.masters);
    type_part(&mut s, &b, 0, "Ozar pump house", "6500");
    let v = accept_and_save(&mut s, &b, 1);
    assert_eq!(
        v.ledger_lines[1].cost.to_vec(),
        [part(PROJECTS, OZAR, 6_500)]
    );
    run(&mut api, Command::PostVoucher(v));
}

#[test]
fn a_category_chosen_for_a_later_part_allocates_the_line_in_parallel() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let b = books_of(&api);
    let mut s = freight_line(&b);
    // Enter on the box as it opened keeps Primary Cost Category.
    s.submit(&b.masters);
    type_part(&mut s, &b, 0, "Pune", "4000");
    type_part(&mut s, &b, 1, "Nashik", "2500");
    // Back from the third part's centre is its category.
    s.step_back();
    assert_eq!(s.focus(), Field::CostCategory);
    assert_eq!(s.cost_category_box(&b.masters), "Primary Cost Category");
    s.set_cost_category_text("projects");
    s.submit(&b.masters);
    type_part(&mut s, &b, 2, "Ozar pump house", "6500");
    let v = accept_and_save(&mut s, &b, 3);
    assert_eq!(
        v.ledger_lines[1].cost.to_vec(),
        [
            part(PRIMARY, PUNE, 4_000),
            part(PRIMARY, NASHIK, 2_500),
            part(PROJECTS, OZAR, 6_500),
        ]
    );
    run(&mut api, Command::PostVoucher(v));
}

#[test]
fn a_category_that_is_not_in_the_masters_is_refused_and_the_keyboard_stays() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let b = books_of(&api);
    let mut s = freight_line(&b);
    s.set_cost_category_text("Zones");
    assert_eq!(s.cost_category_labels(&b.masters), Vec::<String>::new());
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::CostCategory);
    assert_eq!(s.error_text(), Some("No cost category 'Zones'."));
}
