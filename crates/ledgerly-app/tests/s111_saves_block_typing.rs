//! Round s111: a form whose save cannot be followed by an alteration of the same thing (a voucher,
//! a pre-close) or that has another form after it takes no typing while its save runs, so nothing
//! typed is lost when the form closes; a refusal leaves everything typed in it. And three forms
//! that go on taking it: a bank rule, the double payment rule and a bill of materials.
//!
//! provenance: derived. What is checked is which of the texts typed here are kept, not a worked
//! out amount. The worker is held while the save is asked for, so the typing falls in between.
//!
//! WIP: not compiled or run yet, and the screens are not changed yet.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, index and panic"
)]

mod s111_saves;

use egui::{Key, Modifiers};
use ledgerly_api::{Command, Password, TrackingSide};
use ledgerly_app::ScreenAction;
use ledgerly_app::screens::bank::BankScreen;
use ledgerly_app::screens::bom::BomScreen;
use ledgerly_app::screens::home::{HomeData, HomeScreen};
use ledgerly_app::screens::order_outstanding::{OrderFeed, OrderOutstandingScreen};
use ledgerly_app::screens::payroll::{
    PayMasterDraft, PayMasterKind, PayrollAlterScreen, PayrollScreen,
};
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::screens::security::{SecurityForm, SecurityScreen};
use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
use ledgerly_app::screens::tds::{TdsScreen, TdsTab};
use ledgerly_core::{Decimal, FinancialYear, Outcome, Qty, VoucherId};
use s111_saves::{CLOCK, Rig, rig, sample};
use time::macros::date;

fn payroll(kind: PayMasterKind) -> Rig<PayrollScreen> {
    let company =
        |path: &std::path::Path| ledgerly_sample::payroll::create_payroll(path, CLOCK).unwrap();
    let mut r = rig(
        company,
        PayrollScreen::creating(date!(2026 - 11 - 21), kind),
    );
    r.until("the masters", |s| !s.busy());
    r
}

fn group_name(s: &PayrollScreen) -> Option<&str> {
    match &s.masters().form()?.draft {
        PayMasterDraft::Group(d) => Some(&d.name),
        PayMasterDraft::Unit(_) | PayMasterDraft::Type(_) => None,
    }
}

#[test]
fn a_payroll_master_takes_no_typing_while_it_is_saved() {
    let mut r = payroll(PayMasterKind::Groups);
    r.frame(Vec::new());
    assert!(r.ctx.text_edit_focused(), "the name has the keyboard");
    r.text("Assembly");
    assert_eq!(group_name(&r.screen), Some("Assembly"));
    r.save_during(PayrollScreen::busy, |r| {
        r.text(" line");
        assert_eq!(group_name(&r.screen), Some("Assembly"));
        assert!(!r.takes_typing());
    });
    assert_eq!(r.screen.notice(), Some("Saved: Assembly"));
    assert!(r.screen.masters().form().is_none());
}

#[test]
fn a_refused_payroll_master_keeps_its_text_and_the_keyboard() {
    let mut r = payroll(PayMasterKind::Groups);
    r.frame(Vec::new());
    // The sample has a group of this name.
    r.text("Factory");
    r.save_during(PayrollScreen::busy, |r| r.text("s"));
    assert_eq!(group_name(&r.screen), Some("Factory"));
    r.frame(Vec::new());
    r.text(" 2");
    assert_eq!(group_name(&r.screen), Some("Factory 2"));
}

/// The TDS screen on `tab`.
fn tds(tab: Key) -> Rig<TdsScreen> {
    let company = |path: &std::path::Path| ledgerly_sample::tds::create_tds(path, CLOCK).unwrap();
    let mut r = rig(company, TdsScreen::new(date!(2026 - 11 - 21)));
    r.until("read", |s| !s.busy());
    r.press(tab, Modifiers::NONE);
    r.until("read", |s| !s.busy());
    r
}

fn type_payment(r: &mut Rig<TdsScreen>) {
    "NEFT".clone_into(&mut r.screen.form_mut().mode);
    r.until("the draft", |s| !s.busy());
    r.frame(Vec::new());
    r.until("the draft", |s| !s.busy());
    let form = r.screen.form_mut();
    "0510308".clone_into(&mut form.bsr);
    "00057".clone_into(&mut form.number);
    "21-11-2026".clone_into(&mut form.challan_date);
}

#[test]
fn a_stat_payment_takes_no_typing_while_it_is_posted_and_a_refusal_keeps_its_challan() {
    let mut r = tds(Key::Num2);
    assert_eq!(r.screen.tab(), TdsTab::Payment);
    type_payment(&mut r);
    // The period is locked meanwhile by another program, so the payment is refused.
    let locked = r.other.execute(Command::LockPeriod(date!(2026 - 11 - 30)));
    assert!(matches!(locked, Ok(Outcome::Value(_))), "{locked:?}");
    r.save_during(TdsScreen::busy, |r| assert!(!r.takes_typing()));
    let form = r.screen.form();
    let kept = (
        form.bsr.as_str(),
        form.number.as_str(),
        form.challan_date.as_str(),
    );
    assert_eq!(
        kept,
        ("0510308", "00057", "21-11-2026"),
        "{:?}",
        r.screen.notice()
    );
}

#[test]
fn a_posted_stat_payment_empties_its_challan() {
    let mut r = tds(Key::Num2);
    type_payment(&mut r);
    r.save(TdsScreen::busy);
    let notice = r.screen.notice().unwrap_or_default().to_owned();
    assert!(notice.contains("posted"), "{notice}");
    assert_eq!(r.screen.form().bsr, "");
}

#[test]
fn refused_deductor_details_stay_as_typed() {
    let mut r = tds(Key::Num5);
    assert_eq!(r.screen.tab(), TdsTab::Details);
    "Asha Kulkarni".clone_into(&mut r.screen.details_mut().name);
    // Not a TAN (four letters, five digits and a letter), so the save is refused.
    "TAN1".clone_into(&mut r.screen.details_mut().tan);
    r.save_during(TdsScreen::busy, |r| assert!(!r.takes_typing()));
    ledgerly_app::shell::submit::note_changed();
    r.frame(Vec::new());
    r.until("the reading after a change", |s| !s.busy());
    assert_eq!(
        r.screen.details().name,
        "Asha Kulkarni",
        "{:?}",
        r.screen.notice()
    );
}

#[test]
fn a_user_form_takes_no_typing_while_it_is_saved() {
    let company = |path: &std::path::Path| {
        let mut api = ledgerly_sample::create(path, CLOCK).unwrap();
        api.enable_security("Meera", &Password::new("admin-pass"))
            .unwrap();
        api
    };
    let mut r = rig(company, SecurityScreen::default());
    r.until("read", |s| !s.is_busy());
    r.screen.open_form(SecurityForm::CreateUser);
    r.frame(Vec::new());
    assert!(r.takes_typing(), "the form takes typing before");
    r.screen
        .type_user("Anil", "Data Entry", "anil-pass", "anil-pass");
    r.during(
        |r| r.press(Key::Enter, Modifiers::NONE),
        SecurityScreen::is_busy,
        |r| assert!(!r.takes_typing()),
    );
    assert_eq!(r.screen.form(), None, "{:?}", r.screen.error());
}

#[test]
fn a_payroll_voucher_takes_no_typing_while_its_alteration_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::payroll::create_payroll(&dir.path().join("p"), CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let fy = FinancialYear::april(2026).unwrap();
    let screen = books
        .vouchers
        .keys()
        .find_map(|id| PayrollAlterScreen::alter(&books, *id, fy).value())
        .unwrap();
    let company =
        |path: &std::path::Path| ledgerly_sample::payroll::create_payroll(path, CLOCK).unwrap();
    let mut r = rig(company, screen);
    for _ in 0..100 {
        r.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(r.takes_typing(), "the sheet takes typing before");
    let held = r.app.api.as_ref().unwrap().hold();
    r.press(Key::A, Modifiers::COMMAND);
    r.frame(Vec::new());
    assert!(!r.takes_typing());
    // Nor does Esc leave it with the save on its way.
    let left = matches!(
        r.frame(s111_saves::key(Key::Escape, Modifiers::NONE)),
        ScreenAction::Pop
    );
    assert!(!left);
    drop(held);
}

/// The sample with an order SO/1 of 10 hand sprayers for Kisan Seva Kendra; its id.
fn with_order(path: &std::path::Path) -> (ledgerly_api::Api, VoucherId) {
    let mut api = ledgerly_sample::create(path, CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let fy = FinancialYear::april(2026).unwrap();
    let opened = StockNoteScreen::open(&books, NoteKind::SalesOrder, fy, date!(2026 - 11 - 18));
    let mut order = opened.unwrap().value().unwrap();
    let mut ledgers = books.masters.ledgers.values();
    let party = ledgers.find(|l| l.name == "Kisan Seva Kendra").unwrap();
    order.draft.party = Some(party.id);
    party.name.clone_into(&mut order.draft.party_text);
    let mut items = books.masters.stock_items.values();
    let item = items.find(|i| i.name.starts_with("Hand sprayer")).unwrap();
    order.draft.rows[0] = NoteRow {
        item: Some(item.id),
        item_text: item.name.clone(),
        qty_text: "10".to_owned(),
        rate_text: "1080".to_owned(),
        order_text: "SO/1".to_owned(),
        ..NoteRow::default()
    };
    let voucher = order.draft.build(&books.masters, fy).unwrap();
    let posted = api
        .execute(Command::PostVoucher(voucher))
        .unwrap()
        .value()
        .unwrap();
    (api, posted.posted.unwrap().id)
}

/// A second save would close more of the order, so what is typed after the first is not taken.
#[test]
fn a_pre_close_takes_no_typing_while_it_is_saved() {
    let list = OrderOutstandingScreen::new(TrackingSide::Sales, date!(2026 - 11 - 23));
    let mut r = rig(|path| with_order(path).0, list);
    r.until("read", |s| matches!(s.feed(), OrderFeed::Rows(_)));
    r.press(Key::W, Modifiers::ALT);
    assert!(r.takes_typing(), "the panel takes typing before");
    let panel = r.screen.preclose_panel_mut().unwrap();
    "2".clone_into(&mut panel.rows[0].qty_text);
    "Season over".clone_into(&mut panel.rows[0].reason_text);
    let open = |s: &OrderOutstandingScreen| s.preclose_panel().is_some();
    r.save_during(open, |r| {
        assert!(!r.takes_typing());
        // Neither does Esc close it, nor Alt+W change the quantity.
        r.press(Key::W, Modifiers::ALT);
        r.press(Key::Escape, Modifiers::NONE);
        let panel = r.screen.preclose_panel().unwrap();
        assert_eq!(panel.rows[0].qty_text, "2");
    });
    r.until("read again", |s| matches!(s.feed(), OrderFeed::Rows(_)));
    let OrderFeed::Rows(rows) = r.screen.feed() else {
        panic!("no rows")
    };
    // 10 - 2 = 8 are left.
    assert_eq!(rows[0].pending, Qty(Decimal::from(8)));
}

#[test]
fn an_order_closed_from_its_voucher_takes_no_typing_while_it_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let (_api, id) = with_order(&dir.path().join("first"));
    let mut r = rig(|path| with_order(path).0, VoucherViewScreen::new(id));
    for _ in 0..50 {
        r.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    r.press(Key::W, Modifiers::ALT);
    assert!(r.takes_typing(), "the form takes typing before");
    let form = r.screen.preclose_form_mut().unwrap();
    "Not needed".clone_into(&mut form.reason);
    "23-11-2026".clone_into(&mut form.closed_on);
    let open = |s: &VoucherViewScreen| s.preclose_form().is_some();
    r.save_during(open, |r| {
        assert!(!r.takes_typing());
        r.press(Key::Escape, Modifiers::NONE);
        assert!(r.screen.preclose_form().is_some());
    });
}

/// The bank screen of the sample's first bank with a statement of one charge of Rs 10.
fn bank() -> Rig<BankScreen> {
    const STATEMENT: &str = ":20:S1\r\n:25:0123456789\r\n:60F:C261101INR1000,00\r\n\
        :61:261120D10,00NTRFNONREF//CHG\r\n:86:BANK CHARGES\r\n:62F:C261130INR990,00\r\n";
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(&dir.path().join("s"), CLOCK).unwrap();
    let books = api.books().unwrap().value().unwrap();
    let (id, name) = ledgerly_app::shell::navigate::bank_accounts(&books)[0].clone();
    let company = |path: &std::path::Path| {
        let mut api = ledgerly_sample::create(path, CLOCK).unwrap();
        let read = api.import_bank_statement(STATEMENT.as_bytes(), "generic-mt940", id);
        assert!(matches!(read, Ok(Outcome::Value(_))), "{read:?}");
        api
    };
    let mut r = rig(company, BankScreen::worker(name, id, date!(2026 - 11 - 30)));
    r.until("read", |s| !s.is_loading());
    r
}

#[test]
fn a_voucher_from_a_bank_line_takes_no_typing_while_it_is_saved() {
    let mut r = bank();
    r.screen.open_voucher_dialog().unwrap();
    r.frame(Vec::new());
    r.frame(Vec::new());
    assert!(r.takes_typing(), "the dialog takes typing before");
    r.screen.set_voucher_ledger("No such ledger");
    r.save_during(BankScreen::is_loading, |r| assert!(!r.takes_typing()));
    assert!(r.screen.voucher_error().is_some());
    assert_eq!(r.screen.voucher_ledger(), Some("No such ledger"));
}

#[test]
fn a_bank_rule_typed_while_another_is_added_or_removed_stays() {
    let mut r = bank();
    r.screen.open_rules();
    r.until("the rules", |s| !s.is_loading());
    let typed = |s: &mut BankScreen, pattern: &str| {
        s.set_rule_pattern(pattern);
        s.set_rule_ledger("Rent");
    };
    typed(&mut r.screen, "RENT*");
    r.during(
        |r| r.screen.add_rule(),
        BankScreen::is_loading,
        |r| typed(&mut r.screen, "LEASE*"),
    );
    assert_eq!(
        r.screen.rules_listed().len(),
        1,
        "{:?}",
        r.screen.rules_error()
    );
    // The first is removed: what is typed for the next stays then too.
    r.screen.remove_rule();
    r.until("removed", |s| !s.is_loading());
    assert_eq!(r.screen.rules_listed().len(), 0);
    r.screen.add_rule();
    r.until("added", |s| !s.is_loading());
    assert_eq!(r.screen.rules_error(), None);
    let listed = r.screen.rules_listed();
    assert!(listed[0].contains("LEASE*"), "{listed:?}");
}

/// The double payment rule's dialog over a comparison, its days saved while `later` is done.
fn saving_days(later: impl FnOnce(&mut Rig<HomeScreen>)) -> Rig<HomeScreen> {
    let company = |path: &std::path::Path| {
        let mut api = ledgerly_sample::create(path, CLOCK).unwrap();
        // The latest payment again, a day later: a pair the rule asks about.
        let books = api.books().unwrap().value().unwrap();
        let types = &books.masters.voucher_types;
        let paid = books.vouchers.values().filter(|v| {
            types[&v.type_id].base == ledgerly_model::BaseVoucherKind::Payment
                && v.party.is_some()
                && v.date > date!(2026 - 11 - 01)
        });
        let mut again = paid.max_by_key(|v| (v.date, v.id)).unwrap().clone();
        again.id = VoucherId(0);
        again.number = None;
        again.date = again.date.next_day().unwrap();
        let posted = api.execute(Command::PostVoucher(again)).unwrap();
        assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
        api
    };
    let mut r = rig(company, HomeScreen::new(HomeData::default()));
    r.until("home", |s| !s.is_loading() && !s.nudges().is_empty());
    r.screen.open_compare(0);
    assert_eq!(r.screen.compare_open(), Some(0), "no pair to compare");
    r.press(Key::Enter, Modifiers::NONE);
    r.until("the rule", |s| s.rule_days_text() == "30");
    r.screen.set_rule_days("10");
    let held = r.app.api.as_ref().unwrap().hold();
    r.press(Key::A, Modifiers::CTRL);
    r.frame(Vec::new());
    later(&mut r);
    drop(held);
    r.until("the save", |s| s.said().is_some());
    r
}

#[test]
fn days_typed_while_the_double_payment_rule_is_saved_stay_and_are_saved_next() {
    let mut r = saving_days(|r| {
        r.screen.set_rule_days("12");
        r.press(Key::A, Modifiers::CTRL);
        r.frame(Vec::new());
    });
    assert_eq!(
        r.stored(|api| api.duplicate_rule().unwrap().window_days),
        10
    );
    assert_eq!(r.screen.rule_days_text(), "12");
    assert_eq!(r.screen.rule_error_text(), None);
    r.press(Key::A, Modifiers::CTRL);
    r.until("the second save", |s| !s.rule_open());
    assert_eq!(
        r.stored(|api| api.duplicate_rule().unwrap().window_days),
        12
    );
}

/// Esc right after typing asks first; a save that came back in between took the question away.
#[test]
fn a_bill_of_materials_typed_in_while_it_is_saved_still_asks_before_it_is_left() {
    let mut r = sample(BomScreen::new());
    r.frame(Vec::new());
    r.frame(Vec::new());
    let books = r.app.books.clone().unwrap();
    let mut items = books.masters.stock_items.values().map(|i| i.name.clone());
    let (made, part) = (items.next().unwrap(), items.next().unwrap());
    let draft = &mut r.screen.draft;
    made.clone_into(&mut draft.item_text);
    draft.item = books.masters.stock_items.values().next().map(|i| i.id);
    "Standard".clone_into(&mut draft.name);
    "1".clone_into(&mut draft.unit_text);
    let row = &mut draft.rows[0];
    part.clone_into(&mut row.item_text);
    row.item = books.masters.stock_items.values().nth(1).map(|i| i.id);
    let godown = books.masters.godowns.values().next().unwrap();
    row.godown = Some(godown.id);
    godown.name.clone_into(&mut row.godown_text);
    "2".clone_into(&mut row.qty_text);
    r.save_during(BomScreen::is_saving, |r| {
        assert!(r.takes_typing());
        r.text("x");
    });
    assert!(
        matches!(
            r.screen.notice(),
            Some(ledgerly_app::screens::bom::BomNotice::Saved(_))
        ),
        "{:?}",
        r.screen.notice()
    );
    let first = r.frame(s111_saves::key(Key::Escape, Modifiers::NONE));
    assert!(!matches!(first, ScreenAction::Pop), "left without asking");
}
