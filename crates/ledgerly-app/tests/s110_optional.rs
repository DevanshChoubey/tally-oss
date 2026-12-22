//! Round s110: Ctrl+L marks a voucher Optional on its entry screen and makes it regular again, and
//! Ctrl+Shift+T marks a payment, receipt or contra Post-Dated.
//!
//! Provenance (`derived`), read 2026-12-21: Ctrl+L marks a voucher optional, the same key on the
//! opened voucher makes it regular, and an optional voucher does not affect the books
//! (<https://help.tallysolutions.com/create-optional-voucher/>); a post-dated voucher affects the
//! books from its date
//! (<https://help.tallysolutions.com/tally-prime/banking-utilities/post-dated-cheque-managment-tally/>).
//! The figures are the sample company's (crates/ledgerly-sample/assets/godavari.toml), by hand:
//! Depreciation is debited 1,07,331.00 by JV/0031 on 31 October 2026 and 15,333.00 by JV/0032 on
//! 20 November, so it stands at 1,22,664.00 Dr on 30 November, and at 1,07,331.00 Dr without
//! JV/0032. PY/0302 of 18 October pays 47,200.00 from the bank and has its bank date.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::epaint::Shape;
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Command, LedgerClosing};
use ledgerly_app::i18n::Tr;
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, FinancialYear, LedgerId, Paise, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, VoucherStatus};
use time::OffsetDateTime;
use time::macros::date;

const OPTIONAL: (Key, Modifiers) = (Key::L, Modifiers::COMMAND);
const SAVE: (Key, Modifiers) = (Key::A, Modifiers::COMMAND);

/// Ctrl+Shift+T.
fn post_dated() -> (Key, Modifiers) {
    (Key::T, Modifiers::COMMAND | Modifiers::SHIFT)
}

fn fy() -> FinancialYear {
    FinancialYear::containing(date!(2026 - 04 - 01)).unwrap()
}

/// The sample company, its context and one egui context: the focus of a screen lives in it.
struct Desk {
    app: AppCtx,
    ctx: egui::Context,
}

impl Desk {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("s110_optional_{name}.ledgerly"));
        let _removed = std::fs::remove_file(&path);
        let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
        let books = api.books().unwrap().value().unwrap().clone();
        Desk {
            app: AppCtx {
                books: Some(books),
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
            ctx: egui::Context::default(),
        }
    }

    /// One frame of `screen` with `key` pressed: what it does and the texts it paints.
    fn frame(
        &mut self,
        screen: &mut dyn Screen,
        key: Option<(Key, Modifiers)>,
    ) -> (ScreenAction, Vec<String>) {
        // Pressed and let go: a key still down would make the next press of it a repeat, and a
        // held key does not turn a mark on and off.
        let events = key
            .into_iter()
            .flat_map(|(key, modifiers)| {
                [true, false].map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                })
            })
            .collect();
        let input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1400.0),
            )),
            ..RawInput::default()
        };
        let mut action = ScreenAction::Stay;
        let app = &mut self.app;
        let output = self.ctx.run_ui(input, |ui| action = screen.ui(ui, app));
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
        output.drop_without_applying_deltas();
        (action, texts)
    }

    /// Saves `screen` with Ctrl+A and waits until it closes, then reads the books again.
    fn save(&mut self, screen: &mut dyn Screen) {
        let start = Instant::now();
        let (mut action, mut texts) = self.frame(screen, Some(SAVE));
        while !matches!(action, ScreenAction::Pop) {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "never saved: {texts:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
            (action, texts) = self.frame(screen, None);
        }
        let books = self.ask(|api| api.books().unwrap().value().unwrap().clone());
        self.app.books = Some(books);
    }

    fn ask<R: Send + 'static>(&self, job: impl FnOnce(&mut Api) -> R + Send + 'static) -> R {
        let mut ticket = self.app.api.as_ref().unwrap().run(job);
        let start = Instant::now();
        loop {
            match ticket.poll() {
                Poll::Ready(answer) => return answer,
                Poll::Pending => {
                    assert!(start.elapsed() < Duration::from_secs(30), "no answer");
                    std::thread::sleep(Duration::from_millis(5));
                }
                Poll::Taken | Poll::Lost => panic!("the engine stopped"),
            }
        }
    }

    fn voucher(&self, number: &str) -> VoucherId {
        let books = self.app.books.as_ref().unwrap();
        books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some(number))
            .unwrap()
            .id
    }

    fn status(&self, id: VoucherId) -> VoucherStatus {
        let books = self.app.books.as_ref().unwrap();
        books.vouchers.get(&id).unwrap().status
    }

    fn altering(&self, id: VoucherId) -> VoucherEntryScreen {
        VoucherEntryScreen::alter(self.app.books.as_ref().unwrap(), id, fy())
            .unwrap()
            .value()
            .unwrap()
    }

    /// Depreciation's balance on 30 November 2026.
    fn depreciation(&self) -> LedgerClosing {
        let ledger: LedgerId = {
            let books = self.app.books.as_ref().unwrap();
            books
                .masters
                .ledgers
                .values()
                .find(|l| l.name == "Depreciation")
                .unwrap()
                .id
        };
        self.ask(move |api| {
            api.balance_on(ledger, date!(2026 - 11 - 30))
                .unwrap()
                .value()
                .unwrap()
        })
    }
}

fn collect(shape: &Shape, out: &mut Vec<String>) {
    match shape {
        Shape::Text(t) => out.push(t.galley.text().to_owned()),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
        Shape::Noop
        | Shape::Circle(_)
        | Shape::Ellipse(_)
        | Shape::LineSegment { .. }
        | Shape::Path(_)
        | Shape::Band(_)
        | Shape::Rect(_)
        | Shape::Mesh(_)
        | Shape::QuadraticBezier(_)
        | Shape::CubicBezier(_)
        | Shape::Callback(_) => {}
    }
}

fn says(texts: &[String], start: &str) -> bool {
    texts.iter().any(|t| t.starts_with(start))
}

fn hint(screen: &dyn Screen, key: &str) -> Option<String> {
    screen
        .keys(&Tr::default())
        .into_iter()
        .find(|h| h.keys == key)
        .map(|h| h.label.clone())
}

#[test]
fn an_optional_journal_leaves_the_balance_until_ctrl_l_makes_it_regular() {
    let mut desk = Desk::new("journal");
    let id = desk.voucher("JV/0032");
    let with_it = LedgerClosing::Balance(SignedAmount::dr(Paise::new(12_266_400)));
    assert_eq!(desk.depreciation(), with_it);

    let mut screen = desk.altering(id);
    let (_stay, before) = desk.frame(&mut screen, None);
    assert!(!says(&before, "Optional voucher."), "{before:?}");
    assert_eq!(hint(&screen, "Ctrl+L").as_deref(), Some("Mark optional"));
    let _marked = desk.frame(&mut screen, Some(OPTIONAL));
    assert_eq!(screen.draft().status, VoucherStatus::Optional);
    let (_stay, texts) = desk.frame(&mut screen, None);
    assert!(says(&texts, "Optional voucher."), "{texts:?}");
    assert_eq!(hint(&screen, "Ctrl+L").as_deref(), Some("Make regular"));
    desk.save(&mut screen);
    assert_eq!(desk.status(id), VoucherStatus::Optional);
    assert_eq!(
        desk.depreciation(),
        LedgerClosing::Balance(SignedAmount::dr(Paise::new(10_733_100)))
    );

    // The palette opens it for display; Ctrl+L there goes on to the entry screen.
    let mut view = VoucherViewScreen::new(id);
    let _shown = desk.frame(&mut view, None);
    let _asked = desk.frame(&mut view, Some(OPTIONAL));
    let mut again = match desk.frame(&mut view, None).0 {
        ScreenAction::Replace(screen) => screen,
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("Ctrl+L opens the optional voucher for alteration")
        }
    };
    let _shown = desk.frame(again.as_mut(), None);
    let _regular = desk.frame(again.as_mut(), Some(OPTIONAL));
    desk.save(again.as_mut());
    assert_eq!(desk.status(id), VoucherStatus::Regular);
    assert_eq!(desk.depreciation(), with_it);
}

#[test]
fn ctrl_l_does_nothing_on_the_view_of_a_regular_voucher() {
    let mut desk = Desk::new("view");
    let mut view = VoucherViewScreen::new(desk.voucher("JV/0032"));
    let _shown = desk.frame(&mut view, None);
    assert_eq!(hint(&view, "Ctrl+L"), None);
    let _pressed = desk.frame(&mut view, Some(OPTIONAL));
    assert!(matches!(desk.frame(&mut view, None).0, ScreenAction::Stay));
}

#[test]
fn a_payment_can_be_post_dated_and_a_journal_cannot() {
    let mut desk = Desk::new("payment");
    // The sample's books are locked to 31 October, and the payment is of 18 October.
    let _unlocked = desk.ask(|api| {
        api.execute(Command::LockPeriod(date!(2026 - 04 - 01)))
            .unwrap()
            .value()
            .unwrap()
    });
    let id = desk.voucher("PY/0302");
    let mut screen = desk.altering(id);
    let _shown = desk.frame(&mut screen, None);
    let _marked = desk.frame(&mut screen, Some(post_dated()));
    assert_eq!(screen.draft().status, VoucherStatus::PostDated);
    let (_stay, texts) = desk.frame(&mut screen, None);
    assert!(says(&texts, "Post-dated voucher."), "{texts:?}");
    // One voucher has one mark: Ctrl+L puts Optional in its place, and again takes it off.
    let _optional = desk.frame(&mut screen, Some(OPTIONAL));
    assert_eq!(screen.draft().status, VoucherStatus::Optional);
    let _regular = desk.frame(&mut screen, Some(OPTIONAL));
    assert_eq!(screen.draft().status, VoucherStatus::Regular);
    let _marked = desk.frame(&mut screen, Some(post_dated()));
    desk.save(&mut screen);
    assert_eq!(desk.status(id), VoucherStatus::PostDated);

    let mut journal = desk.altering(desk.voucher("JV/0032"));
    let _shown = desk.frame(&mut journal, None);
    assert_eq!(hint(&journal, "Ctrl+Shift+T"), None);
    let _pressed = desk.frame(&mut journal, Some(post_dated()));
    assert_eq!(journal.draft().status, VoucherStatus::Regular);
}

#[test]
fn an_invoice_takes_optional_and_not_post_dated() {
    let mut desk = Desk::new("invoice");
    let sales = {
        let books = desk.app.books.as_ref().unwrap();
        books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Sales)
            .unwrap()
            .id
    };
    let mut screen = ItemInvoiceScreen::open(
        desk.app.books.as_ref().unwrap(),
        sales,
        fy(),
        date!(2026 - 11 - 30),
    )
    .unwrap()
    .value()
    .unwrap();
    let _shown = desk.frame(&mut screen, None);
    let _pressed = desk.frame(&mut screen, Some(post_dated()));
    assert_eq!(screen.draft().status, VoucherStatus::Regular);
    let _marked = desk.frame(&mut screen, Some(OPTIONAL));
    assert_eq!(screen.draft().status, VoucherStatus::Optional);
    let (_stay, texts) = desk.frame(&mut screen, None);
    assert!(says(&texts, "Optional voucher."), "{texts:?}");
    assert_eq!(hint(&screen, "Ctrl+L").as_deref(), Some("Make regular"));
}
