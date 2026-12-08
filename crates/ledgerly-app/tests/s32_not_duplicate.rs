//! Round s32: "Not a duplicate" in Home's comparison of a possible double payment (rule D-02).
//!
//! Provenance (`derived`, from the mock, `design/mock-v2/index.html`, `home.nudge-open`): the
//! dialog's footer has "Investigate", "Adjust rule" and "Not a duplicate"; the key bar reads
//! Ctrl+A "Open both in day book", Alt+D "Not a duplicate", Esc "Close"; Alt+D closes the dialog
//! and says 'Marked "not a duplicate". Rule D-02 will skip this pair.' Rule D-02 is our own rule,
//! so the mock is its only source. The two payments below are worked out by hand to be a D-02
//! pair: same ledger, amount and narration, 15 days apart.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, ApiError, Command, CommandResult};
use ledgerly_app::screens::home::{HomeData, HomeScreen};
use ledgerly_app::screens::review::{Decision, ReviewScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Clock, CompanyId, Date, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const POWER: LedgerId = LedgerId(2);
const NARRATION: &str = "City Power, October bill";

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ledger(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(rs(1_000_000)),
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

fn payment(id: u64, number: &str, on: Date) -> Voucher {
    let type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(number.to_owned().into()),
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
        narration: NARRATION.to_owned().into(),
        ledger_lines: vec![
            line(POWER, SignedAmount::dr(rs(14_860))),
            line(CASH, SignedAmount::cr(rs(14_860))),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: Vec::new().into(),
        additional_costs: Vec::new().into(),
    }
}

fn committed(out: Result<Outcome<CommandResult>, ApiError>) {
    match out {
        Ok(Outcome::Value(_)) => {}
        other => panic!("expected a committed value, got {other:?}"),
    }
}

/// A company file holding PY/1 (28 Oct 2026) and PY/2 (12 Nov 2026), a D-02 pair.
fn flagged_pair(name: &str) -> (PathBuf, Api) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    for l in [
        ledger(CASH, "Cash", ReservedGroup::CashInHand),
        ledger(POWER, "Electricity", ReservedGroup::IndirectExpenses),
    ] {
        committed(api.execute(Command::CreateLedger(l)));
    }
    committed(api.execute(Command::PostVoucher(payment(
        1,
        "PY/1",
        date!(2026 - 10 - 28),
    ))));
    committed(api.execute(Command::PostVoucher(payment(
        2,
        "PY/2",
        date!(2026 - 11 - 12),
    ))));
    (path, api)
}

fn frame(screen: &mut HomeScreen, app: &mut AppCtx, events: Vec<Event>) {
    let ctx = egui::Context::default();
    ctx.run_ui(
        RawInput {
            events,
            ..RawInput::default()
        },
        |ui| {
            let _stay = screen.ui(ui, app);
        },
    )
    .drop_without_applying_deltas();
}

/// Runs frames until `done` holds; fails after ten seconds.
fn until(
    screen: &mut HomeScreen,
    app: &mut AppCtx,
    what: &str,
    done: impl Fn(&HomeScreen) -> bool,
) {
    let start = Instant::now();
    loop {
        frame(screen, app, Vec::new());
        if done(screen) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Home on `api`, refreshed, with the comparison of the one pair open.
fn compare_open(api: Api) -> (HomeScreen, AppCtx) {
    let mut app = AppCtx {
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut screen = HomeScreen::new(HomeData::default());
    screen.request_refresh(date!(2026 - 11 - 21));
    until(&mut screen, &mut app, "the pair to load", |s| {
        !s.is_loading()
    });
    screen.open_compare(0);
    assert_eq!(screen.compare_open(), Some(0));
    (screen, app)
}

fn alt_d() -> Event {
    Event::Key {
        key: Key::D,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn the_comparison_offers_alt_d_not_a_duplicate_in_its_key_bar() {
    let (_path, api) = flagged_pair("s32_app_not_duplicate_keys.ledgerly");
    let (screen, app) = compare_open(api);
    let keys: Vec<(String, String)> = screen
        .keys(&app.tr)
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect();
    assert_eq!(
        keys,
        vec![
            ("Ctrl+A".to_owned(), "Open both in day book".to_owned()),
            // Round s32: the mock's key bar gained Enter "Adjust rule" (`home.adjust-rule`).
            ("Enter".to_owned(), "Adjust rule".to_owned()),
            ("Alt+D".to_owned(), "Not a duplicate".to_owned()),
            ("Esc".to_owned(), "Close".to_owned()),
        ]
    );
}

#[test]
fn alt_d_records_the_pair_says_so_and_the_nudge_goes() {
    let (path, api) = flagged_pair("s32_app_not_duplicate.ledgerly");
    let (mut screen, mut app) = compare_open(api);
    frame(&mut screen, &mut app, vec![alt_d()]);
    assert_eq!(screen.compare_open(), None, "Alt+D closes the comparison");
    until(&mut screen, &mut app, "the decision to be said", |s| {
        s.said().is_some()
    });
    assert_eq!(
        screen.said(),
        Some("Marked \"not a duplicate\". Rule D-02 will skip this pair.")
    );
    until(
        &mut screen,
        &mut app,
        "the refresh after the decision",
        |s| !s.is_loading(),
    );
    screen.open_compare(0);
    assert_eq!(screen.compare_open(), None, "no pair is left to compare");
    // The decision is in the company file.
    drop(app);
    let reopened = Api::open(&path).unwrap();
    let left = reopened
        .home_nudges(date!(2026 - 11 - 21))
        .unwrap()
        .duplicates;
    assert_eq!(left, Outcome::Value(Vec::new()));
}

/// The Review queue on `worker`, once it has arrived.
fn review_queue(worker: &ApiWorker) -> ReviewScreen {
    let mut screen = ReviewScreen::default();
    screen.request_load();
    let start = Instant::now();
    while screen.panel().is_none() {
        screen.tick(Some(worker));
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the queue did not arrive"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    screen
}

#[test]
fn n_on_a_duplicate_in_the_review_queue_records_it_for_good() {
    // provenance: derived. The same decision as Home's Alt+D: once recorded, a fresh queue (a new
    // screen, as after closing and opening it) lists no D-02 row.
    let (_path, api) = flagged_pair("s32_review_not_duplicate.ledgerly");
    let worker = ApiWorker::spawn(api).unwrap();
    let mut screen = review_queue(&worker);
    let rows = &screen.panel().unwrap().rows;
    assert_eq!(rows.len(), 1, "{rows:?}");
    screen.decide(Decision::Reject, Some(&worker));
    let start = Instant::now();
    loop {
        screen.tick(Some(&worker));
        let fresh = review_queue(&worker);
        if fresh.panel().unwrap().rows.is_empty() {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the decision was not recorded"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_review_queues_key_card_says_what_n_does_for_each_kind_of_row() {
    // provenance: derived. Since round s32 N records a possible duplicate as not a duplicate
    // (`n_on_a_duplicate_in_the_review_queue_records_it_for_good`), while a bank match's rejection
    // is still for the session only (`w4_review.rs`), so the card must not say that the engine
    // keeps no record of any rejection. The mock's card reads "Reject, with an optional reason.
    // Nothing is posted." (index.html, `SCREENS.review`); the app has no reason field.
    assert_eq!(
        ledgerly_app::i18n::t("review.how.reject"),
        "Reject. Nothing is posted. A bank match comes back the next time the queue is opened; a \
         possible duplicate is recorded as not a duplicate."
    );
}
