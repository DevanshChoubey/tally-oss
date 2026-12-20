//! Round s94: a delivery note records why its goods move, GSTR-1 Table 13 counts it in its row,
//! and the e-way bill takes the sub supply type from it where a source maps the two.
//!
//! Provenance: `derived`.
//! * The form's Table 13 rows (CGST Rules, Part B, form GSTR-1, read 2026-12-20 through the copy
//!   at img-www.gstzen.in): 9 delivery challan for job work, 10 for supply on approval, 11 in
//!   case of liquid gas, 12 in cases other than by way of supply (excluding rows 9 to 11); the
//!   columns are Sr. No. from and to, total number, cancelled and net issued.
//! * A note is one document: a run of one has total 1, cancelled 0, net issued 1. Two notes with
//!   consecutive numbers are one run of total 2; one of them cancelled makes cancelled 1 and net
//!   issued 2 - 1 = 1.
//! * No source read says how the first and last number of a row are given when the row's numbers
//!   are mixed with those of other notes, so such a row is not counted and its notes are named.
//! * The e-way bill matrix gives sub supply type Job Work the Delivery Challan, and rule 55(1)(b)
//!   issues a challan for "transportation of goods for job work"; no page read ties the other
//!   three purposes to a sub supply type, so only job work is taken from the purpose.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, Command, EwbTransport, Gstr1Return, NoteMovement, SubSupplyType, TransMode, VehicleType,
};
use ledgerly_core::{Period, VoucherId};
use ledgerly_gst_formats::gstr1::{DocIssue, DocRange, DocType};
use ledgerly_model::{BaseVoucherKind, DeliveryPurpose, Voucher};
use s23_fixture::{COMPANY, KA_BUYER, MH_BUYER, company_file, gstin_of, note_of, ok, save_note};
use time::macros::date;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn october_return(api: &Api) -> Gstr1Return {
    ok(api.gstr1(&gstin_of(COMPANY), october()))
}

/// A run of `total` notes from `from` to `to`, `cancelled` of them cancelled.
fn run(from: &str, to: &str, total: u32, cancelled: u32) -> DocRange {
    DocRange {
        from: from.to_owned(),
        to: to.to_owned(),
        total,
        cancelled,
    }
}

/// One row of Table 13 holding `ranges`.
fn row(doc_type: DocType, ranges: Vec<DocRange>) -> DocIssue {
    DocIssue { doc_type, ranges }
}

/// Posts a delivery note as voucher `id` numbered `number`, with `purpose`.
fn post_note(api: &mut Api, id: u64, number: &str, purpose: Option<DeliveryPurpose>) {
    let mut v: Voucher = note_of(BaseVoucherKind::DeliveryNote, MH_BUYER, None, 10, 1_000_000);
    v.id = VoucherId(id);
    v.number = Some(number.to_owned().into());
    if let Some(p) = purpose {
        v.rare.delivery_purpose = Some(p);
    }
    let _ = ok(api.execute(Command::PostVoucher(v)));
}

/// Posts a sale of 10 Widgets for 10,000.00 as voucher 1, number `INV/0001`.
fn post_sale(api: &mut Api) {
    let mut sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    sale.id = VoucherId(1);
    let _ = save_note(api, "INV/0001", sale);
}

fn road() -> EwbTransport {
    EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    }
}

// derived: one note in each row. Each is a run of one (total 1, cancelled 0), and the rows are
// listed in the order of the form, 9 to 12. No note is named, and the section counts 4 documents.
#[test]
fn a_note_in_each_row_is_counted_in_its_row() {
    let (_dir, mut api) = company_file();
    post_sale(&mut api);
    post_note(&mut api, 2, "JW/0001", Some(DeliveryPurpose::JobWork));
    post_note(
        &mut api,
        3,
        "AP/0001",
        Some(DeliveryPurpose::SupplyOnApproval),
    );
    post_note(&mut api, 4, "LG/0001", Some(DeliveryPurpose::LiquidGas));
    post_note(&mut api, 5, "OT/0001", Some(DeliveryPurpose::Other));
    let ret = october_return(&api);
    let want = vec![
        row(
            DocType::OutwardInvoice,
            vec![run("INV/0001", "INV/0001", 1, 0)],
        ),
        row(
            DocType::ChallanJobWork,
            vec![run("JW/0001", "JW/0001", 1, 0)],
        ),
        row(
            DocType::ChallanOnApproval,
            vec![run("AP/0001", "AP/0001", 1, 0)],
        ),
        row(
            DocType::ChallanLiquidGas,
            vec![run("LG/0001", "LG/0001", 1, 0)],
        ),
        row(DocType::ChallanOther, vec![run("OT/0001", "OT/0001", 1, 0)]),
    ];
    assert_eq!(ret.gstr1.doc_issue, want);
    assert_eq!(ret.table13_notes, Vec::<String>::new());
    let sections = ret.sections().unwrap();
    let table13 = sections.iter().find(|s| s.code == "13").unwrap();
    assert_eq!(table13.records, 5);
    // The JSON file reads the same rows: the form's row numbers 1 and 9 to 12.
    let json: serde_json::Value =
        serde_json::from_str(&ok(api.gstr1_json(&gstin_of(COMPANY), october()))).unwrap();
    let det = json["doc_issue"]["doc_det"].as_array().unwrap();
    let numbers: Vec<u64> = det.iter().map(|d| d["doc_num"].as_u64().unwrap()).collect();
    assert_eq!(numbers, [1, 9, 10, 11, 12]);
    assert_eq!(det[1]["docs"][0]["from"], "JW/0001");
    assert_eq!(det[4]["docs"][0]["totnum"].as_u64(), Some(1));
}

// derived: JW/0001 says job work and DL/0001 says nothing. Row 9 counts the first; the second is
// named, and no row is guessed for it.
#[test]
fn a_note_without_a_purpose_is_still_named() {
    let (_dir, mut api) = company_file();
    post_note(&mut api, 2, "JW/0001", Some(DeliveryPurpose::JobWork));
    post_note(&mut api, 3, "DL/0001", None);
    let ret = october_return(&api);
    assert_eq!(
        ret.gstr1.doc_issue,
        vec![row(
            DocType::ChallanJobWork,
            vec![run("JW/0001", "JW/0001", 1, 0)]
        )]
    );
    assert_eq!(ret.table13_notes.len(), 1);
    let note = &ret.table13_notes[0];
    assert!(
        note.starts_with("1 delivery note (DL/0001) is not in Table 13"),
        "{note}"
    );
    assert!(note.contains("does not say"), "{note}");
}

// derived: JW/0001 and JW/0002 are consecutive, so one run of total 2; JW/0002 is cancelled, so
// cancelled is 1 and the net issued is 2 - 1 = 1. A cancelled note keeps its number and its row.
#[test]
fn a_cancelled_note_counts_as_cancelled_in_its_row() {
    let (_dir, mut api) = company_file();
    post_note(&mut api, 2, "JW/0001", Some(DeliveryPurpose::JobWork));
    post_note(&mut api, 3, "JW/0002", Some(DeliveryPurpose::JobWork));
    let _ = ok(api.execute(Command::CancelVoucher(VoucherId(3))));
    let ret = october_return(&api);
    assert_eq!(
        ret.gstr1.doc_issue,
        vec![row(
            DocType::ChallanJobWork,
            vec![run("JW/0001", "JW/0002", 2, 1)]
        )]
    );
    assert_eq!(ret.table13_notes, Vec::<String>::new());
}

// derived: DN/0001 and DN/0003 are job work and DN/0002 is another case, in one series. Row 12 has
// the one number DN/0002, which no other note's number lies inside, so it is counted. Row 9 would
// span DN/0001 to DN/0003 with DN/0002 inside it, and no source read says how a row whose numbers
// are mixed gives its first and last number, so row 9 is not counted and its two notes are named.
#[test]
fn a_series_mixing_purposes_refuses_the_row_it_cannot_give() {
    let (_dir, mut api) = company_file();
    post_note(&mut api, 2, "DN/0001", Some(DeliveryPurpose::JobWork));
    post_note(&mut api, 3, "DN/0002", Some(DeliveryPurpose::Other));
    post_note(&mut api, 4, "DN/0003", Some(DeliveryPurpose::JobWork));
    let ret = october_return(&api);
    assert_eq!(
        ret.gstr1.doc_issue,
        vec![row(
            DocType::ChallanOther,
            vec![run("DN/0002", "DN/0002", 1, 0)]
        )]
    );
    assert_eq!(ret.table13_notes.len(), 1);
    let note = &ret.table13_notes[0];
    assert!(note.contains("DN/0001, DN/0003"), "{note}");
    assert!(note.contains("job work"), "{note}");
    assert!(note.contains("first and last number"), "{note}");
}

// derived: a note with no purpose between two job work notes of one series is also inside row 9's
// span, so row 9 is refused and the note with no purpose is named as well: two sentences.
#[test]
fn a_note_without_a_purpose_inside_a_row_refuses_it_too() {
    let (_dir, mut api) = company_file();
    post_note(&mut api, 2, "DN/0001", Some(DeliveryPurpose::JobWork));
    post_note(&mut api, 3, "DN/0002", None);
    post_note(&mut api, 4, "DN/0003", Some(DeliveryPurpose::JobWork));
    let ret = october_return(&api);
    assert_eq!(ret.gstr1.doc_issue, Vec::<DocIssue>::new());
    assert_eq!(ret.table13_notes.len(), 2);
    assert!(
        ret.table13_notes[0].contains("DN/0002"),
        "{:?}",
        ret.table13_notes
    );
    assert!(
        ret.table13_notes[1].contains("DN/0001, DN/0003"),
        "{:?}",
        ret.table13_notes
    );
}

// derived: a purpose is read back as stored.
#[test]
fn the_purpose_is_stored_with_the_note() {
    let (_dir, mut api) = company_file();
    post_note(&mut api, 2, "LG/0001", Some(DeliveryPurpose::LiquidGas));
    post_note(&mut api, 3, "DL/0001", None);
    assert_eq!(
        ok(api.delivery_note_purpose(VoucherId(2))),
        Some(DeliveryPurpose::LiquidGas)
    );
    assert_eq!(ok(api.delivery_note_purpose(VoucherId(3))), None);
}

// derived: only job work maps to a sub supply type (module docs); the other three purposes and no
// purpose give none, so the user chooses as before.
#[test]
fn only_job_work_gives_a_sub_supply_type() {
    assert_eq!(
        NoteMovement::from_purpose(Some(DeliveryPurpose::JobWork)),
        Some(NoteMovement {
            sub_supply: SubSupplyType::JobWork,
            description: None,
        })
    );
    for purpose in [
        DeliveryPurpose::SupplyOnApproval,
        DeliveryPurpose::LiquidGas,
        DeliveryPurpose::Other,
    ] {
        assert_eq!(NoteMovement::from_purpose(Some(purpose)), None);
    }
    assert_eq!(NoteMovement::from_purpose(None), None);
}

// derived: Job Work is code 4 of the sub supply types (master codes page) and the document type
// is CHL; the movement the purpose gives writes exactly the bill a user's choice of Job Work does.
#[test]
fn the_e_way_bill_of_a_job_work_note_takes_job_work_from_its_purpose() {
    let (_dir, mut api) = company_file();
    post_note(&mut api, 2, "JW/0001", Some(DeliveryPurpose::JobWork));
    let id = VoucherId(2);
    let purpose = ok(api.delivery_note_purpose(id));
    let movement = NoteMovement::from_purpose(purpose).unwrap();
    let json = ok(api.delivery_note_eway_bill_json(id, &road(), &movement));
    let bill: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(bill["billLists"][0]["subSupplyType"].to_string(), "4");
    assert_eq!(bill["billLists"][0]["docType"], "CHL");
    let chosen = NoteMovement {
        sub_supply: SubSupplyType::JobWork,
        description: None,
    };
    assert_eq!(
        ok(api.delivery_note_eway_bill_json(id, &road(), &chosen)),
        json
    );
}
