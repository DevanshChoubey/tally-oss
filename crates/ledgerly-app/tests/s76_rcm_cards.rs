//! Round s76: the Stat Adjustment card (Alt+J, journal) and the Stat Payment card (Ctrl+F,
//! payment) of the entry screen, as the mock's `journal.rcm-adjust*` and `payment.rcm-liability*`
//! show them (design/mock-v2/index.html, `rcmAdjustJournal`, `rcmPayment`).
//!
//! Provenance: `derived`. The sample company (Maharashtra) buys GTA freight (SAC 996791, 5%) of
//! 10,000.00 from an unregistered transporter in Maharashtra, supplied 18 Nov 2026, marked reverse
//! charge: intra-State, so CGST 2.5% = 250.00 and SGST 2.5% = 250.00 (13/2017-CT(R) sl.1; the
//! same figures as `ledgerly-api/tests/s68_rcm_documents.rs`). November is the return month, so
//! the liability is 250.00 each, 25,000 paise. The product's Stat Adjustment debits and credits
//! the same tax ledgers (help.tallysolutions.com/india-gst-inward-supply-rcm-tally/, read
//! 2026-12-20), so the journal has four lines and each side totals 500.00; the Stat Payment
//! (help.tallysolutions.com/tally-prime/india-gst/tax-payment, read 2026-12-20) pays the tax
//! ledgers from a bank, 250.00 each, and its Period From defaults to the previous month, so a
//! payment dated 5 Dec 2026 starts on November.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Shape};
use ledgerly_api::{Api, Command, RCM_ADJUSTMENT_KEY, RCM_PAYMENT_KEY};
use ledgerly_app::screens::voucher_entry::{EntryKind, LedgerRef, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{
    Clock, Decimal, DrCr, FinancialYear, Hsn, LedgerId, Month, Outcome, Paise, Rate, SignedAmount,
    StateCode, VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books,
    GstClassification, Ledger, LedgerLine, PartyDetails, RegistrationType, ReservedGroup,
    Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

fn texts(shapes: &[ClippedShape]) -> Vec<(String, Pos2)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, Pos2)>) {
        match shape {
            Shape::Text(t) => out.push((t.galley.text().to_owned(), t.pos)),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Band(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// Runs frames of one screen and keeps what the last frame painted.
struct Run {
    ctx: egui::Context,
    painted: Vec<(String, Pos2)>,
}

impl Run {
    fn new() -> Self {
        Run {
            ctx: egui::Context::default(),
            painted: Vec::new(),
        }
    }

    fn frame(&mut self, s: &mut VoucherEntryScreen, app: &mut AppCtx, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            events,
            ..RawInput::default()
        };
        let out = self.ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        });
        self.painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        std::thread::sleep(Duration::from_millis(5));
    }

    fn has(&self, text: &str) -> bool {
        self.painted.iter().any(|(p, _)| p == text)
    }

    fn press(
        &mut self,
        s: &mut VoucherEntryScreen,
        app: &mut AppCtx,
        key: Key,
        modifiers: Modifiers,
    ) {
        self.frame(s, app, Vec::new());
        self.frame(
            s,
            app,
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
        );
    }

    /// Frames until a frame paints `text`.
    fn until(&mut self, s: &mut VoucherEntryScreen, app: &mut AppCtx, text: &str) {
        for _ in 0..2000 {
            self.frame(s, app, Vec::new());
            if self.has(text) {
                return;
            }
        }
        panic!("the screen never painted {text:?}: {:?}", self.painted);
    }

    fn click(&mut self, s: &mut VoucherEntryScreen, app: &mut AppCtx, label: &str) {
        let at = self.painted.iter().find(|(p, _)| p == label).unwrap().1 + egui::vec2(4.0, 4.0);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(s, app, vec![Event::PointerMoved(at)]);
        self.frame(s, app, vec![button(true)]);
        self.frame(s, app, vec![button(false)]);
        for _ in 0..5 {
            self.frame(s, app, Vec::new());
        }
    }
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn group(kind: ReservedGroup) -> ledgerly_core::GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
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

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn by_name(books: &Books, name: &str) -> LedgerId {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

/// The sample company with GTA freight of 10,000.00 under reverse charge posted, and, with
/// `raised`, the November journal that raises its tax.
fn company(name: &str, raised: bool) -> (tempfile::TempDir, Books) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = ledgerly_sample::create(
        &dir.path().join(name),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let books = api.books().unwrap().value().unwrap();
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let next_voucher = books.vouchers.keys().map(|k| k.0).max().unwrap() + 1;
    let (deccan, freight) = (LedgerId(next), LedgerId(next + 1));
    let mut party = plain(deccan, "Deccan Roadways", ReservedGroup::SundryCreditors);
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let mh = StateCode::new(27).unwrap();
    party.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(mh),
        address: Address {
            lines: vec![
                "Gate 3, Sample Transport Nagar".to_owned(),
                "Pune".to_owned(),
            ],
            pincode: Some("411044".to_owned()),
            state: Some(mh),
            country: String::new(),
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut gta = plain(freight, "GTA freight", ReservedGroup::PurchaseAccounts);
    gta.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("996791").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
        nature: None,
        reverse_charge: true,
    });
    for l in [party, gta] {
        let _ = api.execute(Command::CreateLedger(l)).unwrap();
    }
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Purchase)
        .unwrap()
        .id;
    let mut v = Voucher {
        id: VoucherId(next_voucher),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 11 - 21),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(deccan),
        place_of_supply: Some(mh),
        reverse_charge: true,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(freight, SignedAmount::dr(Paise::new(1_000_000)))].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    v.rare.supply_date = Some(date!(2026 - 11 - 18));
    let Outcome::Value(built) = api.invoice_gst(&v).unwrap() else {
        panic!("the engine did not build the purchase")
    };
    let mut lines = built.ledger_lines;
    lines[0].bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: "DR/0457".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(1_000_000)),
    }]
    .into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(built.stored));
    let _ = api.execute(Command::PostVoucher(v)).unwrap();
    if raised {
        let books = api.books().unwrap().value().unwrap();
        let gstin = books.company.registrations[0].gstin.clone();
        let journal = api
            .rcm_journal(&gstin, 2026, Month::November)
            .unwrap()
            .value()
            .unwrap();
        let _ = api
            .execute(Command::PostVoucher(journal.draft.unwrap()))
            .unwrap();
    }
    let books = api.books().unwrap().value().unwrap();
    (dir, books)
}

/// The books run by a worker: the screen asks the engine through it. The company file is the
/// one `company` made, opened again.
fn app_of(dir: &tempfile::TempDir, name: &str, books: Books) -> AppCtx {
    let api = Api::open(&dir.path().join(name)).unwrap();
    AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn open(books: &Books, base: BaseVoucherKind, day: time::Date) -> VoucherEntryScreen {
    let id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base && t.active)
        .unwrap()
        .id;
    VoucherEntryScreen::open(books, id, fy(), day)
        .unwrap()
        .value()
        .unwrap()
}

#[test]
fn alt_j_opens_on_a_new_journal_only_and_fill_gives_the_drafts_lines_and_the_mark() {
    let (dir, books) = company("a.ledgerly", false);
    let mut app = app_of(&dir, "a.ledgerly", books.clone());
    // A payment ignores Alt+J, and a journal ignores Ctrl+F.
    let mut pay = open(&books, BaseVoucherKind::Payment, date!(2026 - 11 - 21));
    let mut run = Run::new();
    run.press(&mut pay, &mut app, Key::J, Modifiers::ALT);
    for _ in 0..60 {
        run.frame(&mut pay, &mut app, Vec::new());
    }
    assert!(!run.has("Reverse-charge tax"));
    let mut s = open(&books, BaseVoucherKind::Journal, date!(2026 - 11 - 21));
    let mut run = Run::new();
    run.press(&mut s, &mut app, Key::F, Modifiers::COMMAND);
    for _ in 0..60 {
        run.frame(&mut s, &mut app, Vec::new());
    }
    assert!(!run.has("Reverse-charge tax"));
    // Alt+J opens the card; the engine's figures are 250.00 owed and to raise.
    run.press(&mut s, &mut app, Key::J, Modifiers::ALT);
    run.until(&mut s, &mut app, "Fill the lines");
    assert!(run.has("250.00"), "{:?}", run.painted);
    run.click(&mut s, &mut app, "Fill the lines");
    let (cgst, sgst) = (by_name(&books, "CGST"), by_name(&books, "SGST"));
    let rows = &s.draft().rows;
    let shown: Vec<_> = rows
        .iter()
        .map(|r| {
            let LedgerRef::Chosen(id) = r.ledger.clone().unwrap() else {
                panic!("a pending ledger")
            };
            (id, r.side, r.amount_text.clone())
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            (cgst, DrCr::Dr, "250.00".to_owned()),
            (sgst, DrCr::Dr, "250.00".to_owned()),
            (cgst, DrCr::Cr, "250.00".to_owned()),
            (sgst, DrCr::Cr, "250.00".to_owned()),
        ]
    );
    // The built voucher carries the mark of November.
    s.save(&books.masters);
    let sent = s.take_save_request().unwrap();
    assert_eq!(
        sent.rare
            .extra
            .as_map()
            .get(RCM_ADJUSTMENT_KEY)
            .map(String::as_str),
        Some("2026-11")
    );
    // Switching the kind drops it: a memorandum is a journal-like kind that builds the same lines.
    s.draft_mut().kind = EntryKind::Memorandum;
    s.save(&books.masters);
    if let Some(other) = s.take_save_request() {
        assert_eq!(other.rare.extra.as_map().get(RCM_ADJUSTMENT_KEY), None);
    }
}

#[test]
fn ctrl_f_shows_what_is_due_and_fill_gives_the_tax_lines_and_the_payment_mark() {
    let (dir, books) = company("b.ledgerly", true);
    let mut app = app_of(&dir, "b.ledgerly", books.clone());
    let mut s = open(&books, BaseVoucherKind::Payment, date!(2026 - 12 - 05));
    let bank = by_name(&books, "Saptagiri Commercial Bank A/c");
    s.draft_mut().rows[0].ledger = Some(LedgerRef::Chosen(bank));
    "Saptagiri Commercial Bank A/c".clone_into(&mut s.draft_mut().rows[0].ledger_text);
    "05-12-2026".clone_into(&mut s.draft_mut().date_text);
    "neft".clone_into(&mut s.draft_mut().mode_text);
    let mut run = Run::new();
    run.press(&mut s, &mut app, Key::F, Modifiers::COMMAND);
    run.until(&mut s, &mut app, "Fill the lines");
    // Raised 250.00 each for November, none paid, 250.00 due each.
    assert!(run.has("250.00"), "{:?}", run.painted);
    run.click(&mut s, &mut app, "Fill the lines");
    let (cgst, sgst) = (by_name(&books, "CGST"), by_name(&books, "SGST"));
    let rows = &s.draft().rows;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].ledger, Some(LedgerRef::Chosen(bank)));
    assert_eq!(rows[1].ledger, Some(LedgerRef::Chosen(cgst)));
    assert_eq!(rows[1].amount_text, "250.00");
    assert_eq!(rows[2].ledger, Some(LedgerRef::Chosen(sgst)));
    assert_eq!(rows[2].amount_text, "250.00");
    s.save(&books.masters);
    let sent = s.take_save_request().unwrap();
    assert_eq!(
        sent.rare
            .extra
            .as_map()
            .get(RCM_PAYMENT_KEY)
            .map(String::as_str),
        Some("2026-11")
    );
    assert_eq!(sent.rare.extra.as_map().get(RCM_ADJUSTMENT_KEY), None);
}
