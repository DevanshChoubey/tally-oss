//! Round s33: a saved voucher with TDS is altered with its tax worked out again
//! (`Api::tax_at_source_alteration`, `Api::apply_tax_at_source_altered`; mock state
//! `journal.alter-tds`).
//!
//! The product works TDS out on a bill when it is saved
//! (help.tallysolutions.com/tally/record-tds-on-expenses/, read 2026-11-29) and opens a saved
//! voucher in alteration mode (help.tallysolutions.com/edit-log-for-masters-transactions/, read
//! 2026-12-06). So an altered bill opens as it was typed, without the TDS line saving added, and
//! the tax is worked out again when it is saved. The bill's own saved amount is not one of the
//! year's earlier sums: it is the bill being altered.
//!
//! Provenance (`derived`): the TDS sample (ledgerly-sample `tds.rs`) has three bills to Deccan
//! Civil Contractors, a firm with a PAN, on Contract charges: 45,000.00 on 12-08-2026 (voucher 1,
//! its tax paid by the stat payment of 05-09-2026, voucher 2), 25,000.00 on 09-10-2026 (voucher 4)
//! and 40,000.00 on 04-11-2026 (voucher 5). Under the Income-tax Act 2025 s.393(1) Table Sl. 6(i)
//! (as cited in ledgerly-tds `pack.rs`) tax is deducted when one sum is above 30,000.00 or the
//! year's sums are above 1,00,000.00. Voucher 5 typed down to 20,000.00: the year is 45,000 +
//! 25,000 + 20,000 = 90,000.00 (its saved 40,000.00 left out), and 20,000.00 is not above
//! 30,000.00, so no tax is deducted and no TDS line is posted. Counting the saved 40,000.00 as
//! well would give 1,30,000.00, above the limit.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::tds::rules::DeductionStatus;
use ledgerly_api::tds::voucher::{TDS_WORKING_KEY, stored_tds_working};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{Books, Voucher};
use ledgerly_sample::tds::{CONTRACT_CHARGES, CONTRACTOR, TDS_ON_CONTRACTS};
use time::OffsetDateTime;

fn company(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::tds::create_tds(
        &dir.path().join("t.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn amount_on(v: &Voucher, ledger: ledgerly_core::LedgerId) -> Option<SignedAmount> {
    v.ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .map(|l| l.amount)
}

fn opened(api: &Api, id: VoucherId) -> Voucher {
    match api.tax_at_source_alteration(id).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

fn applied(api: &Api, v: Voucher) -> Voucher {
    match api.apply_tax_at_source_altered(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

#[test]
fn a_bill_with_tds_opens_as_typed_and_saves_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let stored = books_of(&api).vouchers.get(&VoucherId(5)).unwrap().clone();
    assert!(amount_on(&stored, TDS_ON_CONTRACTS).is_some());
    let draft = opened(&api, VoucherId(5));
    assert_eq!(draft.id, stored.id);
    assert_eq!(amount_on(&draft, TDS_ON_CONTRACTS), None);
    assert_eq!(
        amount_on(&draft, CONTRACTOR),
        Some(SignedAmount::cr(rs(40_000)))
    );
    assert_eq!(
        amount_on(&draft, CONTRACT_CHARGES),
        Some(SignedAmount::dr(rs(40_000)))
    );
    assert!(!draft.rare.extra.contains_key(TDS_WORKING_KEY));
    assert_eq!(applied(&api, draft), stored);
}

#[test]
fn an_altered_bill_leaves_its_own_saved_amount_out_of_the_year() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let mut draft = opened(&api, VoucherId(5));
    for line in &mut draft.ledger_lines {
        line.amount.amount = rs(20_000);
    }
    let v = applied(&api, draft);
    assert_eq!(v.id, VoucherId(5));
    assert_eq!(amount_on(&v, TDS_ON_CONTRACTS), None);
    assert_eq!(
        amount_on(&v, CONTRACTOR),
        Some(SignedAmount::cr(rs(20_000)))
    );
    let working = stored_tds_working(&v).unwrap().unwrap();
    assert_eq!(working.year_total, rs(90_000));
    assert_eq!(working.status, DeductionStatus::BelowThreshold);
    let out = api.execute(Command::AlterVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn a_bill_whose_tax_was_paid_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    match api.tax_at_source_alteration(VoucherId(1)).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("paid"), "{}", u.reason),
        Outcome::Value(_) => panic!("a bill whose tax was paid opened for alteration"),
    }
}

#[test]
fn a_bill_a_later_bill_to_the_party_counted_is_refused_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let later = books_of(&api)
        .vouchers
        .get(&VoucherId(5))
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned();
    match api.tax_at_source_alteration(VoucherId(4)).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains(&later), "{}", u.reason),
        Outcome::Value(_) => panic!("a bill a later bill counted opened for alteration"),
    }
}

fn frame(
    screen: &mut dyn ledgerly_app::Screen,
    app: &mut ledgerly_app::AppCtx,
) -> ledgerly_app::ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ledgerly_app::ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        action = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
    action
}

fn wait<T: Send + 'static>(mut ticket: ledgerly_app::worker::Ticket<T>) -> T {
    let start = std::time::Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(v) = ticket.poll() {
            return v;
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Frames the view opened with Enter until it hands over or settles on display.
fn hand_over(
    view: &mut ledgerly_app::screens::report_view::VoucherViewScreen,
    app: &mut ledgerly_app::AppCtx,
) -> Option<Box<dyn ledgerly_app::Screen>> {
    let start = std::time::Instant::now();
    loop {
        match frame(view, app) {
            ledgerly_app::ScreenAction::Replace(screen) => return Some(screen),
            ledgerly_app::ScreenAction::Stay => {
                if view.display_only().is_some() {
                    return None;
                }
            }
            ledgerly_app::ScreenAction::Push(_) | ledgerly_app::ScreenAction::Pop => {
                panic!("the view neither hands over nor stays")
            }
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn app_of(api: Api) -> (Books, ledgerly_app::AppCtx) {
    let books = books_of(&api);
    let app = ledgerly_app::AppCtx {
        books: Some(books.clone()),
        api: Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap()),
        ..ledgerly_app::AppCtx::default()
    };
    (books, app)
}

/// A bill entered on the journal screen (as a voucher, as the entry screen saves it): 21-11-2026,
/// Contract charges Dr and Deccan Civil Contractors Cr `rupees`, its TDS worked out as a save
/// does. The sample's own bills are stored as accounting invoices, which the entry screen does not
/// alter (PARITY-GAPS).
fn post_bill(api: &mut Api, rupees: i64) -> VoucherId {
    let books = books_of(api);
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == ledgerly_model::BaseVoucherKind::Journal)
        .unwrap()
        .id;
    let line = |ledger, amount| ledgerly_model::LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    };
    let v = Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: time::macros::date!(2026 - 11 - 21),
        status: ledgerly_model::VoucherStatus::Regular,
        mode: ledgerly_model::VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "Shed repairs, November bill".to_owned().into(),
        ledger_lines: vec![
            line(CONTRACT_CHARGES, SignedAmount::dr(rs(rupees))),
            line(CONTRACTOR, SignedAmount::cr(rs(rupees))),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    let Outcome::Value(v) = api.apply_tax_at_source(v).unwrap() else {
        panic!("the bill's TDS is worked out")
    };
    match api.execute(Command::PostVoucher(v)).unwrap() {
        Outcome::Value(r) => r.posted.unwrap().id,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

/// Provenance (`derived`, as in the header and the mock `journal.alter-tds`): the year's other
/// bills to the party are 45,000 + 25,000 + 40,000 = 1,10,000.00, so a bill of 20,000.00 on
/// 21-11-2026 brings the year to 1,30,000.00, above 1,00,000.00: 2% x 20,000.00 = 400.00. Typed
/// down to 10,000.00 with its saved 20,000.00 left out, the year is 1,20,000.00, still above the
/// limit, and every earlier bill already had its tax: 2% x 10,000.00 = 200.00, the party credited
/// 10,000 - 200 = 9,800.00.
#[test]
fn enter_on_a_bill_with_tds_opens_it_as_typed_and_ctrl_a_works_the_tax_out_again() {
    use ledgerly_app::screens::report_view::VoucherViewScreen;
    use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let id = post_bill(&mut api, 20_000);
    let (books, mut app) = app_of(api);
    let saved = books.vouchers.get(&id).unwrap();
    assert_eq!(
        amount_on(saved, TDS_ON_CONTRACTS),
        Some(SignedAmount::cr(rs(400)))
    );
    let number = saved.number.as_deref().unwrap().to_owned();
    let mut view = VoucherViewScreen::new(id).for_alteration();
    let Some(screen) = hand_over(&mut view, &mut app) else {
        panic!("display only: {:?}", view.display_only())
    };
    assert_eq!(
        screen.title(&ledgerly_app::i18n::Tr::default()),
        format!("Journal alteration {number}")
    );
    let worker = app.api.as_ref().unwrap();
    let typed = match wait(worker.run(move |api: &mut Api| api.tax_at_source_alteration(id))) {
        Ok(Outcome::Value(v)) => v,
        other => panic!("{other:?}"),
    };
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter_as_typed(&books, id, fy, &typed)
    else {
        panic!("the bill opens as typed")
    };
    // The draft holds the bill as typed: two lines, no TDS line.
    assert_eq!(
        screen
            .draft()
            .rows
            .iter()
            .filter(|r| r.ledger.is_some())
            .count(),
        2
    );
    screen.set_amount_text(0, "10000");
    screen.set_amount_text(1, "10000");
    screen.save(&books.masters);
    let sent = screen.take_save_request().unwrap();
    let reply = wait(ledgerly_app::shell::submit::send_alteration(worker, sent));
    assert!(
        matches!(reply, ledgerly_app::shell::submit::CommandReply::Booked(_)),
        "{reply:?}"
    );
    let after = wait(worker.run(|api: &mut Api| books_of(api)));
    let v = after.vouchers.get(&id).unwrap();
    assert_eq!(v.number.as_deref(), Some(number.as_str()));
    assert_eq!(
        amount_on(v, TDS_ON_CONTRACTS),
        Some(SignedAmount::cr(rs(200)))
    );
    assert_eq!(amount_on(v, CONTRACTOR), Some(SignedAmount::cr(rs(9_800))));
    assert_eq!(
        stored_tds_working(v).unwrap().unwrap().year_total,
        rs(120_000)
    );
    assert_eq!(after.vouchers.len(), books.vouchers.len());
}

#[test]
fn enter_on_a_bill_a_later_bill_counted_shows_it_for_display_and_says_why() {
    use ledgerly_app::screens::report_view::VoucherViewScreen;
    let dir = tempfile::tempdir().unwrap();
    let (books, mut app) = app_of(company(&dir));
    let later = books
        .vouchers
        .get(&VoucherId(5))
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned();
    let mut view = VoucherViewScreen::new(VoucherId(4)).for_alteration();
    assert!(hand_over(&mut view, &mut app).is_none());
    let why = view.display_only().unwrap();
    assert!(why.contains(&later), "{why}");
}

/// A journal of the TDS sample's type, as a voucher, with `lines`.
fn journal_with(api: &Api, date: time::Date, lines: Vec<ledgerly_model::LedgerLine>) -> Voucher {
    let books = books_of(api);
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == ledgerly_model::BaseVoucherKind::Journal)
        .unwrap()
        .id;
    Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date,
        status: ledgerly_model::VoucherStatus::Regular,
        mode: ledgerly_model::VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn plain_line(ledger: ledgerly_core::LedgerId, amount: SignedAmount) -> ledgerly_model::LedgerLine {
    ledgerly_model::LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}

fn posted(api: &mut Api, v: Voucher) -> Voucher {
    match api.execute(Command::PostVoucher(v)).unwrap() {
        Outcome::Value(r) => r.posted.unwrap(),
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

/// A voucher that carries no tax and feeds no year's total (a payment to the contractor, Dr the
/// party and Cr the bank, dated before the later bills with TDS) is altered as any voucher is: no
/// later bill was worked from it. Seen failing: it was refused naming the later bills.
#[test]
fn a_payment_to_the_party_with_no_tax_is_not_refused_for_the_later_bills() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let v = journal_with(
        &api,
        time::macros::date!(2026 - 10 - 01),
        vec![
            plain_line(CONTRACTOR, SignedAmount::dr(rs(5_000))),
            plain_line(ledgerly_sample::tds::BANK, SignedAmount::cr(rs(5_000))),
        ],
    );
    let mut saved = posted(&mut api, v);
    saved.narration = "Part payment, shed work".into();
    match api.apply_tax_at_source_altered(saved.clone()).unwrap() {
        Outcome::Value(v) => assert_eq!(v, saved),
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

/// A line typed on a TDS ledger that has no TDS details, as an imported voucher has it (round s86:
/// the import sets the ledger's type of duty and not its role). The engine adds no line for it, so
/// the voucher opens from the day book with the line as an ordinary one, and is saved altered.
/// `derived`: 500.00 paid in to the ledger, typed again as 700.00.
#[test]
fn a_voucher_with_a_typed_line_on_a_tds_ledger_without_details_opens_and_is_altered() {
    use ledgerly_app::screens::report_view::VoucherViewScreen;
    use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let mut imported = books_of(&api)
        .masters
        .ledgers
        .get(&TDS_ON_CONTRACTS)
        .unwrap()
        .clone();
    imported.id = ledgerly_core::LedgerId(900);
    "TDS from the old books".clone_into(&mut imported.name);
    match api.execute(Command::CreateLedger(imported)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
    let duty = books_of(&api)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "TDS from the old books")
        .unwrap()
        .id;
    let v = journal_with(
        &api,
        time::macros::date!(2026 - 10 - 01),
        vec![
            plain_line(duty, SignedAmount::dr(rs(500))),
            plain_line(ledgerly_sample::tds::BANK, SignedAmount::cr(rs(500))),
        ],
    );
    let saved = posted(&mut api, v);
    let id = saved.id;
    let typed = opened(&api, id);
    assert_eq!(typed, saved);
    let (books, mut app) = app_of(api);
    let mut view = VoucherViewScreen::new(id).for_alteration();
    assert!(
        hand_over(&mut view, &mut app).is_some(),
        "display only: {:?}",
        view.display_only()
    );
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let Ok(Outcome::Value(mut screen)) = VoucherEntryScreen::alter_as_typed(&books, id, fy, &typed)
    else {
        panic!("the voucher opens as typed")
    };
    screen.set_amount_text(0, "700");
    screen.set_amount_text(1, "700");
    screen.save(&books.masters);
    let sent = screen.take_save_request().unwrap();
    let worker = app.api.as_ref().unwrap();
    let reply = wait(ledgerly_app::shell::submit::send_alteration(worker, sent));
    assert!(
        matches!(reply, ledgerly_app::shell::submit::CommandReply::Booked(_)),
        "{reply:?}"
    );
    let after = wait(worker.run(|api: &mut Api| books_of(api)));
    let v = after.vouchers.get(&id).unwrap();
    assert_eq!(amount_on(v, duty), Some(SignedAmount::dr(rs(700))));
    assert_eq!(v.ledger_lines.len(), 2);
}

/// TCS on a scrap sale altered (`derived`): in the TCS variant of the sample
/// (`create_tds_with_tcs`) Mula Scrap Traders, a company with a PAN, buys scrap for 10,000.00 on
/// 21-11-2026. Scrap is 2% under the Income-tax Act 2025 s.394(1) Table Sl. 4 (as cited in
/// ledgerly-tds `pack.rs` and `s27_tcs_sale_card.rs`): 200.00, the buyer debited 10,200.00. The
/// sale opens as typed, the buyer at 10,000.00 and no TCS line; typed again as 20,000.00 it
/// collects 2% x 20,000.00 = 400.00, the buyer debited 20,400.00.
#[test]
fn a_scrap_sale_with_tcs_opens_as_typed_and_collects_on_the_new_amount() {
    use ledgerly_sample::tds::{SCRAP_BUYER, SCRAP_SALES, TCS_PAYABLE};
    let dir = tempfile::tempdir().unwrap();
    let mut api = ledgerly_sample::tds::create_tds_with_tcs(
        &dir.path().join("tcs.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let sale = journal_with(
        &api,
        time::macros::date!(2026 - 11 - 21),
        vec![
            plain_line(SCRAP_BUYER, SignedAmount::dr(rs(10_000))),
            plain_line(SCRAP_SALES, SignedAmount::cr(rs(10_000))),
        ],
    );
    let Outcome::Value(sale) = api.apply_tax_at_source(sale).unwrap() else {
        panic!("the sale's TCS is worked out")
    };
    let stored = posted(&mut api, sale);
    assert_eq!(
        amount_on(&stored, TCS_PAYABLE),
        Some(SignedAmount::cr(rs(200)))
    );
    assert_eq!(
        amount_on(&stored, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(10_200)))
    );
    let mut typed = opened(&api, stored.id);
    assert_eq!(amount_on(&typed, TCS_PAYABLE), None);
    assert_eq!(
        amount_on(&typed, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(10_000)))
    );
    assert_eq!(applied(&api, typed.clone()), stored);
    for line in &mut typed.ledger_lines {
        line.amount.amount = rs(20_000);
    }
    let v = applied(&api, typed);
    assert_eq!(amount_on(&v, TCS_PAYABLE), Some(SignedAmount::cr(rs(400))));
    assert_eq!(
        amount_on(&v, SCRAP_BUYER),
        Some(SignedAmount::dr(rs(20_400)))
    );
    let out = api.execute(Command::AlterVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn enter_on_the_sample_s_own_bill_saved_in_an_invoice_mode_opens_it_as_typed() {
    use ledgerly_app::screens::report_view::VoucherViewScreen;
    // Round s34: the TDS sample saves its journals with an invoice mode; the last of them,
    // JV/0005, which no later voucher counted and no stat payment covers, opened for display
    // only for its mode. It now opens on the entry screen as typed, the mode kept as saved.
    let dir = tempfile::tempdir().unwrap();
    let (books, mut app) = app_of(company(&dir));
    let number = books
        .vouchers
        .get(&VoucherId(5))
        .unwrap()
        .number
        .as_deref()
        .unwrap()
        .to_owned();
    let mut view = VoucherViewScreen::new(VoucherId(5)).for_alteration();
    let screen = hand_over(&mut view, &mut app)
        .unwrap_or_else(|| panic!("display only: {:?}", view.display_only()));
    assert_eq!(
        screen.title(&ledgerly_app::i18n::Tr::default()),
        format!("Journal alteration {number}")
    );
}

#[test]
fn the_sample_s_own_bill_saved_in_an_invoice_mode_saves_back_unchanged_with_its_mode() {
    use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let stored = books.vouchers.get(&VoucherId(5)).unwrap().clone();
    assert_ne!(stored.mode, ledgerly_model::VoucherMode::AsVoucher);
    let typed = opened(&api, VoucherId(5));
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let mut screen =
        match VoucherEntryScreen::alter_as_typed(&books, VoucherId(5), fy, &typed).unwrap() {
            Outcome::Value(s) => s,
            Outcome::Unsupported(u) => panic!("{}", u.reason),
        };
    screen.save(&books.masters);
    let sent = screen.take_save_request().unwrap();
    assert_eq!(sent.mode, stored.mode);
    assert_eq!(applied(&api, sent), stored);
}
