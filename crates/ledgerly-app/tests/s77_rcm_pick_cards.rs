//! Round s77: the Stat Adjustment card (Alt+J) when a head has an Input and an Output ledger.
//!
//! Provenance: `derived`, as `s76_rcm_cards.rs`: GTA freight of 10,000.00 under reverse charge,
//! CGST 2.5% = 250.00 and SGST 2.5% = 250.00 for November (13/2017-CT(R) sl.1). The company here
//! keeps an Input and an Output ledger for each head, and the product has the user select the
//! ledgers of the debit ("Under By") and the credit ("Under To") side
//! (help.tallysolutions.com/india-gst-inward-supply-rcm-tally/, read 2026-12-20), so the card asks
//! for them and does not offer to fill the lines until they are chosen.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, Pos2, RawInput, Shape};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, Hsn, LedgerId, Outcome, Paise, Rate, SignedAmount, StateCode,
    VoucherId,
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

/// The sample company with GTA freight of 10,000.00 under reverse charge posted, and, with
/// `raised`, the November journal that raises its tax.
fn company(name: &str) -> (tempfile::TempDir, Books) {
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
    let tax = |id, name: &str, kind| Ledger {
        tax: Some(ledgerly_model::TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(LedgerId(id), name, ReservedGroup::DutiesAndTaxes)
    };
    let (cgst, sgst) = (next + 2, next + 3);
    let input_taxes = [
        tax(cgst, "Input CGST", ledgerly_model::TaxLedgerKind::Cgst),
        tax(sgst, "Input SGST", ledgerly_model::TaxLedgerKind::Sgst),
    ];
    for l in [party, gta].into_iter().chain(input_taxes) {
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
fn alt_j_asks_for_the_ledger_of_each_side_and_offers_no_fill_until_chosen() {
    let (dir, books) = company("a.ledgerly");
    let mut app = app_of(&dir, "a.ledgerly", books.clone());
    let mut s = open(&books, BaseVoucherKind::Journal, date!(2026 - 11 - 21));
    let mut run = Run::new();
    run.press(&mut s, &mut app, Key::J, Modifiers::ALT);
    run.until(
        &mut s,
        &mut app,
        "Several ledgers fit a head. Choose the ledger for each side before the lines are filled.",
    );
    // The engine's figures are there (250.00 owed), the questions are asked for CGST and SGST
    // on each side, the card does not say nothing is left, and there is no Fill button.
    assert!(run.has("250.00"), "{:?}", run.painted);
    assert!(run.has("CGST: debit ledger (input credit)"));
    assert!(run.has("CGST: credit ledger (liability)"));
    assert!(run.has("SGST or UTGST: debit ledger (input credit)"));
    assert!(run.has("SGST or UTGST: credit ledger (liability)"));
    assert!(!run.has("Fill the lines"));
    assert!(!run.has(
        "Nothing is left to raise for this month: the journals already raise all of the tax owed."
    ));
}
