//! Round s33: a saved voucher whose line is allocated to two cost categories is altered on the
//! entry screen (mock state `payment.alter-cost-categories`).
//!
//! A cost category records "parallel allocation" (help.tallysolutions.com/cost-categories/, read
//! 2026-12-06), and the allocation selects the Cost Category, then the centres and the amount of
//! each (help.tallysolutions.com/allocate-payments-to-cost-centre/, read 2026-12-06). The engine
//! checks that each category's parts add up to the line (`ledgerly-model` `validate.rs`,
//! `check_cost`). So an altered line's parts open with their categories, and a part keeps its
//! category.
//!
//! Provenance (`derived`): the cost centres sample (ledgerly-sample `cost_centres.rs`) with a second
//! category, Projects, and its centre Ozar pump house. A journal of 20-11-2026: Freight inward Dr
//! 6,500.00 against Cash, allocated Primary Cost Category: Pune 4,000.00, Nashik 2,500.00, and
//! Projects: Ozar pump house 6,500.00. Typed again as Pune 4,500.00 and Nashik 2,000.00, Primary
//! still adds up to 4,500 + 2,000 = 6,500.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_core::{
    Clock, CostCategoryId, CostCentreId, FinancialYear, Outcome, Paise, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, Books, CostAllocation, CostCategory, CostCentre, LedgerLine, Voucher,
    VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;

const PRIMARY: CostCategoryId = CostCategoryId(1);
const NASHIK: CostCentreId = CostCentreId(2);
const PUNE: CostCentreId = CostCentreId(3);
const PROJECTS: CostCategoryId = CostCategoryId(2);
const OZAR: CostCentreId = CostCentreId(5);

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn run(api: &mut Api, cmd: Command) -> ledgerly_api::CommandResult {
    match api.execute(cmd).unwrap() {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn part(category: CostCategoryId, centre: CostCentreId, rupees: i64) -> CostAllocation {
    CostAllocation {
        category,
        centre,
        amount: rs(rupees),
    }
}

/// The journal of 20-11-2026: Freight inward Dr 6,500.00 against Cash, allocated to both
/// categories.
fn freight_journal(books: &Books) -> Voucher {
    let named = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let line = |ledger, amount, cost: Vec<CostAllocation>| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: cost.into(),
        bank: None,
        ineligible_itc: None,
    };
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        series: None,
        date: time::macros::date!(2026 - 11 - 20),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "Freight for the Ozar order".to_owned().into(),
        ledger_lines: vec![
            line(
                named("Freight inward"),
                SignedAmount::dr(rs(6_500)),
                vec![
                    part(PRIMARY, PUNE, 4_000),
                    part(PRIMARY, NASHIK, 2_500),
                    part(PROJECTS, OZAR, 6_500),
                ],
            ),
            line(named("Cash"), SignedAmount::cr(rs(6_500)), Vec::new()),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: std::collections::BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

/// The company and the journal allocated to both categories.
fn company(dir: &tempfile::TempDir) -> (Api, VoucherId) {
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
    let v = freight_journal(&books_of(&api));
    let id = run(&mut api, Command::PostVoucher(v)).posted.unwrap().id;
    (api, id)
}

fn opened(books: &Books, id: VoucherId) -> VoucherEntryScreen {
    match VoucherEntryScreen::alter(books, id, FinancialYear::april(2026).unwrap()) {
        Ok(Outcome::Value(screen)) => screen,
        Ok(Outcome::Unsupported(u)) => panic!("refused: {}", u.reason),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn a_line_on_two_cost_categories_opens_and_saves_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let (api, id) = company(&dir);
    let books = books_of(&api);
    let mut screen = opened(&books, id);
    screen.save(&books.masters);
    let sent = screen
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", screen.error_text()));
    assert_eq!(&sent, books.vouchers.get(&id).unwrap());
}

#[test]
fn each_part_keeps_its_category_when_the_parts_are_typed_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut api, id) = company(&dir);
    let books = books_of(&api);
    let mut screen = opened(&books, id);
    {
        let row = &mut screen.draft_mut().rows[0];
        "4500".clone_into(&mut row.cost[0].amount_text);
        "2000".clone_into(&mut row.cost[1].amount_text);
    }
    screen.save(&books.masters);
    let sent = screen
        .take_save_request()
        .unwrap_or_else(|| panic!("{:?}", screen.error_text()));
    assert_eq!(
        sent.ledger_lines[0].cost.to_vec(),
        vec![
            part(PRIMARY, PUNE, 4_500),
            part(PRIMARY, NASHIK, 2_000),
            part(PROJECTS, OZAR, 6_500),
        ]
    );
    run(&mut api, Command::AlterVoucher(sent));
}
