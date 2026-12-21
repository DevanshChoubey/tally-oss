//! Round s110: the GSTINs of the company from the keyboard, and the words of a background job.
//!
//! provenance: derived. A voucher of a company with several GSTINs is not saved without one, so
//! its list needs a key: Alt+F3 takes the first when none is chosen, then the next, then the first
//! again. The Company details open three other screens, each with its own key. An answer worked
//! out on the company's thread is in the language on show.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, RawInput};
use ledgerly_app::i18n::{self, Catalog, Tr};
use ledgerly_app::screens::gstin_choice::GstinChoice;
use ledgerly_app::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::screens::setup::details::CompanyDetailsScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, Gstin, Outcome, gstin_check_character};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn alt(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    }
}

fn frame(ctx: &Context, s: &mut dyn Screen, app: &mut AppCtx, events: Vec<Event>) -> ScreenAction {
    let input = RawInput {
        events,
        ..RawInput::default()
    };
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        // A pass drawn again must not lose what the first one answered.
        let now = s.ui(ui, app);
        if !matches!(now, ScreenAction::Stay) {
            action = now;
        }
    });
    out.drop_without_applying_deltas();
    action
}

/// The sample company, with a worker over it.
fn sample() -> (tempfile::TempDir, Books, ApiWorker) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keys.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap();
    (dir, books, ApiWorker::spawn(api).unwrap())
}

/// `books` with a second GSTIN of the same PAN in another State.
fn with_second(mut books: Books) -> (Books, Gstin, Gstin) {
    let own = books.company.registrations[0].gstin.clone();
    let state = if own.as_str().starts_with("29") {
        "27"
    } else {
        "29"
    };
    let first14 = format!("{state}{}", &own.as_str()[2..14]);
    let check = gstin_check_character(&first14).unwrap();
    let other = Gstin::parse(&format!("{first14}{check}")).unwrap();
    let mut second = books.company.registrations[0].clone();
    second.gstin = other.clone();
    second.state = other.state().unwrap();
    books.company.registrations.push(second);
    (books, own, other)
}

#[test]
fn the_next_gstin_goes_round_and_one_gstin_is_never_chosen() {
    let (_dir, books, _worker) = sample();
    let mut one = GstinChoice::of(&books.company);
    one.choose_next();
    assert_eq!((one.is_offered(), one.chosen()), (false, None));
    let (books, own, other) = with_second(books);
    let mut two = GstinChoice::of(&books.company);
    for expected in [&own, &other, &own] {
        two.choose_next();
        assert_eq!(two.chosen(), Some(expected));
    }
}

#[test]
fn alt_f3_answers_the_gstin_an_invoice_asks_for() {
    let (_dir, books, _worker) = sample();
    let (books, own, _) = with_second(books);
    let sales = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let opened =
        ItemInvoiceScreen::open_in(&books, sales, fy, date!(2026 - 11 - 21), InvoiceMode::Item);
    let Ok(Outcome::Value(mut s)) = opened else {
        panic!("the invoice did not open");
    };
    let mut app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let ctx = Context::default();
    let _drawn = frame(&ctx, &mut s, &mut app, Vec::new());
    assert!(s.registration_mut().is_missing());
    let _pressed = frame(&ctx, &mut s, &mut app, vec![alt(Key::F3)]);
    assert_eq!(s.registration_mut().chosen(), Some(&own));
}

#[test]
fn the_company_details_open_their_three_screens_from_the_keyboard() {
    let (_dir, books, _worker) = sample();
    let mut app = AppCtx {
        books: Some(books),
        ..AppCtx::default()
    };
    let tr = Tr::default();
    for (key, title) in [
        (Key::S, "lan.title"),
        (Key::I, "invoice_print.title"),
        (Key::N, "gstins.title"),
    ] {
        let ctx = Context::default();
        let mut s = CompanyDetailsScreen::default();
        let _drawn = frame(&ctx, &mut s, &mut app, Vec::new());
        match frame(&ctx, &mut s, &mut app, vec![alt(key)]) {
            ScreenAction::Push(next) => assert_eq!(next.title(&tr), tr.t(title)),
            ScreenAction::Stay | ScreenAction::Replace(_) | ScreenAction::Pop => {
                panic!("Alt+{key:?} opened nothing")
            }
        }
    }
}

#[test]
fn a_job_on_the_companys_thread_answers_in_the_language_on_show() {
    let (_dir, _books, worker) = sample();
    let hi = Catalog::builtin().unwrap().tr("hi");
    i18n::set_current(&hi);
    let mut ticket = worker.run(|_| i18n::t("gstin_choice.missing"));
    i18n::set_current(&Tr::default());
    let start = Instant::now();
    let said = loop {
        match ticket.poll() {
            Poll::Ready(said) => break said,
            Poll::Pending => {
                assert!(start.elapsed() < Duration::from_secs(30), "no answer");
                std::thread::sleep(Duration::from_millis(5));
            }
            Poll::Taken | Poll::Lost => panic!("the worker stopped"),
        }
    };
    assert_eq!(said, "चुनें कि यह वाउचर कंपनी के किस GSTIN का है।");
}
