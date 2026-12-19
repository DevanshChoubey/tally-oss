//! Round s69: the TCS role form of a buyer asks the surcharge and permanent-establishment
//! answers a sale to a buyer outside India needs (mock `tds.tcs-role` and `tds.tcs-role-abroad`,
//! design/mock-v2/index.html `SCREENS.tds`). Before this round they were set only by the command
//! line, so a user of the app was refused with nowhere to answer.
//!
//! Provenance of the money: `derived` by hand from the repo's cited notes, not re-read for this
//! round. The sale is dated 21 Nov 2026, in 2026-27, the year the form names.
//!
//! - Scrap is 2% of the sale: Income-tax Act 2025 s.394(1) Table Sl. 4, as the header of
//!   `s27_tcs_sale_card.rs` cites it (read 2026-11-29): 2% x Rs 1,00,000 = Rs 2,000.00.
//! - A buyer outside India within the first surcharge threshold pays no surcharge, and the
//!   Health and Education Cess of 4% on the tax (Finance Act 2026 s.3(17), as `collect.rs` of
//!   `ledgerly-tds` cites it): 4% x 2,000.00 = 80.00.
//! - So 2,000.00 + 80.00 = 2,080.00 is credited to the TCS payable ledger, and the buyer is
//!   debited 1,00,000.00 + 2,080.00 = 1,02,080.00.
//!
//! The same sale in 2025-26 is 1% (1961 s.206C(1)(vi)) with 4% cess (Finance Act 2025 s.2(12)):
//! 1,000.00 + 40.00 = 1,040.00. It is not tried here because the sample's books begin on
//! 1 Apr 2026, so a form dated in 2025-26 would read quarters with no books.
//!
//! Not built or run when written: nothing here has been seen to compile, fail or pass.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::masters::TcsSurchargeAnswer;
use ledgerly_api::tds::rules::SurchargeBand;
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::tds::{TdsFeed, TdsScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Date, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{BaseVoucherKind, LedgerLine, Voucher, VoucherMode, VoucherStatus};
use ledgerly_sample::tds::{SCRAP_BUYER, SCRAP_SALES, TCS_PAYABLE};
use time::macros::{date, datetime};

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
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

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// The TCS variant of the TDS sample, made on 21 Nov 2026 at 10:00 IST, with the buyer Mula Scrap
/// Traders given an address in the United Arab Emirates.
fn file(name: &str) -> Api {
    let path = path(name);
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::tds::create_tds_with_tcs(
        &path,
        Clock::Fixed(datetime!(2026-11-21 04:30 UTC)),
    )
    .unwrap();
    let mut buyer = api
        .books()
        .unwrap()
        .value()
        .unwrap()
        .masters
        .ledgers
        .get(&SCRAP_BUYER)
        .unwrap()
        .clone();
    "United Arab Emirates".clone_into(&mut buyer.party.as_mut().unwrap().address.country);
    match api.execute(Command::AlterLedger(buyer)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("setup: altering the buyer's address: {u:?}"),
    }
    api
}

fn app(api: Api) -> AppCtx {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs frames until the screen has its figures; `events` go in one frame, then frames run until
/// the screen is settled again. Returns what the last frame painted.
fn settle(screen: &mut TdsScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 2400.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay = screen.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

fn ctrl(k: Key) -> Event {
    key(k, Modifiers::COMMAND)
}

fn down() -> Event {
    key(Key::ArrowDown, Modifiers::NONE)
}

/// Opens the TCS role form on Mula Scrap Traders.
fn open_buyer(s: &mut TdsScreen, app: &mut AppCtx) -> Vec<String> {
    settle(s, app, &[]);
    settle(s, app, &[key(Key::T, Modifiers::NONE)]);
    settle(s, app, &[key(Key::Num4, Modifiers::NONE)]);
    let TdsFeed::Ready(data) = s.feed() else {
        panic!("not ready")
    };
    let at = data
        .roles
        .iter()
        .position(|r| r.ledger == "Mula Scrap Traders")
        .unwrap();
    let mut events = vec![down(); at];
    events.push(key(Key::Enter, Modifiers::NONE));
    settle(s, app, &events)
}

/// Runs `job` on the worker and waits for its answer.
fn ask<R: Send + 'static>(app: &AppCtx, job: impl FnOnce(&mut Api) -> R + Send + 'static) -> R {
    let mut ticket = app.api.as_ref().unwrap().run(job);
    loop {
        match ticket.poll() {
            Poll::Ready(r) => break r,
            Poll::Pending => std::thread::sleep(Duration::from_millis(5)),
            Poll::Taken | Poll::Lost => panic!("no answer from the worker"),
        }
    }
}

/// A sale of scrap for Rs 1,00,000 to the buyer on `on`, with its TCS applied or the reason it is
/// not. The sale is not posted.
fn sale_with_tcs(api: &Api, on: Date) -> Outcome<Voucher> {
    let books = api.books().unwrap().value().unwrap().clone();
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let line = |ledger: LedgerId, amount: SignedAmount| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let lakh = Paise::new(10_000_000);
    let sale = Voucher {
        id: ledgerly_core::VoucherId(1),
        type_id,
        number: Some("1".to_owned().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: Some(SCRAP_BUYER),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(SCRAP_BUYER, SignedAmount::dr(lakh)),
            line(SCRAP_SALES, SignedAmount::cr(lakh)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    api.apply_tcs(sale).unwrap()
}

fn amount_on(v: &Voucher, ledger: LedgerId) -> SignedAmount {
    v.ledger_lines
        .iter()
        .find(|l| l.ledger == ledger)
        .unwrap()
        .amount
}

fn within(yes: bool) -> TcsSurchargeAnswer {
    TcsSurchargeAnswer {
        within_surcharge_threshold: yes,
        past_threshold: None,
    }
}

/// The saved surcharge answers of the buyer and its permanent-establishment answer.
type Saved = (
    BTreeMap<LedgerId, BTreeMap<i32, TcsSurchargeAnswer>>,
    BTreeMap<LedgerId, bool>,
);

fn saved(app: &AppCtx) -> Saved {
    ask(app, |api| {
        (
            api.tcs_surcharge_answers().unwrap(),
            api.tcs_permanent_establishments().unwrap(),
        )
    })
}

const HINT: &str = "Read only when the buyer's address is outside India: a sale to it is then \
                    collected with surcharge and 4% cess, and is refused until the surcharge \
                    answer for the year named is recorded here. Past the first threshold the \
                    band gives the surcharge. The statement file asks whether the buyer has a \
                    permanent establishment in India and is refused until that is answered. The \
                    answers of other years are kept; Not answered clears an answer.";

/// The form shows the questions, naming the financial year of the form's date, and asks the band
/// only once the year is answered "No".
#[test]
fn the_form_asks_the_questions_and_names_the_year() {
    let mut app = app(file("s69_form_asks.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    let painted = open_buyer(&mut s, &mut app);
    for text in [
        "Year's sums within the first surcharge threshold, 2026-27",
        "Permanent establishment in India",
        "Not answered",
        HINT,
    ] {
        assert!(has(&painted, text), "no \"{text}\" in {painted:?}");
    }
    let band = "Year's sums past the first threshold, 2026-27";
    assert!(!has(&painted, band), "the band is asked only after No");
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.tcs_surcharge, None);
    assert_eq!(f.pick.permanent_establishment, None);
    f.pick.tcs_surcharge = Some(within(false));
    let painted = settle(&mut s, &mut app, &[]);
    assert!(has(&painted, band), "no band list after No in {painted:?}");
}

/// A form opened in November 2026 is in 2026-27: its answers are stored under 2026, the answer of
/// 2025-26 is kept, the permanent-establishment answer is stored, and the sale that was refused
/// is worked out: 2,000.00 of tax and 80.00 of cess on Rs 1,00,000 of scrap (the header).
#[test]
fn saving_stores_the_answers_for_the_forms_year_and_the_sale_is_worked_out() {
    let mut api = file("s69_saving.ledgerly");
    let earlier = TcsSurchargeAnswer {
        within_surcharge_threshold: false,
        past_threshold: Some(SurchargeBand::Over50LakhTo1Crore),
    };
    assert_eq!(
        api.set_tcs_surcharge_answer(SCRAP_BUYER, 2025, Some(earlier))
            .unwrap(),
        Outcome::Value(())
    );
    let sale_date = date!(2026 - 11 - 21);
    let Outcome::Unsupported(u) = sale_with_tcs(&api, sale_date) else {
        panic!("a sale to a buyer outside India with no answer is refused")
    };
    assert!(u.reason.contains("TCS role form"), "{u:?}");
    let mut app = app(api);
    let mut s = TdsScreen::new(sale_date);
    let painted = open_buyer(&mut s, &mut app);
    assert!(
        has(
            &painted,
            "Year's sums within the first surcharge threshold, 2026-27"
        ),
        "{painted:?}"
    );
    let f = s.role_form_mut().unwrap();
    f.pick.tcs_surcharge = Some(within(true));
    f.pick.permanent_establishment = Some(false);
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("TCS role of Mula Scrap Traders saved."));
    let (years, establishments) = saved(&app);
    assert_eq!(
        years,
        BTreeMap::from([(
            SCRAP_BUYER,
            BTreeMap::from([(2025, earlier), (2026, within(true))])
        )])
    );
    assert_eq!(establishments, BTreeMap::from([(SCRAP_BUYER, false)]));
    let Outcome::Value(v) = ask(&app, move |api| sale_with_tcs(api, sale_date)) else {
        panic!("the answered sale is worked out")
    };
    assert_eq!(
        amount_on(&v, TCS_PAYABLE),
        SignedAmount::cr(Paise::new(208_000))
    );
    assert_eq!(
        amount_on(&v, SCRAP_BUYER),
        SignedAmount::dr(Paise::new(10_208_000))
    );
}

/// The saved answers show when the form opens; "Not answered" clears them, the answer of another
/// year is kept, and the sale is refused again.
#[test]
fn clearing_removes_the_answers_and_keeps_other_years() {
    let mut api = file("s69_clearing.ledgerly");
    let other = TcsSurchargeAnswer {
        within_surcharge_threshold: false,
        past_threshold: Some(SurchargeBand::Over1CroreTo2Crore),
    };
    for (year, answer) in [(2025, other), (2026, within(true))] {
        assert_eq!(
            api.set_tcs_surcharge_answer(SCRAP_BUYER, year, Some(answer))
                .unwrap(),
            Outcome::Value(())
        );
    }
    assert_eq!(
        api.set_tcs_permanent_establishment(SCRAP_BUYER, Some(true))
            .unwrap(),
        Outcome::Value(())
    );
    let sale_date = date!(2026 - 11 - 21);
    let mut app = app(api);
    let mut s = TdsScreen::new(sale_date);
    open_buyer(&mut s, &mut app);
    let f = s.role_form_mut().unwrap();
    assert_eq!(f.pick.tcs_surcharge, Some(within(true)));
    assert_eq!(f.pick.permanent_establishment, Some(true));
    f.pick.tcs_surcharge = None;
    f.pick.permanent_establishment = None;
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    assert_eq!(s.notice(), Some("TCS role of Mula Scrap Traders saved."));
    let (years, establishments) = saved(&app);
    assert_eq!(
        years,
        BTreeMap::from([(SCRAP_BUYER, BTreeMap::from([(2025, other)]))])
    );
    assert_eq!(establishments, BTreeMap::new());
    let refused = ask(&app, move |api| sale_with_tcs(api, sale_date));
    let Outcome::Unsupported(u) = refused else {
        panic!("a cleared answer is refused again")
    };
    assert!(u.reason.contains("TCS role form"), "{u:?}");
}

/// An answer the engine refuses is reported as such: the role is saved, the answer is not, and the
/// notice says so.
#[test]
fn a_refused_answer_is_reported_as_a_partly_saved_role() {
    let mut app = app(file("s69_partly.ledgerly"));
    let mut s = TdsScreen::new(date!(2026 - 11 - 21));
    open_buyer(&mut s, &mut app);
    // A band with "within the threshold" contradicts itself: the engine refuses it.
    s.role_form_mut().unwrap().pick.tcs_surcharge = Some(TcsSurchargeAnswer {
        within_surcharge_threshold: true,
        past_threshold: Some(SurchargeBand::Over50LakhTo1Crore),
    });
    settle(&mut s, &mut app, &[ctrl(Key::A)]);
    let notice = s.notice().unwrap().to_owned();
    assert!(notice.starts_with("Partly saved:"), "{notice}");
    assert!(notice.contains("past the first threshold"), "{notice}");
    assert_eq!(saved(&app), (BTreeMap::new(), BTreeMap::new()));
}
