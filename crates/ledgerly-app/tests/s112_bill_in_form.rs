//! Round s112: a bill the assistant read is taken into the ordinary purchase form and finished
//! there.
//!
//! provenance: derived. 100 lamps at 60.00 and 40.00 metres of cable at 125.00 less 20 per cent are
//! 6,000.00 + 4,000.00 = 10,000.00; with CGST and SGST of 900.00 each the bill is 11,800.00
//! (worked in `ledgerly-api/tests/s112_bill_items.rs`). The voucher the form saves is compared with
//! the one Accept posts from the same draft.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s112_fixture/mod.rs"]
mod s112_fixture;

use std::time::Duration;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Accepted, AiActivityKind, AiDecision, AiFeature, Api, BillEdits, DraftDiscount, DraftEdits,
    DraftField, DraftItem, NewAiDraft, Proposal, SourceRef, Transcribed, VoucherDraft,
};
use ledgerly_app::screens::item_invoice::{InvoiceMode, ItemInvoiceScreen};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Decimal, EventSeq, Outcome, Paise, Qty, Rate};
use ledgerly_model::Voucher;
use s112_fixture::*;
use time::macros::date;

fn t<T>(value: T) -> Transcribed<T> {
    Transcribed {
        value,
        source: SourceRef::Typed { start: 0, end: 0 },
        confidence_permille: 940,
    }
}

fn lamps() -> DraftItem {
    DraftItem {
        name: t("LED Lamp 9W".to_owned()),
        qty: Some(t(Qty(Decimal::from(100)))),
        rate: Some(t(Rate(Decimal::from(60)))),
        amount: Some(t(Paise::new(600_000))),
        hsn: None,
        unit: Some(t("PCS".to_owned())),
        gst_rate: None,
        discount: None,
        stock_item: Some(LAMP),
    }
}

fn cable() -> DraftItem {
    DraftItem {
        name: t("Copper Cable".to_owned()),
        qty: Some(t(Qty(Decimal::from(40)))),
        rate: Some(t(Rate(Decimal::from(125)))),
        amount: Some(t(Paise::new(400_000))),
        unit: Some(t("mtr".to_owned())),
        discount: Some(t(DraftDiscount::Percent(Rate(Decimal::from(20))))),
        stock_item: Some(CABLE),
        ..lamps()
    }
}

/// Books with the bill TE/130 drafted, its rows `items`.
fn drafted(items: Vec<DraftItem>) -> (tempfile::TempDir, Api, EventSeq, VoucherDraft) {
    let (dir, mut api) = books(true);
    let gstin = format!("GSTIN: {}", gstin_of(LOCAL_GSTIN));
    let (first, read) = read_bill(
        &mut api,
        &[
            "Supplier: Tungabhadra Electricals",
            &gstin,
            "Invoice No: TE/130",
            "Date: 17/11/2026",
            "Taxable Value 10,000.00",
            "CGST @ 9% 900.00",
            "SGST @ 9% 900.00",
            "Total 11,800.00",
        ],
    );
    api.reject_ai_draft(first, None).unwrap();
    let draft = VoucherDraft { items, ..read };
    let id = store(&mut api, &draft);
    (dir, api, id, draft)
}

fn store(api: &mut Api, draft: &VoucherDraft) -> EventSeq {
    api.record_ai_draft(NewAiDraft {
        feature: AiFeature::BillReading,
        provider: "Test provider".to_owned(),
        model_version: "1".to_owned(),
        prompt_template_version: "ocr/1".to_owned(),
        input_label: "bill.png".to_owned(),
        input_hash: "00".to_owned(),
        proposal: Proposal::VoucherDraft(Box::new(draft.clone())),
        confidence_permille: 940,
    })
    .unwrap()
}

fn edits() -> DraftEdits {
    DraftEdits {
        place_of_supply: Some(state(29)),
        bill: BillEdits {
            account: Some(PURCHASES),
            ..BillEdits::default()
        },
        ..DraftEdits::default()
    }
}

struct Form {
    ctx: egui::Context,
    screen: ItemInvoiceScreen,
    app: AppCtx,
}

impl Form {
    fn open(api: Api, id: EventSeq, draft: &VoucherDraft, edits: &DraftEdits) -> Self {
        let books = ok(api.books());
        let today = date!(2026 - 11 - 21);
        let screen =
            ItemInvoiceScreen::from_bill(&books, today, (id, "bill.png"), draft, edits).unwrap();
        Self {
            ctx: egui::Context::default(),
            screen,
            app: AppCtx {
                books: Some(books),
                api: Some(ApiWorker::spawn(api).unwrap()),
                ..AppCtx::default()
            },
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            events,
            ..RawInput::default()
        };
        let out = self.ctx.run_ui(input, |ui| {
            let _stay = self.screen.ui(ui, &mut self.app);
        });
        out.drop_without_applying_deltas();
    }

    /// Presses Ctrl+A once the engine has worked the form out, and waits for the answer.
    fn save(&mut self) {
        let masters = self.app.books.as_ref().unwrap().masters.clone();
        for _ in 0..2000 {
            self.frame(Vec::new());
            if self.screen.invoice_total_in_words(&masters).is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.frame(vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
        for _ in 0..2000 {
            self.frame(Vec::new());
            let text = self.screen.info_text().unwrap_or_default();
            if self.screen.error_text().is_some() || text == "Saved." {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("the save was not answered: {:?}", self.screen.info_text());
    }

    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&mut Api) -> T + Send + 'static) -> T {
        let mut ticket = self.app.api.as_ref().unwrap().run(f);
        for _ in 0..2000 {
            if let Poll::Ready(v) = ticket.poll() {
                return v;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("no answer")
    }

    fn vouchers(&self) -> Vec<Voucher> {
        self.ask(|api| ok(api.books()).vouchers.values().cloned().collect())
    }
}

#[test]
fn the_form_is_filled_and_saves_the_voucher_accept_would_have_posted() {
    let (_dir, api, id, draft) = drafted(vec![lamps(), cable()]);
    let mut form = Form::open(api, id, &draft, &edits());
    let typed = form.screen.draft();
    assert_eq!(typed.party_text, "Tungabhadra Electricals");
    assert_eq!(typed.reference_text, "TE/130");
    assert_eq!(typed.reference_date_text, "17-11-2026");
    assert_eq!(typed.place_text, "29 Karnataka");
    assert_eq!(typed.account_text, "Purchases");
    assert_eq!(typed.rows.len(), 2);
    assert_eq!(typed.rows[1].discount_text, "20");
    let lines = form.screen.bill_lines().join("\n");
    assert!(
        lines.contains("bill.png") && lines.contains("11,800.00"),
        "{lines}"
    );

    form.save();
    assert_eq!(form.screen.error_text(), None);
    let saved = form.vouchers();
    assert_eq!(saved.len(), 1);

    let (_other, mut other, other_id, _) = drafted(vec![lamps(), cable()]);
    let Outcome::Value(Accepted::Posted(accepted)) =
        other.accept_ai_draft(other_id, &edits()).unwrap()
    else {
        panic!("not posted")
    };
    assert_eq!(saved[0], *accepted);

    // The log says the draft became this voucher, finished in the form.
    let number = saved[0].number.as_deref().map(str::to_owned);
    let (decision, logged) = form.ask(move |api| {
        (
            api.ai_draft_decision(id).unwrap(),
            api.ai_activity().unwrap(),
        )
    });
    assert_eq!(decision, Some(AiDecision::Accepted(number)));
    let how = logged.iter().find_map(|e| match &e.activity.kind {
        AiActivityKind::DraftAccepted {
            draft,
            human_edits_json,
            ..
        } if *draft == id => human_edits_json.clone(),
        AiActivityKind::DraftStored { .. }
        | AiActivityKind::DraftAccepted { .. }
        | AiActivityKind::DraftRejected { .. }
        | AiActivityKind::Answered { .. }
        | AiActivityKind::ReadFailed { .. }
        | AiActivityKind::CloudConsent { .. }
        | AiActivityKind::NotRun { .. } => None,
    });
    assert!(how.unwrap().contains("purchase form"));
    // The next purchase typed in the form is its own.
    assert_eq!(form.screen.bill_draft(), None);
    assert_eq!(form.screen.bill_lines().len(), 0);
}

#[test]
fn what_does_not_fit_the_form_is_listed_and_no_row_is_lost() {
    let unknown = DraftItem {
        name: t("Ceiling Rose".to_owned()),
        stock_item: None,
        ..lamps()
    };
    let boxes = DraftItem {
        unit: Some(t("Box".to_owned())),
        ..lamps()
    };
    let (_dir, api, id, draft) = drafted(vec![unknown, boxes, cable()]);
    let draft = VoucherDraft {
        item_rows_seen: Some(4),
        ..draft
    };
    let form = Form::open(api, id, &draft, &edits());
    let rows = &form.screen.draft().rows;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].item, None);
    assert_eq!(rows[0].item_text, "Ceiling Rose");
    assert_eq!(rows[1].qty_text, "", "100 boxes are not 100 pieces");
    let lines = form.screen.bill_lines().join("\n");
    assert!(lines.contains("Ceiling Rose"), "{lines}");
    assert!(lines.contains("100 Box"), "{lines}");
    assert!(lines.contains("4 item rows and 3 were read"), "{lines}");
}

#[test]
fn values_waiting_for_review_are_filled_and_named_as_not_confirmed() {
    let (_dir, api, id, mut draft) = drafted(Vec::new());
    draft.date.as_mut().unwrap().confidence_permille = ledgerly_api::NEEDS_REVIEW_PERMILLE;
    draft.invoice_number.as_mut().unwrap().confidence_permille =
        ledgerly_api::NEEDS_REVIEW_PERMILLE;
    let edits = DraftEdits {
        confirmed: vec![DraftField::InvoiceNumber],
        ..given(29, PURCHASES)
    };
    let form = Form::open(api, id, &draft, &edits);
    assert_eq!(form.screen.mode(), InvoiceMode::Accounting);
    assert_eq!(form.screen.draft().particulars[0].amount_text, "10000");
    let lines = form.screen.bill_lines().join("\n");
    assert!(lines.contains("not confirmed: bill date."), "{lines}");
}

#[test]
fn a_bill_that_is_in_the_books_already_is_told_once_and_saved_on_the_second_press() {
    let (_dir, mut api, id, draft) = drafted(vec![lamps(), cable()]);
    assert!(matches!(
        api.accept_ai_draft(id, &edits()).unwrap(),
        Outcome::Value(Accepted::Posted(_))
    ));
    let second = store(&mut api, &draft);
    let mut form = Form::open(api, second, &draft, &edits());
    // Another bill needs a reference of its own on the supplier.
    form.screen.draft_mut().bills[0].name = "TE/130 (2)".to_owned();
    form.save();
    let told = form.screen.error_text().unwrap().to_owned();
    assert!(told.contains("same supplier and invoice number"), "{told}");
    assert_eq!(form.vouchers().len(), 1);
    form.frame(vec![Event::Key {
        key: Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    for _ in 0..2000 {
        form.frame(Vec::new());
        if form.screen.info_text() == Some("Saved.") {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(form.vouchers().len(), 2);
}

#[test]
fn a_draft_decided_elsewhere_is_not_posted_twice() {
    let (_dir, mut api, id, draft) = drafted(vec![lamps(), cable()]);
    let books = ok(api.books());
    let voucher = {
        let check = api.check_bill(&draft, &edits()).unwrap();
        voucher_of(&check.outcome).clone()
    };
    assert!(matches!(
        api.accept_ai_draft(id, &edits()).unwrap(),
        Outcome::Value(Accepted::Posted(_))
    ));
    let again = api.post_from_draft(id, voucher, None, true);
    assert!(again.is_err(), "{again:?}");
    assert_eq!(ok(api.books()).vouchers.len(), books.vouchers.len() + 1);
}
