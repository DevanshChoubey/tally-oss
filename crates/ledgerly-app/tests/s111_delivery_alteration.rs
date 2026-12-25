//! Round s111: a sale's address of delivery and the particulars an e-invoice asks for survive an
//! alteration on the invoice screen.
//!
//! Provenance (`derived`): SI/0412 of the sample company, given an address of delivery. Nothing of it
//! is typed over, so what the alteration sends must hold each value as it was stored; an address
//! recorded before the particulars existed keeps its two values and gains none.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::{
    DELIVERY_ADDRESS_KEY, DELIVERY_GSTIN_KEY, DELIVERY_NAME_KEY, DELIVERY_PIN_KEY,
    DELIVERY_PLACE_KEY, DELIVERY_STATE_KEY,
};
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome, VoucherId};
use ledgerly_model::Voucher;
use time::OffsetDateTime;

const WHOLE: [(&str, &str); 6] = [
    (DELIVERY_ADDRESS_KEY, "4 Dock Road"),
    (DELIVERY_STATE_KEY, "27"),
    (DELIVERY_NAME_KEY, "Dock Traders"),
    (DELIVERY_PLACE_KEY, "Pune"),
    (DELIVERY_PIN_KEY, "411001"),
    (DELIVERY_GSTIN_KEY, "URP"),
];

/// The sample company with SI/0412 delivered to `address`, and the invoice's id.
fn sample(address: &[(&str, &str)]) -> (tempfile::TempDir, AppCtx, VoucherId) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let mut books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut v = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .clone();
    for (key, value) in address {
        v.rare.extra.insert((*key).to_owned(), (*value).to_owned());
    }
    let id = v.id;
    books.vouchers.insert(id, v);
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (dir, app, id)
}

fn save_now(screen: &mut ItemInvoiceScreen, app: &mut AppCtx) -> Voucher {
    let start = Instant::now();
    loop {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        let masters = app.books.as_ref().unwrap().masters.clone();
        assert_eq!(screen.alteration_refused(), None);
        if screen.save_enabled(&masters) {
            screen.save(&masters);
            if let Some(v) = screen.take_save_request() {
                return v;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "never saveable: {:?}",
            screen.error_text()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn an_alteration_keeps_the_address_of_delivery_as_it_was() {
    for address in [&WHOLE[..], &WHOLE[..2]] {
        let (_dir, mut app, id) = sample(address);
        let year = FinancialYear::april(2026).unwrap();
        let mut screen = match ItemInvoiceScreen::alter(app.books.as_ref().unwrap(), id, year) {
            Ok(Outcome::Value(screen)) => screen,
            other => panic!("it did not open: {:?}", other.map(|_| ())),
        };
        "Checked".clone_into(&mut screen.draft_mut().narration);
        let sent = save_now(&mut screen, &mut app);
        let kept: Vec<(&str, &str)> = WHOLE
            .iter()
            .filter_map(|(key, _)| Some((*key, &**sent.rare.extra.get(*key)?)))
            .collect();
        assert_eq!(kept, address);
    }
}
