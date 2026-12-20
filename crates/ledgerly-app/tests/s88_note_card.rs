//! Round s88: the card of a delivery note shows only its e-way bill, and the Part B form of a note
//! asks what the goods move for.
//!
//! provenance: derived. The words are those of the mock's `balance-sheet.voucher-note-ewb` and
//! `balance-sheet.voucher-note-ewb-partb` states (design/mock-v2/index.html, `noteVoucher`). The
//! choices are the sub supply types the e-way bill system's document-type matrix takes with a
//! Delivery Challan (<https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html>, read
//! 2026-12-20): Others, For own use, Job work, SKD/CKD/Lots, Line sales, Recipient not known and
//! Exhibition or fairs; the other five codes of the master list are not offered.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{EDocStatus, EwbStatus, NOTE_SUB_SUPPLIES, NoteMovement, SubSupplyType};
use ledgerly_app::screens::report_view::edoc_form::{FormError, PartBForm, sub_supply_key};
use ledgerly_app::screens::report_view::{EDocCardState, edoc_note_view};
use time::macros::datetime;

fn ewb(cancelled: bool) -> EDocStatus {
    EDocStatus {
        ewb: Some(EwbStatus {
            ewb_no: 191_008_688_443,
            generated_at: datetime!(2026-10-05 15:20:00 +05:30),
            valid_until: Some(datetime!(2026-10-06 23:59:00 +05:30)),
            extensions: 0,
            cancelled_at: cancelled.then_some(datetime!(2026-10-05 16:00:00 +05:30)),
        }),
        ..EDocStatus::default()
    }
}

fn key_names(view: &ledgerly_app::screens::report_view::EDocCardView) -> Vec<&str> {
    view.keys.iter().map(|k| k.0.as_str()).collect()
}

#[test]
fn a_note_without_an_e_way_bill_offers_part_b_and_the_response_but_no_irn_key() {
    let view = edoc_note_view(&EDocStatus::default());
    assert_eq!(view.state, EDocCardState::NotRecorded);
    assert_eq!(view.status, "e-way bill not recorded");
    assert_eq!(key_names(&view), ["Alt+B", "Alt+W"]);
    assert!(view.rows.is_empty(), "{view:?}");
}

#[test]
fn a_recorded_note_offers_cancel_and_extend_and_a_cancelled_one_nothing() {
    let active = edoc_note_view(&ewb(false));
    assert_eq!(active.state, EDocCardState::Generated);
    assert_eq!(active.status, "e-way bill recorded");
    assert_eq!(key_names(&active), ["Alt+J", "Alt+V"]);
    assert_eq!(active.active_ewb, Some(191_008_688_443));
    let cancelled = edoc_note_view(&ewb(true));
    assert_eq!(cancelled.state, EDocCardState::Cancelled);
    assert_eq!(cancelled.status, "e-way bill cancelled");
    assert_eq!(key_names(&cancelled), Vec::<&str>::new());
    assert_eq!(cancelled.active_ewb, None);
}

#[test]
fn the_part_b_form_of_a_note_needs_a_sub_supply_type() {
    let form = PartBForm {
        for_note: true,
        ..PartBForm::default()
    };
    assert_eq!(form.movement(), Err(FormError::NoSubSupply));
    let chosen = PartBForm {
        for_note: true,
        sub_supply: Some(SubSupplyType::Others),
        description: "  Branch transfer ".to_owned(),
        ..PartBForm::default()
    };
    assert_eq!(
        chosen.movement(),
        Ok(NoteMovement {
            sub_supply: SubSupplyType::Others,
            description: Some("Branch transfer".to_owned()),
        })
    );
    let job_work = PartBForm {
        sub_supply: Some(SubSupplyType::JobWork),
        ..PartBForm::default()
    };
    assert_eq!(
        job_work.movement(),
        Ok(NoteMovement {
            sub_supply: SubSupplyType::JobWork,
            description: None,
        })
    );
}

#[test]
fn only_the_sub_supply_types_a_challan_takes_are_offered() {
    let names: Vec<String> = NOTE_SUB_SUPPLIES
        .iter()
        .map(|s| ledgerly_app::i18n::t(sub_supply_key(*s)))
        .collect();
    assert_eq!(
        names,
        [
            "Others, such as a branch with another GSTIN",
            "For own use",
            "Job work",
            "SKD, CKD or lots",
            "Line sales",
            "Recipient not known",
            "Exhibition or fairs",
        ]
    );
    assert_eq!(NOTE_SUB_SUPPLIES.len(), 7);
}
