//! Round s111: the GSTIN of a voucher made from bank lines, and of one filled by the reverse
//! charge, tax payment and input credit cards, is chosen by keyboard and kept by the saved voucher.
//!
//! Provenance: derived. Each registration is a distinct person that owes its own tax (CGST Act
//! s.25(4), <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25), so a tax
//! ledger's voucher records whose it is. Alt+F3 takes the company's GSTINs in turn. The second GSTIN
//! is of the sample company's PAN in another State. The freight of 10,000.00 from an unregistered
//! transporter in Maharashtra is taxed at 5% under reverse charge (13/2017-CT(R) sl.1), 250.00 of
//! each head, as in `s76_rcm_cards.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Shape};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::bank::BankScreen;
use ledgerly_app::screens::setup::registrations::GstRegistrationsScreen;
use ledgerly_app::screens::voucher_entry::{LedgerRef, VoucherEntryScreen};
use ledgerly_app::shell::navigate::{GST_KEY, bank_screen, screen_for_key};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, Gstin, Hsn, LedgerId, Month, Outcome, Paise, Rate, SignedAmount,
    StateCode, VoucherId, gstin_check_character,
};
use ledgerly_model::{
    BaseVoucherKind, Books, GstClassification, LedgerLine, PartyDetails, RegistrationType,
    Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const BANK: &str = "Saptagiri Commercial Bank A/c";
const NEXT_GSTIN: (Key, Modifiers) = (Key::F3, Modifiers::ALT);
const FILL: &str = "Fill the lines";

fn good<T: std::fmt::Debug, E: std::fmt::Debug>(answer: Result<Outcome<T>, E>) -> T {
    match answer {
        Ok(Outcome::Value(value)) => value,
        other => panic!("{other:?}"),
    }
}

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

/// A screen over the company, and what its last frame painted.
struct Desk {
    _dir: tempfile::TempDir,
    app: AppCtx,
    ctx: egui::Context,
    painted: Vec<(String, Pos2)>,
}

impl Desk {
    fn over(dir: tempfile::TempDir, api: Api) -> Self {
        Desk {
            _dir: dir,
            app: AppCtx {
                books: Some(good(api.books())),
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            ctx: egui::Context::default(),
            painted: Vec::new(),
        }
    }

    /// Draws one frame; the screen that takes this one's place, if one does.
    fn frame(&mut self, s: &mut dyn Screen, events: Vec<Event>) -> Option<Box<dyn Screen>> {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1280.0, 1000.0),
            )),
            events,
            ..RawInput::default()
        };
        let app = &mut self.app;
        let mut next = None;
        let out = self.ctx.run_ui(input, |ui| match s.ui(ui, app) {
            ScreenAction::Replace(screen) => next = Some(screen),
            ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {}
        });
        self.painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        std::thread::sleep(Duration::from_millis(5));
        next
    }

    fn press(
        &mut self,
        s: &mut dyn Screen,
        (key, modifiers): (Key, Modifiers),
    ) -> Option<Box<dyn Screen>> {
        self.frame(s, Vec::new());
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let next = self.frame(s, vec![event]);
        self.frame(s, Vec::new());
        next
    }

    fn type_text(&mut self, s: &mut dyn Screen, text: &str) {
        self.frame(s, vec![Event::Text(text.to_owned())]);
        self.frame(s, Vec::new());
    }

    fn at(&self, text: &str) -> Option<Pos2> {
        self.painted.iter().find(|(p, _)| p == text).map(|p| p.1)
    }

    fn until(&mut self, s: &mut dyn Screen, text: &str) {
        for _ in 0..3000 {
            self.frame(s, Vec::new());
            if self.at(text).is_some() {
                return;
            }
        }
        panic!("never painted {text:?}: {:?}", self.painted);
    }

    fn click(&mut self, s: &mut dyn Screen, text: &str, off: egui::Vec2) {
        self.until(s, text);
        let pos = self.at(text).unwrap() + off;
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(s, vec![Event::PointerMoved(pos)]);
        self.frame(s, vec![button(true)]);
        self.frame(s, vec![button(false)]);
        for _ in 0..5 {
            self.frame(s, Vec::new());
        }
    }

    /// The books as the worker holds them now.
    fn books(&self) -> Books {
        let worker = self.app.api.as_ref().unwrap();
        let mut ticket = worker.run(|api| good(api.books()));
        for _ in 0..3000 {
            match ticket.poll() {
                Poll::Ready(books) => return books,
                Poll::Pending => std::thread::sleep(Duration::from_millis(5)),
                Poll::Taken | Poll::Lost => panic!("the worker stopped"),
            }
        }
        panic!("no books");
    }
}

fn by_name(books: &Books, name: &str) -> LedgerId {
    let mut all = books.masters.ledgers.values();
    all.find(|l| l.name == name).unwrap().id
}

/// The sample company with a second GSTIN, in Karnataka, its own vouchers all recorded as the first
/// one's, and both GSTINs.
fn two(name: &str) -> (tempfile::TempDir, Api, Gstin, Gstin) {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = ledgerly_sample::create(&dir.path().join(name), clock).unwrap();
    let books = good(api.books());
    let own = books.company.registrations[0].gstin.clone();
    let first14 = format!("29{}", &own.as_str()[2..14]);
    let check = gstin_check_character(&first14).unwrap();
    let other = Gstin::parse(&format!("{first14}{check}")).unwrap();
    let start = books.company.fy_start;
    good(api.add_gst_registration(&other, start, false));
    // The sample is locked to 31 October; the vouchers before it are recorded too.
    let _locked = good(api.execute(Command::LockPeriod(start)));
    good(api.record_registration_between(&own, start, date!(2027 - 03 - 31)));
    (dir, api, own, other)
}

/// Posts the freight under reverse charge as a purchase of `own`, and with `raised` the journal
/// that raises its tax.
fn freight(api: &mut Api, own: &Gstin, raised: bool) {
    let books = good(api.books());
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mh = StateCode::new(27).unwrap();
    let mut party = books.masters.ledgers[&by_name(&books, "Kaveri Packaging Pvt Ltd")].clone();
    party.id = LedgerId(next);
    "Deccan Roadways".clone_into(&mut party.name);
    party.bill_wise = None;
    party.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        state: Some(mh),
        ..party.party.unwrap()
    });
    let mut gta = books.masters.ledgers[&by_name(&books, "Purchases")].clone();
    gta.id = LedgerId(next + 1);
    "GTA freight".clone_into(&mut gta.name);
    gta.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("996791").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
        nature: None,
        reverse_charge: true,
    });
    let (deccan, gta_id) = (party.id, gta.id);
    for l in [party, gta] {
        let _created = good(api.execute(Command::CreateLedger(l)));
    }
    let mut types = books.masters.voucher_types.values();
    let purchase = types.find(|t| t.base == BaseVoucherKind::Purchase).unwrap();
    let mut v = Voucher {
        id: VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1),
        type_id: purchase.id,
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
        ledger_lines: vec![LedgerLine {
            rare: ledgerly_model::LineRare::new(),
            ledger: gta_id,
            amount: SignedAmount::dr(Paise::new(1_000_000)),
            bills: Vec::new().into(),
            cost: Vec::new().into(),
        }]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    v.rare.supply_date = Some(date!(2026 - 11 - 18));
    v.rare.gst_registration = Some(own.clone());
    let built = good(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let _posted = good(api.execute(Command::PostVoucher(v)));
    if raised {
        let journal = good(api.rcm_journal(own, 2026, Month::November));
        let _posted = good(api.execute(Command::PostVoucher(journal.draft.unwrap())));
    }
}

/// Opens an entry screen of `base` on `day` as a user does.
fn entry(books: &Books, base: BaseVoucherKind, day: time::Date) -> VoucherEntryScreen {
    let mut types = books.masters.voucher_types.values();
    let id = types.find(|t| t.base == base && t.active).unwrap().id;
    let fy = FinancialYear::april(2026).unwrap();
    VoucherEntryScreen::open(books, id, fy, day)
        .unwrap()
        .value()
        .unwrap()
}

/// Saves the entry on screen; the voucher as the books keep it.
fn saved(desk: &Desk, s: &mut VoucherEntryScreen) -> Voucher {
    let books = desk.app.books.clone().unwrap();
    s.save(&books.masters);
    let Some(sent) = s.take_save_request() else {
        panic!("nothing was sent to be saved: {:?}", desk.painted);
    };
    let worker = desk.app.api.as_ref().unwrap();
    let known: Vec<VoucherId> = desk.books().vouchers.keys().copied().collect();
    let mut ticket = worker.run(move |api| good(api.execute(Command::PostVoucher(sent))));
    for _ in 0..3000 {
        if let Poll::Ready(_result) = ticket.poll() {
            let now = desk.books();
            let mut new = now.vouchers.values().filter(|v| !known.contains(&v.id));
            return new.next().unwrap().clone();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never saved");
}

/// The GSTINs that the vouchers of `desk` not in `before` record, and how many there are.
fn recorded(desk: &Desk, before: &Books) -> Vec<Option<Gstin>> {
    let now = desk.books();
    let new = now
        .vouchers
        .values()
        .filter(|v| !before.vouchers.contains_key(&v.id));
    new.map(|v| v.rare.gst_registration.clone()).collect()
}

/// The bank screen of the sample's statement, its keyboard on the first line waiting with no
/// suggestion.
fn bank_desk(name: &str) -> (Desk, BankScreen, Books, Gstin) {
    let (dir, api, _own, other) = two(name);
    let mut desk = Desk::over(dir, api);
    let books = desk.app.books.clone().unwrap();
    let mut s = bank_screen(&books, by_name(&books, BANK)).unwrap();
    // The canteen's line of 16 November is the first the sample leaves to be matched by hand.
    desk.until(&mut s, "UPI/ANNAPURNA CANTEEN/9922");
    for _ in 0..4 {
        desk.press(&mut s, (Key::J, Modifiers::NONE));
    }
    (desk, s, books, other)
}

const MAKE: (Key, Modifiers) = (Key::C, Modifiers::ALT);
const SAVE: (Key, Modifiers) = (Key::A, Modifiers::COMMAND);

#[test]
fn the_voucher_of_one_bank_line_keeps_the_gstin_chosen_by_key() {
    let (mut desk, mut s, before, other) = bank_desk("one.ledgerly");
    desk.press(&mut s, MAKE);
    assert!(s.voucher_dialog_open());
    desk.type_text(&mut s, "CGST");
    // A tax ledger with no GSTIN chosen is refused: the dialog stays open and nothing is saved.
    desk.press(&mut s, SAVE);
    for _ in 0..2000 {
        if s.voucher_error().is_some() {
            break;
        }
        desk.frame(&mut s, Vec::new());
    }
    assert!(s.voucher_dialog_open() && s.voucher_error().is_some());
    assert_eq!(recorded(&desk, &before), []);
    // The second GSTIN: the first press takes the first.
    desk.press(&mut s, NEXT_GSTIN);
    desk.press(&mut s, NEXT_GSTIN);
    desk.press(&mut s, SAVE);
    for _ in 0..2000 {
        if !s.voucher_dialog_open() {
            break;
        }
        desk.frame(&mut s, Vec::new());
    }
    assert_eq!(s.voucher_error(), None);
    assert_eq!(recorded(&desk, &before), [Some(other)]);
}

#[test]
fn the_vouchers_of_several_bank_lines_keep_the_gstin_chosen_by_key() {
    let (mut desk, mut s, before, other) = bank_desk("many.ledgerly");
    desk.press(&mut s, (Key::Space, Modifiers::NONE));
    desk.press(&mut s, (Key::J, Modifiers::NONE));
    desk.press(&mut s, (Key::Space, Modifiers::NONE));
    assert_eq!(s.marked_lines().len(), 2);
    desk.press(&mut s, MAKE);
    assert!(s.multi_dialog_open());
    desk.type_text(&mut s, "CGST");
    desk.press(&mut s, NEXT_GSTIN);
    desk.press(&mut s, NEXT_GSTIN);
    desk.press(&mut s, SAVE);
    for _ in 0..2000 {
        if !s.multi_dialog_open() {
            break;
        }
        desk.frame(&mut s, Vec::new());
    }
    assert_eq!(s.multi_error(), None);
    assert_eq!(recorded(&desk, &before), [Some(other.clone()), Some(other)]);
}

#[test]
fn the_reverse_charge_journal_asks_for_the_gstin_and_keeps_it() {
    let (dir, mut api, own, _other) = two("journal.ledgerly");
    freight(&mut api, &own, false);
    let mut desk = Desk::over(dir, api);
    let books = desk.app.books.clone().unwrap();
    let mut s = entry(&books, BaseVoucherKind::Journal, date!(2026 - 11 - 21));
    desk.press(&mut s, (Key::J, Modifiers::ALT));
    desk.until(
        &mut s,
        "Choose the GSTIN of this voucher first: each GSTIN owes its own reverse-charge tax.",
    );
    desk.press(&mut s, NEXT_GSTIN);
    desk.click(&mut s, FILL, egui::vec2(4.0, 4.0));
    // The lines are this GSTIN's tax, so the key does not change it any more.
    desk.press(&mut s, NEXT_GSTIN);
    let v = saved(&desk, &mut s);
    assert_eq!(v.rare.gst_registration, Some(own));
    let debit: i64 = v.ledger_lines[..2]
        .iter()
        .map(|l| l.amount.amount.get())
        .sum();
    assert_eq!((v.ledger_lines.len(), debit), (4, 50_000));
}

#[test]
fn the_payment_of_the_tax_keeps_the_gstin_chosen_by_key() {
    let (dir, mut api, own, _other) = two("payment.ledgerly");
    freight(&mut api, &own, true);
    let mut desk = Desk::over(dir, api);
    let books = desk.app.books.clone().unwrap();
    let mut s = entry(&books, BaseVoucherKind::Payment, date!(2026 - 12 - 05));
    let d = s.draft_mut();
    d.rows[0].ledger = Some(LedgerRef::Chosen(by_name(&books, BANK)));
    BANK.clone_into(&mut d.rows[0].ledger_text);
    "05-12-2026".clone_into(&mut d.date_text);
    "neft".clone_into(&mut d.mode_text);
    desk.press(&mut s, NEXT_GSTIN);
    desk.press(&mut s, (Key::F, Modifiers::COMMAND));
    desk.click(&mut s, FILL, egui::vec2(4.0, 4.0));
    let v = saved(&desk, &mut s);
    assert_eq!(v.rare.gst_registration, Some(own));
}

#[test]
fn the_input_credit_journal_keeps_the_gstin_chosen_by_key() {
    let (dir, api, own, _other) = two("credit.ledgerly");
    let mut desk = Desk::over(dir, api);
    let books = desk.app.books.clone().unwrap();
    let mut s = entry(&books, BaseVoucherKind::Journal, date!(2026 - 11 - 25));
    let inside = egui::vec2(4.0, 4.0);
    desk.press(&mut s, NEXT_GSTIN);
    desk.press(&mut s, (Key::J, Modifiers::ALT));
    desk.click(&mut s, "Input credit", inside);
    desk.until(&mut s, "Other ledger");
    // The only list still unanswered is the other ledger's.
    desk.click(&mut s, "Choose a ledger", inside);
    desk.click(&mut s, "Bank charges", inside);
    // The amount of integrated tax is typed beside its name.
    let at = desk.at("IGST").unwrap();
    for dx in [112.0, 120.0, 150.0, 200.0, 225.0] { for dy in [0.0, 6.0, 12.0, 16.0] {
        let pos = at + egui::vec2(dx, dy);
        let b = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        desk.frame(&mut s, vec![Event::PointerMoved(pos)]);
        let top = desk.ctx.layer_id_at(pos);
        desk.frame(&mut s, vec![b(true)]);
        let a = desk.ctx.memory(|m| m.focused());
        desk.frame(&mut s, vec![b(false)]);
        let c = desk.ctx.memory(|m| m.focused());
        eprintln!("ZZ {dx} {dy} {at:?} now {:?} {top:?} down {a:?} up {c:?} cur {:?}", desk.at("IGST"), desk.ctx.output(|o| o.cursor_icon));
        for _ in 0..4 { desk.frame(&mut s, vec![]); }
    }}
    desk.click(&mut s, "IGST", egui::vec2(150.0, 6.0));
    desk.type_text(&mut s, "1000");
    desk.click(&mut s, FILL, inside);
    let v = saved(&desk, &mut s);
    assert_eq!(v.rare.gst_registration, Some(own));
    let igst = by_name(&books, "IGST");
    let line = v.ledger_lines.iter().find(|l| l.ledger == igst).unwrap();
    assert_eq!(line.amount, SignedAmount::cr(Paise::new(100_000)));
}

#[test]
fn choosing_a_further_gstin_puts_the_keyboard_in_its_address() {
    let (dir, mut api, own, other) = two("address.ledgerly");
    let first14 = format!("33{}", &own.as_str()[2..14]);
    let check = gstin_check_character(&first14).unwrap();
    let third = Gstin::parse(&format!("{first14}{check}")).unwrap();
    good(api.add_gst_registration(&third, date!(2026 - 04 - 01), false));
    let mut desk = Desk::over(dir, api);
    let mut s = GstRegistrationsScreen::default();
    desk.until(&mut s, "Address of a further GSTIN");
    // Nothing is chosen yet, and a key that needs a choice says so.
    desk.press(&mut s, (Key::D, Modifiers::ALT));
    assert_eq!(s.removing(), None);
    desk.until(&mut s, "Choose a GSTIN");
    assert!(s.notice().is_some());
    desk.press(&mut s, (Key::Tab, Modifiers::NONE));
    desk.press(&mut s, (Key::Enter, Modifiers::NONE));
    desk.type_text(&mut s, "5 Dock Road");
    assert_eq!(s.further_mut().text.lines, "5 Dock Road");
    let company = &desk.app.books.as_ref().unwrap().company;
    let chosen = s.further_mut().of(company).unwrap().gstin.clone();
    assert_eq!(chosen, other);
    assert_eq!(s.new_mut().gstin, "");
}

#[test]
fn the_returns_of_a_composition_gstin_and_a_regular_one_lead_to_each_other() {
    // derived: CMP-08 is the statement of a person paying tax under s.10 (CGST Rules, rule 62), and
    // the other GSTIN's past GSTR-1 and GSTR-3B stay to be looked at, also once it is cancelled.
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = ledgerly_sample::create(&dir.path().join("kinds.ledgerly"), clock).unwrap();
    let company = good(api.books()).company;
    let own = company.registrations[0].gstin.clone();
    let first14 = format!("29{}", &own.as_str()[2..14]);
    let check = gstin_check_character(&first14).unwrap();
    let other = Gstin::parse(&format!("{first14}{check}")).unwrap();
    good(api.add_gst_registration(&other, company.fy_start, true));
    let mut desk = Desk::over(dir, api);
    let tr = ledgerly_app::i18n::Tr::default();
    let mut cmp08 = screen_for_key(GST_KEY, &desk.app).unwrap().unwrap();
    assert_eq!(cmp08.key_bar_name(&tr), "CMP-08");
    let mut regular = desk.press(cmp08.as_mut(), NEXT_GSTIN).unwrap();
    assert_ne!(regular.key_bar_name(&tr), "CMP-08");
    let subtitle = regular.subtitle(&tr).unwrap();
    assert!(subtitle.contains(own.as_str()), "{subtitle}");
    let back = desk.press(regular.as_mut(), NEXT_GSTIN).unwrap();
    assert_eq!(back.key_bar_name(&tr), "CMP-08");
    let subtitle = back.subtitle(&tr).unwrap();
    assert!(subtitle.contains(other.as_str()), "{subtitle}");
}
