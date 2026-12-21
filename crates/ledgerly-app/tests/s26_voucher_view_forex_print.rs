//! S26: "Show Base & Foreign Currency for Total" is offered wherever a saved invoice whose party
//! owes a foreign amount is printed, not only from the entry screen. The help
//! (help.tallysolutions.com/create-and-print-a-sales-invoice-with-foreign-currency/, read
//! 2026-11-30) sets the option in the invoice's print configuration ("The Total Invoice Amount
//! appears in both the base currency and the foreign currency"), with no word of where the invoice
//! was opened from; a voucher opened from a report (the Day Book's drill) prints the same invoice.
//!
//! Seen failing (2026-11-30) before the voucher view offered the switch: the export invoice's
//! print card had `base_and_foreign_total` `None` after Ctrl+P, found when the mock's
//! `sales-invoice.print-forex` was captured from the Day Book ("no widget is named "Show base &
//! foreign currency for total"").
//!
//! Provenance: derived. The invoice is ten "PVC ball valve 50 mm" at `$10 @ 82` to Gulf Agro
//! Imports (outside India, under LUT): the party owes $100, so its line carries a foreign amount
//! and the switch is offered, off at first as on the entry screen. SI/0412 of the plain sample is
//! in rupees: no switch.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Clock, Decimal, FinancialYear, LedgerId, Outcome, Rate, VoucherId};
use ledgerly_model::{
    Address, BaseVoucherKind, ForexTarget, GstClassification, Ledger, NatureOfTransaction,
    PartyDetails, RegistrationType, Taxability,
};
use time::OffsetDateTime;
use time::macros::date;

fn path(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    path
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

fn ok<T: std::fmt::Debug>(what: &str, out: &Result<Outcome<T>, ledgerly_api::ApiError>) {
    assert!(matches!(out, Ok(Outcome::Value(_))), "{what}: {out:?}");
}

/// A party in the United Arab Emirates.
fn abroad() -> PartyDetails {
    PartyDetails {
        registration: RegistrationType::Overseas,
        gstin: None,
        pan: None,
        state: None,
        address: Address {
            lines: vec!["Dubai".to_owned()],
            country: "United Arab Emirates".to_owned(),
            ..Address::default()
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    }
}

/// The forex sample with Gulf Agro Imports outside India and the export invoice saved through the
/// item invoice screen's draft and the API's tax computation, as the screen saves it.
fn export_invoice() -> (Api, VoucherId) {
    let mut api =
        ledgerly_sample::forex::create_with_forex(&path("s26_vv_forex.ledgerly"), clock()).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let mut gulf = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == ledgerly_sample::forex::PARTY)
        .cloned()
        .unwrap();
    gulf.party = Some(abroad());
    ok("alter the party", &api.execute(Command::AlterLedger(gulf)));
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let export_sales = Ledger {
        gst: Some(GstClassification {
            hsn: None,
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
            nature: Some(NatureOfTransaction::ExportsLutBond),
            reverse_charge: false,
        }),
        id: LedgerId(next),
        name: "Export sales (LUT/Bond)".to_owned(),
        ..books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == "Export sales")
            .cloned()
            .unwrap()
    };
    ok(
        "create the export ledger",
        &api.execute(Command::CreateLedger(export_sales)),
    );
    let books = api.books().unwrap().value().unwrap().clone();
    let fy = FinancialYear::april(2026).unwrap();
    let sales = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales && t.active)
        .unwrap()
        .id;
    let Outcome::Value(mut s) =
        ItemInvoiceScreen::open(&books, sales, fy, date!(2026 - 11 - 20)).unwrap()
    else {
        panic!("the sales type is entered on the item invoice screen");
    };
    let m = &books.masters;
    fill(&mut s, m);
    let mut v = s.draft().build_voucher(m, fy).unwrap();
    let bills = s.draft().party_bills(m).unwrap();
    let Ok(Outcome::Value(gst)) = api.invoice_gst_with_bills(&v, &bills) else {
        panic!("the export invoice's tax is computed");
    };
    v.ledger_lines = gst.ledger_lines.into();
    v.rare
        .forex
        .retain(|f| matches!(f.target, ForexTarget::Item(_)));
    v.rare.forex.extend(gst.forex);
    v.gst = Some(Box::new(gst.stored));
    let Ok(Outcome::Value(done)) = api.execute(Command::PostVoucher(v)) else {
        panic!("the export invoice is saved");
    };
    let id = done.posted.unwrap().id;
    (api, id)
}

/// Types the invoice as a user would: the party, the export ledger, the shipping details and ten
/// valves at `$10 @ 82`.
fn fill(s: &mut ItemInvoiceScreen, m: &ledgerly_model::Masters) {
    s.set_party_text(ledgerly_sample::forex::PARTY);
    s.submit(m);
    s.set_account_text("Export sales (LUT/Bond)");
    s.submit(m);
    s.submit(m);
    "4411207".clone_into(&mut s.draft_mut().export.shipping_bill_no);
    s.submit(m);
    "18-11-2026".clone_into(&mut s.draft_mut().export.shipping_bill_date_text);
    s.submit(m);
    "INNSA1".clone_into(&mut s.draft_mut().export.port_code);
    s.submit(m);
    s.set_item_text(0, "PVC ball valve 50 mm");
    s.submit(m);
    "10".clone_into(&mut s.draft_mut().rows[0].qty_text);
    s.submit(m);
    "$10 @ 82".clone_into(&mut s.draft_mut().rows[0].rate_text);
    s.submit(m);
}

fn key(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

fn frame(ctx: &egui::Context, screen: &mut VoucherViewScreen, app: &mut AppCtx, input: RawInput) {
    let out = ctx.run_ui(input, |ui| {
        let action = screen.ui(ui, app);
        assert!(matches!(action, ScreenAction::Stay));
    });
    out.drop_without_applying_deltas();
}

/// Ctrl+P on voucher `id` opened from a report; returns the print card's switch once the
/// preview is shown.
fn switch_after_print(api: Api, id: VoucherId) -> Option<bool> {
    let books = api.books().unwrap().value().unwrap().clone();
    let mut app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let ctx = egui::Context::default();
    let mut screen = VoucherViewScreen::new(id);
    frame(&ctx, &mut screen, &mut app, RawInput::default());
    frame(&ctx, &mut screen, &mut app, key(Key::P, Modifiers::COMMAND));
    for _ in 0..6000 {
        if screen.print_preview().is_some() {
            return screen.print_form_mut().base_and_foreign_total;
        }
        frame(&ctx, &mut screen, &mut app, RawInput::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the preview did not open within the bound");
}

#[test]
fn printing_a_saved_export_invoice_from_a_report_offers_the_base_and_foreign_total_switch() {
    let (api, id) = export_invoice();
    assert_eq!(switch_after_print(api, id), Some(false));
}

#[test]
fn printing_a_rupee_invoice_from_a_report_offers_no_such_switch() {
    let api = ledgerly_sample::create(&path("s26_vv_rupees.ledgerly"), clock()).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let id = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .id;
    assert_eq!(switch_after_print(api, id), None);
}
