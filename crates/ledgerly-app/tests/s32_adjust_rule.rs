//! Round s32: "Adjust rule" in Home's comparison of a possible double payment: rule D-02's own
//! settings (mock `home.adjust-rule`, `design/mock-v2/index.html`).
//!
//! Provenance (`derived`, from the mock): the comparison's footer has "Adjust rule" with Enter
//! (`proposal()`'s edit button); it opens "Rule D-02: possible double payment" with "Days apart,
//! at most" (1 to 366, 30 by default) and "Narration must match" (Yes by default), Save Ctrl+A and
//! Back Esc; the key bar reads Tab "Next field", Ctrl+A "Save", Esc "Back". Rule D-02 is our own
//! rule, so the mock is its only source. The pair below is 15 days apart (28 Oct to 12 Nov 2026,
//! counted by hand), so a window of 10 days no longer flags it.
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

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn keys_of(screen: &HomeScreen, app: &AppCtx) -> Vec<(String, String)> {
    screen
        .keys(&app.tr)
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect()
}

#[test]
fn enter_on_the_comparison_opens_the_rule_and_esc_goes_back() {
    let (_path, api) = flagged_pair("s32_app_adjust_rule_keys.ledgerly");
    let (mut screen, mut app) = compare_open(api);
    frame(
        &mut screen,
        &mut app,
        vec![key(Key::Enter, Modifiers::NONE)],
    );
    until(&mut screen, &mut app, "the rule to load", |s| {
        s.rule_open() && s.rule_days_text() == "30"
    });
    assert!(screen.rule_narration(), "Yes by default");
    assert_eq!(
        keys_of(&screen, &app),
        vec![
            ("Tab".to_owned(), "Next field".to_owned()),
            ("Ctrl+A".to_owned(), "Save".to_owned()),
            ("Esc".to_owned(), "Back".to_owned()),
        ]
    );
    frame(
        &mut screen,
        &mut app,
        vec![key(Key::Escape, Modifiers::NONE)],
    );
    assert!(!screen.rule_open());
    assert_eq!(screen.compare_open(), Some(0), "back on the comparison");
}

#[test]
fn ctrl_a_saves_the_rule_and_a_narrower_window_drops_the_pair() {
    let (path, api) = flagged_pair("s32_app_adjust_rule_save.ledgerly");
    let (mut screen, mut app) = compare_open(api);
    frame(
        &mut screen,
        &mut app,
        vec![key(Key::Enter, Modifiers::NONE)],
    );
    until(&mut screen, &mut app, "the rule to load", |s| {
        s.rule_days_text() == "30"
    });
    screen.set_rule_days("10");
    screen.set_rule_narration(false);
    frame(&mut screen, &mut app, vec![key(Key::A, Modifiers::CTRL)]);
    until(&mut screen, &mut app, "the rule to be saved", |s| {
        s.said().is_some()
    });
    assert_eq!(
        screen.said(),
        Some("Rule D-02 saved: within 10 days, narration need not match.")
    );
    assert!(!screen.rule_open());
    assert_eq!(screen.compare_open(), None);
    until(&mut screen, &mut app, "the refresh after saving", |s| {
        !s.is_loading()
    });
    screen.open_compare(0);
    assert_eq!(screen.compare_open(), None, "15 days apart is over 10");
    drop(app);
    let reopened = Api::open(&path).unwrap();
    assert_eq!(
        reopened.duplicate_rule().unwrap(),
        ledgerly_api::DuplicateRule {
            window_days: 10,
            match_narration: false,
        }
    );
}

#[test]
fn days_outside_1_to_366_are_refused_on_the_dialog_and_nothing_is_saved() {
    let (path, api) = flagged_pair("s32_app_adjust_rule_bad.ledgerly");
    let (mut screen, mut app) = compare_open(api);
    frame(
        &mut screen,
        &mut app,
        vec![key(Key::Enter, Modifiers::NONE)],
    );
    until(&mut screen, &mut app, "the rule to load", |s| {
        s.rule_days_text() == "30"
    });
    for bad in ["0", "367", "ten"] {
        screen.set_rule_days(bad);
        frame(&mut screen, &mut app, vec![key(Key::A, Modifiers::CTRL)]);
        assert_eq!(
            screen.rule_error_text(),
            Some("Days apart must be a whole number from 1 to 366."),
            "{bad}"
        );
        assert!(screen.rule_open(), "the dialog stays open");
    }
    drop(app);
    let reopened = Api::open(&path).unwrap();
    assert_eq!(reopened.duplicate_rule().unwrap().window_days, 30);
}
