//! Round s29, UX review F-23: keys typed right after Enter picks a ledger reach the amount.
//!
//! The release-build check (Xephyr, 2026-12-01) found that the digits typed straight after the
//! Enter that picks a ledger were lost: the amount field was empty. A typist does not wait for the
//! screen, so every key after Enter belongs to the field Enter moved to.
//!
//! Provenance: behaviour, `derived` from DESIGN.md section 4 (Enter moves to the next field) and
//! the keyboard-first rule that no keystroke is dropped. The fixture is round s15's
//! (`s15_bill_popup_focus.rs`): a payment from Cash, with Rent on line 2.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Date, FinancialYear, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, Ledger, Masters,
    NegativeStockPolicy, NumberingConfig, NumberingMethod, ReservedGroup, RestartPeriod,
    VoucherType,
};
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const RENT: LedgerId = LedgerId(5);
const PARTY: LedgerId = LedgerId(6);
const T_PAYMENT: VoucherTypeId = VoucherTypeId(2);
const T_JOURNAL: VoucherTypeId = VoucherTypeId(3);
const GROUP: GroupId = GroupId(1);
const CASH_GROUP: GroupId = GroupId(2);
const TODAY: Date = date!(2026 - 11 - 21);

fn ledger(id: LedgerId, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GROUP),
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
    }
}

/// S22: a payment's or receipt's account lists only cash and bank ledgers, so the fixture puts
/// `ledgers` under a reserved group (Cash-in-Hand, Bank Accounts) inside Current Assets, as in a
/// real company.
fn reserve(
    masters: &mut Masters,
    id: GroupId,
    name: &str,
    reserved: ReservedGroup,
    ledgers: &[LedgerId],
) {
    masters.groups.insert(
        id,
        Group {
            ineligible_itc: None,
            id,
            name: name.to_owned(),
            aliases: Vec::new(),
            parent: Some(GROUP),
            reserved: Some(reserved),
            nature: None,
            affects_gross_profit: false,
            tally: None,
        },
    );
    for ledger in ledgers {
        if let Some(l) = masters.ledgers.get_mut(ledger) {
            l.group = Some(id);
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one company's masters, written out field by field"
)]
fn books() -> Books {
    let mut masters = Masters::default();
    masters.groups.insert(
        GROUP,
        Group {
            ineligible_itc: None,
            id: GROUP,
            name: "Current Assets".to_owned(),
            aliases: Vec::new(),
            parent: None,
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            tally: None,
        },
    );
    let mut party = ledger(PARTY, "Vardhaman Logistics");
    party.bill_wise = Some(ledgerly_model::BillWiseConfig {
        default_credit_days: None,
    });
    for l in [ledger(CASH, "Cash"), ledger(RENT, "Rent"), party] {
        masters.ledgers.insert(l.id, l);
    }
    reserve(
        &mut masters,
        CASH_GROUP,
        "Cash-in-Hand",
        ReservedGroup::CashInHand,
        &[CASH],
    );
    masters.voucher_types.insert(
        T_PAYMENT,
        VoucherType {
            id: T_PAYMENT,
            name: "Payment".to_owned(),
            base: BaseVoucherKind::Payment,
            abbreviation: "Pay".to_owned(),
            numbering: NumberingConfig {
                method: NumberingMethod::Automatic,
                prevent_renumbering: false,
                prefix: String::new(),
                suffix: String::new(),
                width: 4,
                restart: RestartPeriod::Yearly,
                series: Vec::new(),
                start: 1,
                prefill_zero: true,
            },
            active: true,
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        },
    );
    masters.voucher_types.insert(
        T_JOURNAL,
        VoucherType {
            id: T_JOURNAL,
            name: "Journal".to_owned(),
            base: BaseVoucherKind::Journal,
            abbreviation: "Jrnl".to_owned(),
            numbering: NumberingConfig {
                method: NumberingMethod::Automatic,
                prevent_renumbering: false,
                prefix: String::new(),
                suffix: String::new(),
                width: 4,
                restart: RestartPeriod::Yearly,
                series: Vec::new(),
                start: 1,
                prefill_zero: true,
            },
            active: true,
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        },
    );
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: ledgerly_core::CompanyId(1),
            name: "Test Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Block,
            keyboard_preset: None,
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn open(b: &Books) -> VoucherEntryScreen {
    open_type(b, T_PAYMENT)
}

fn open_type(b: &Books, t: VoucherTypeId) -> VoucherEntryScreen {
    let fy = FinancialYear::april(2026).unwrap();
    match VoucherEntryScreen::open(b, t, fy, TODAY).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

/// One frame on a context that lives across calls, with `events` as the frame's input.
fn frame(ctx: &egui::Context, s: &mut VoucherEntryScreen, app: &mut AppCtx, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events,
        ..RawInput::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _stay = s.ui(ui, app);
    });
    out.drop_without_applying_deltas();
}

fn app(b: &Books) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        books_serial: 0,
        books_at: None,
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        opening: None,
        shared: None,
        joined: None,
    }
}

fn enter() -> Event {
    Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn text(t: &str) -> Event {
    Event::Text(t.to_owned())
}

/// Picks Cash for the account, then types "rent" in line 2's ledger, one key a frame.
fn to_rent(ctx: &egui::Context, s: &mut VoucherEntryScreen, app: &mut AppCtx) {
    for _ in 0..3 {
        frame(ctx, s, app, Vec::new());
    }
    for c in ["c", "a", "s", "h"] {
        frame(ctx, s, app, vec![text(c)]);
    }
    frame(ctx, s, app, vec![enter()]);
    for _ in 0..5 {
        frame(ctx, s, app, Vec::new());
    }
    for c in ["r", "e", "n", "t"] {
        frame(ctx, s, app, vec![text(c)]);
    }
    assert_eq!(s.draft().rows[1].ledger_text, "rent");
}

#[test]
fn digits_typed_a_frame_each_after_enter_reach_the_amount() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open(&b);
    to_rent(&ctx, &mut s, &mut app);
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    for c in ["1", "2", "3"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    frame(&ctx, &mut s, &mut app, Vec::new());
    assert_eq!(s.draft().rows[1].amount_text, "123");
}

#[test]
fn digits_in_the_same_frame_as_enter_reach_the_amount() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open(&b);
    to_rent(&ctx, &mut s, &mut app);
    frame(
        &ctx,
        &mut s,
        &mut app,
        vec![enter(), text("1"), text("2"), text("3")],
    );
    frame(&ctx, &mut s, &mut app, Vec::new());
    frame(&ctx, &mut s, &mut app, Vec::new());
    assert_eq!(s.draft().rows[1].amount_text, "123");
}

#[test]
fn digits_typed_after_the_screen_settles_reach_the_amount() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open(&b);
    to_rent(&ctx, &mut s, &mut app);
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    for _ in 0..5 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    for c in ["1", "2", "3"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    assert_eq!(s.draft().rows[1].amount_text, "123");
}

/// A journal's second line arrives with the amount that balances it (5000.00), selected: the
/// digits typed straight after Enter replace it (DESIGN.md section 4, the balancing figure is
/// offered and typing over it replaces it).
#[test]
fn digits_typed_after_enter_replace_the_balancing_amount() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open_type(&b, T_JOURNAL);
    for _ in 0..3 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    for c in ["r", "e", "n", "t"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    for _ in 0..5 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    for c in ["5", "0", "0", "0"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    for _ in 0..5 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    for c in ["c", "a", "s", "h"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    assert_eq!(s.draft().rows[0].amount_text, "5000.00");
    for c in ["3", "0", "0", "0"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    frame(&ctx, &mut s, &mut app, Vec::new());
    assert_eq!(s.draft().rows[1].amount_text, "3000");
}

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Esc sent straight after Enter acts once, after the field change: the voucher has an entry, so
/// Esc asks "discard?" (DESIGN.md section 4: the first Esc leaves the field or goes back). A key
/// replayed twice would answer its own question.
#[test]
fn esc_sent_with_enter_acts_once() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open(&b);
    to_rent(&ctx, &mut s, &mut app);
    frame(&ctx, &mut s, &mut app, vec![enter(), key(Key::Escape)]);
    for _ in 0..12 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    assert!(s.is_confirming_discard());
}

/// Text committed by an input method right after Enter reaches the next field like typed text.
#[test]
fn text_from_an_input_method_after_enter_reaches_the_amount() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open(&b);
    to_rent(&ctx, &mut s, &mut app);
    frame(
        &ctx,
        &mut s,
        &mut app,
        vec![
            enter(),
            Event::Ime(egui::ImeEvent::Commit("123".to_owned())),
        ],
    );
    for _ in 0..12 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    assert_eq!(s.draft().rows[1].amount_text, "123");
}

/// Keys typed while the engine is still reading the open bills (a large company, a busy computer)
/// reach the first bill once it is there (UX review F-23).
#[test]
fn digits_typed_while_the_open_bills_are_read_reach_the_first_bill() {
    let b = books();
    let mut app = app(&b);
    let ctx = egui::Context::default();
    let mut s = open(&b);
    to_rent(&ctx, &mut s, &mut app);
    s.set_ledger_text(1, "vardhaman");
    frame(&ctx, &mut s, &mut app, Vec::new());
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    for _ in 0..5 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    for c in ["1", "5", "0", "0"] {
        frame(&ctx, &mut s, &mut app, vec![text(c)]);
    }
    assert_eq!(s.draft().rows[1].amount_text, "1500");
    frame(&ctx, &mut s, &mut app, vec![enter()]);
    frame(&ctx, &mut s, &mut app, vec![text("7")]);
    for _ in 0..40 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    s.set_open_bills(
        PARTY,
        vec![ledgerly_api::OpenBill {
            ledger: PARTY,
            name: "VL/861".to_owned(),
            date: date!(2026 - 11 - 03),
            due: None,
            open: ledgerly_core::SignedAmount::cr(ledgerly_core::Paise::new(100_000)),
        }],
    );
    for _ in 0..5 {
        frame(&ctx, &mut s, &mut app, Vec::new());
    }
    assert!(
        s.draft().rows[1].bills[0].amount_text.contains('7'),
        "the first bill holds {:?}",
        s.draft().rows[1].bills[0].amount_text
    );
}
