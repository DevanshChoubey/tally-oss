//! S23: the e-Invoice card's keys and forms on a sales invoice's voucher view: Alt+S types in an
//! IRN, Alt+Q cancels it, Alt+B saves Part B, Alt+J cancels the e-way bill and Alt+V records its
//! extension. Ctrl+A records, Ctrl+E saves the JSON, Esc closes the form.
//!
//! provenance: derived. The keys a state offers and the words are the mock's
//! `balance-sheet.voucher-irn-type`, `-irn-cancel`, `-ewb-partb`, `-ewb-cancel` and `-ewb-extend`
//! states (design/mock-v2/index.html, `edocKeys` and `edocForm`). The rules (an IRN is cancelled
//! only within 24 hours of its Ack Date; an e-way bill is extended only from 8 hours before to
//! 8 hours after its validity ends) are the API's, citing the IRP's and the portal's pages. The
//! fixture's clock stands at the UNIX epoch, 01-01-1970 05:30 IST, so an Ack at the epoch is
//! within 24 hours and one two days before it is not. `CnlRsn` 2 is "Data entry mistake" (the
//! IRP's Cancel IRN request).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use ledgerly_api::{Api, EDocStatus, EwbAnswer, EwbStatus};
use ledgerly_app::screens::report_view::edoc_form::EDocForm;
use ledgerly_app::screens::report_view::{EDocCardState, VoucherViewScreen, edoc_card_view};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Outcome, VoucherId};
use ledgerly_model::BaseVoucherKind;
use ledgerly_model::edoc::{
    EwbCancelReason, EwbExtendReason, IrnCancelReason, IrnDocument, IrnRecord, IrnSource,
};
use s23_fixture::{IRN, KA_BUYER, company_file, note_of, save_note};
use time::{OffsetDateTime, macros::date};

const EPOCH: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

fn books_of(worker: &ApiWorker) -> ledgerly_model::Books {
    let mut ticket = worker.run(|api: &mut Api| match api.books() {
        Ok(Outcome::Value(b)) => Some(b.clone()),
        Ok(Outcome::Unsupported(_)) | Err(_) => None,
    });
    let start = Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(books) = ticket.poll() {
            return books.unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no books");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn press(key: Key, modifiers: Modifiers) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..egui::RawInput::default()
    }
}

fn typed(text: &str) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Text(text.to_owned())],
        ..egui::RawInput::default()
    }
}

/// SI/0001 in a company the worker holds, after `prepare` ran on the API, and a screen showing it.
fn opened_with(
    prepare: impl FnOnce(&mut Api, VoucherId),
) -> (tempfile::TempDir, VoucherViewScreen, AppCtx, egui::Context) {
    opened_in(egui::Context::default(), prepare)
}

/// As [`opened_with`], drawn in `ctx`.
fn opened_in(
    ctx: egui::Context,
    prepare: impl FnOnce(&mut Api, VoucherId),
) -> (tempfile::TempDir, VoucherViewScreen, AppCtx, egui::Context) {
    let (dir, mut api) = company_file();
    let id = save_note(
        &mut api,
        "SI/0001",
        note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000),
    );
    prepare(&mut api, id);
    let worker = ApiWorker::spawn(api).unwrap();
    let books = books_of(&worker);
    let app = AppCtx {
        books: Some(books),
        api: Some(worker),
        lock_date: None,
        ai_tier: None,
        tr: ledgerly_app::i18n::Tr::default(),
    };
    let mut app = app;
    let mut view = VoucherViewScreen::new(id);
    frames_until(&mut view, &mut app, &ctx, None, "card read", |v| {
        v.edoc_view().is_some()
    });
    (dir, view, app, ctx)
}

/// Runs frames, the first with `input`, until `done`; returns the last frame's action.
fn frames_until(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    mut input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&VoucherViewScreen) -> bool,
) -> ScreenAction {
    let start = Instant::now();
    loop {
        let mut action = ScreenAction::Stay;
        let o = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            action = view.ui(ui, app);
        });
        o.drop_without_applying_deltas();
        if done(view) {
            return action;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}; note {:?}, card {:?}, form {:?}",
            view.edoc_note(),
            view.edoc_view(),
            view.edoc_form()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn frame(
    view: &mut VoucherViewScreen,
    app: &mut AppCtx,
    ctx: &egui::Context,
    input: egui::RawInput,
) -> ScreenAction {
    frames_until(view, app, ctx, Some(input), "one frame", |_| true)
}

fn irn_at(api: &mut Api, id: VoucherId, ack_at: OffsetDateTime) {
    match api
        .record_irn_manual(id, IRN, 112_610_000_002_315, ack_at)
        .unwrap()
    {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn ewb(api: &mut Api, id: VoucherId, valid_until: OffsetDateTime) {
    let answer = EwbAnswer {
        ewb_no: 191_008_688_443,
        generated_at: EPOCH,
        valid_until: Some(valid_until),
    };
    match api.record_ewb(id, &answer).unwrap() {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn keys(status: &EDocStatus) -> Vec<String> {
    edoc_card_view(status)
        .keys
        .into_iter()
        .map(|(key, _)| key)
        .collect()
}

fn record() -> IrnRecord {
    IrnRecord {
        irn: IRN.to_owned(),
        ack_no: 1,
        ack_at: EPOCH,
        signed_qr: None,
        source: IrnSource::Manual,
        document: IrnDocument {
            doc_type: "INV".to_owned(),
            doc_no: "SI/0001".to_owned(),
            doc_date: date!(2026 - 10 - 05),
            total: ledgerly_core::Paise::new(1),
            json: String::new(),
        },
        ewb: None,
    }
}

fn active_ewb() -> EwbStatus {
    EwbStatus {
        ewb_no: 191_008_688_443,
        generated_at: EPOCH,
        valid_until: Some(EPOCH),
        extensions: 0,
        cancelled_at: None,
    }
}

#[test]
fn the_card_offers_only_the_keys_its_state_allows() {
    assert_eq!(
        keys(&EDocStatus::default()),
        ["Alt+N", "Alt+S", "Alt+B", "Alt+W"]
    );
    let generated = EDocStatus {
        irn: Some(record()),
        ewb: Some(active_ewb()),
        ..EDocStatus::default()
    };
    assert_eq!(keys(&generated), ["Alt+Q", "Alt+J", "Alt+V"]);
    let without_ewb = EDocStatus {
        irn: Some(record()),
        ..EDocStatus::default()
    };
    assert_eq!(keys(&without_ewb), ["Alt+Q", "Alt+B", "Alt+W"]);
    let cancelled = EDocStatus {
        irn: Some(record()),
        irn_cancelled_at: Some(EPOCH),
        irn_cancel_reason: Some(IrnCancelReason::Duplicate),
        ..EDocStatus::default()
    };
    assert!(keys(&cancelled).is_empty(), "{:?}", keys(&cancelled));
    let actions: Vec<String> = edoc_card_view(&EDocStatus::default())
        .keys
        .into_iter()
        .map(|(_, action)| action)
        .collect();
    assert_eq!(
        actions,
        [
            "Record the IRP's answer from its response file",
            "Type in the IRN",
            "e-Way bill JSON with Part B",
            "Record the e-way bill from the portal's response file",
        ]
    );
}

#[test]
fn alt_s_types_in_an_irn_and_ctrl_a_records_it_from_inside_a_field() {
    let (_dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    frame(&mut view, &mut app, &ctx, press(Key::S, Modifiers::ALT));
    assert!(
        matches!(view.edoc_form(), Some(EDocForm::TypedIrn(_))),
        "{:?}",
        view.edoc_form()
    );
    // The IRN field has the focus: the typing goes there, Tab moves on.
    frame(&mut view, &mut app, &ctx, egui::RawInput::default());
    frame(&mut view, &mut app, &ctx, typed(IRN));
    frame(&mut view, &mut app, &ctx, press(Key::Tab, Modifiers::NONE));
    frame(&mut view, &mut app, &ctx, typed("112610000002315"));
    frame(&mut view, &mut app, &ctx, press(Key::Tab, Modifiers::NONE));
    frame(&mut view, &mut app, &ctx, typed("05-10-2026 15:18"));
    match view.edoc_form() {
        Some(EDocForm::TypedIrn(f)) => {
            assert_eq!(f.irn, IRN);
            assert_eq!(f.ack_no, "112610000002315");
            assert_eq!(f.ack_date, "05-10-2026 15:18");
        }
        other => panic!("{other:?}"),
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "recorded",
        |v| {
            v.edoc_view()
                .is_some_and(|c| c.state == EDocCardState::Generated)
        },
    );
    assert!(view.edoc_form().is_none(), "the form closes once recorded");
    let note = view.edoc_note().unwrap().text().to_owned();
    assert_eq!(
        note,
        "Recorded the IRN of SI/0001 as typed in. The invoice prints it and the Ack without a QR code."
    );
}

#[test]
fn a_form_that_cannot_be_read_stays_open_and_says_which_field() {
    let (_dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    frame(&mut view, &mut app, &ctx, press(Key::S, Modifiers::ALT));
    if let Some(EDocForm::TypedIrn(f)) = view.edoc_form_mut() {
        f.irn = IRN.to_owned();
        f.ack_no = "1".to_owned();
        f.ack_date = "2026-10-05 15:18".to_owned();
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "refused",
        |v| v.edoc_note().is_some(),
    );
    assert_eq!(
        view.edoc_note().unwrap().text(),
        "Not recorded: Ack Date is not a time as dd-mm-yyyy hh:mm. Nothing was recorded."
    );
    assert!(matches!(view.edoc_form(), Some(EDocForm::TypedIrn(_))));
}

#[test]
fn esc_closes_the_form_and_the_voucher_stays() {
    let (_dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    frame(&mut view, &mut app, &ctx, press(Key::B, Modifiers::ALT));
    assert!(matches!(view.edoc_form(), Some(EDocForm::PartB(_))));
    let action = frame(
        &mut view,
        &mut app,
        &ctx,
        press(Key::Escape, Modifiers::NONE),
    );
    assert!(view.edoc_form().is_none());
    assert!(matches!(action, ScreenAction::Stay));
}

#[test]
fn a_key_the_state_does_not_offer_opens_nothing() {
    let (_dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    for key in [Key::Q, Key::J, Key::V] {
        frame(&mut view, &mut app, &ctx, press(key, Modifiers::ALT));
        assert!(view.edoc_form().is_none(), "{key:?}");
    }
}

#[test]
fn alt_b_saves_the_e_way_bill_json_with_part_b_and_ctrl_e_does_not_export_the_e_invoice() {
    let (dir, mut view, mut app, ctx) = opened_with(|_, _| {});
    let out = dir.path().join("ewb-SI-0001.json");
    let target = out.clone();
    view.set_edoc_save_picker(Box::new(move |_| Some(target.clone())));
    frame(&mut view, &mut app, &ctx, press(Key::B, Modifiers::ALT));
    if let Some(EDocForm::PartB(f)) = view.edoc_form_mut() {
        f.distance = "142".to_owned();
        f.vehicle_no = "KA01AB1234".to_owned();
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::E, Modifiers::COMMAND)),
        "saved",
        |v| v.edoc_note().is_some(),
    );
    let note = view.edoc_note().unwrap().text().to_owned();
    assert!(
        note.starts_with("Saved the e-way bill JSON of SI/0001 to "),
        "{note}"
    );
    let json = std::fs::read_to_string(&out).unwrap();
    assert!(json.contains("billLists"), "{json}");
    assert!(json.contains("KA01AB1234"), "{json}");
    assert!(view.export_note().is_none(), "{:?}", view.export_note());
    assert!(matches!(view.edoc_form(), Some(EDocForm::PartB(_))));
}

#[test]
fn alt_q_saves_the_cancel_request_and_records_the_cancellation_within_24_hours() {
    let (dir, mut view, mut app, ctx) = opened_with(|api, id| irn_at(api, id, EPOCH));
    let out = dir.path().join("cancel-SI-0001.json");
    let target = out.clone();
    view.set_edoc_save_picker(Box::new(move |_| Some(target.clone())));
    frame(&mut view, &mut app, &ctx, press(Key::Q, Modifiers::ALT));
    if let Some(EDocForm::CancelIrn(f)) = view.edoc_form_mut() {
        f.reason = Some(IrnCancelReason::DataEntryMistake);
        f.remark = "Wrong rate on line 1".to_owned();
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::E, Modifiers::COMMAND)),
        "saved",
        |v| v.edoc_note().is_some(),
    );
    let json = std::fs::read_to_string(&out).unwrap();
    assert!(json.contains(r#""CnlRsn":"2""#), "{json}");
    assert!(json.contains("Wrong rate on line 1"), "{json}");
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "cancelled",
        |v| {
            v.edoc_view()
                .is_some_and(|c| c.state == EDocCardState::Cancelled)
        },
    );
    let card = view.edoc_view().unwrap();
    assert!(
        card.rows
            .iter()
            .any(|r| r.0 == "Reason" && r.1 == "Data entry mistake"),
        "{card:?}"
    );
    assert_eq!(
        view.edoc_note().unwrap().text(),
        "Recorded the IRN of SI/0001 as cancelled."
    );
}

#[test]
fn a_cancellation_after_24_hours_is_refused_and_the_form_stays_open() {
    let two_days_before = EPOCH - time::Duration::days(2);
    let (_dir, mut view, mut app, ctx) = opened_with(|api, id| irn_at(api, id, two_days_before));
    frame(&mut view, &mut app, &ctx, press(Key::Q, Modifiers::ALT));
    if let Some(EDocForm::CancelIrn(f)) = view.edoc_form_mut() {
        f.reason = Some(IrnCancelReason::Duplicate);
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "refused",
        |v| v.edoc_note().is_some(),
    );
    let note = view.edoc_note().unwrap().text().to_owned();
    assert!(note.starts_with("Not recorded: "), "{note}");
    assert!(note.contains("within 24 hours"), "{note}");
    assert!(matches!(view.edoc_form(), Some(EDocForm::CancelIrn(_))));
    assert_eq!(view.edoc_view().unwrap().state, EDocCardState::Generated);
}

#[test]
fn alt_j_records_the_e_way_bill_as_cancelled() {
    let (_dir, mut view, mut app, ctx) = opened_with(|api, id| {
        irn_at(api, id, EPOCH);
        ewb(api, id, EPOCH + time::Duration::days(1));
    });
    frame(&mut view, &mut app, &ctx, press(Key::J, Modifiers::ALT));
    if let Some(EDocForm::CancelEwb(f)) = view.edoc_form_mut() {
        f.reason = Some(EwbCancelReason::DataEntryMistake);
        f.remark = "Wrong vehicle number".to_owned();
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "cancelled",
        |v| {
            v.edoc_view().is_some_and(|c| {
                c.rows
                    .iter()
                    .any(|r| r.0 == "e-Way Bill No." && r.1.contains("cancelled"))
            })
        },
    );
    assert_eq!(
        view.edoc_note().unwrap().text(),
        "Recorded e-way bill 191008688443 of SI/0001 as cancelled."
    );
    // With the e-way bill cancelled, the IRN can be cancelled now.
    assert_eq!(view.edoc_view().unwrap().keys[0].0, "Alt+Q");
}

#[test]
fn alt_v_records_the_extension_the_portal_gave() {
    // Validity ends two hours after the clock: inside the 8-hour window.
    let ends = EPOCH + time::Duration::hours(2);
    let (_dir, mut view, mut app, ctx) = opened_with(|api, id| ewb(api, id, ends));
    frame(&mut view, &mut app, &ctx, press(Key::V, Modifiers::ALT));
    if let Some(EDocForm::ExtendEwb(f)) = view.edoc_form_mut() {
        f.reason = Some(EwbExtendReason::Transshipment);
        f.remark = "Truck changed at Hubballi".to_owned();
        f.from_place = "Hubballi".to_owned();
        f.remaining_km = "120".to_owned();
        // 02-01-1970 05:30 IST is a day after the clock.
        f.valid_until = "02-01-1970 05:30".to_owned();
    }
    frames_until(
        &mut view,
        &mut app,
        &ctx,
        Some(press(Key::A, Modifiers::COMMAND)),
        "extended",
        |v| {
            v.edoc_view()
                .is_some_and(|c| c.rows.iter().any(|r| r.0 == "Extended"))
        },
    );
    let card = view.edoc_view().unwrap();
    assert!(
        card.rows
            .iter()
            .any(|r| r.0 == "Valid until" && r.1 == "02-Jan-1970 05:30"),
        "{card:?}"
    );
    assert_eq!(
        view.edoc_note().unwrap().text(),
        "Recorded the extension of e-way bill 191008688443 of SI/0001 to 02-Jan-1970 05:30."
    );
}

#[test]
fn the_key_bar_names_the_form_keys_while_a_form_is_open() {
    let (_dir, mut view, mut app, ctx) = opened_with(|api, id| irn_at(api, id, EPOCH));
    frame(&mut view, &mut app, &ctx, press(Key::Q, Modifiers::ALT));
    let tr = ledgerly_app::i18n::Tr::default();
    let bar: Vec<(String, String)> = view
        .keys(&tr)
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect();
    let want: Vec<(String, String)> = [
        ("Ctrl+E", "Save request"),
        ("Ctrl+A", "Record"),
        ("Tab", "Next field"),
        ("Esc", "Close"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_owned(), b.to_owned()))
    .collect();
    assert_eq!(bar, want);
}

/// derived: a form opens under the card's records, below a short window's edge; the page scrolls
/// so its buttons are on screen (the mock's states show the form in view).
#[test]
fn an_opened_form_is_scrolled_into_a_short_window() {
    let accessible = egui::Context::default();
    accessible.enable_accesskit();
    let (_dir, mut view, mut app, ctx) = opened_in(accessible, |api, id| irn_at(api, id, EPOCH));
    let height = 400.0;
    let short = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, height),
        )),
        ..egui::RawInput::default()
    };
    frame(&mut view, &mut app, &ctx, short);
    frame(&mut view, &mut app, &ctx, press(Key::Q, Modifiers::ALT));
    // The scroll is animated: a second of frames lets it finish.
    for _ in 0..60 {
        frame(&mut view, &mut app, &ctx, egui::RawInput::default());
    }
    let output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let _ = view.ui(ui, &mut app);
    });
    // The pass's accessibility tree names each widget with its place on screen.
    let tree = output.platform_output.accesskit_update.clone().unwrap();
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Record as cancelled"))
        .and_then(|(_, n)| n.bounds())
        .unwrap_or_else(|| panic!("no Record as cancelled button among {names:?}"));
    output.drop_without_applying_deltas();
    let y = f64::midpoint(bounds.y0, bounds.y1);
    assert!(
        y > 0.0 && y < f64::from(height),
        "the form's button is at y {y}, off a window {height} high"
    );
}
