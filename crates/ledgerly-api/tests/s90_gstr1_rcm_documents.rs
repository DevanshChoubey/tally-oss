//! Round s90: GSTR-1 Table 13 lists the recipient's invoices (row 2) and the payment vouchers
//! (row 7) of reverse-charge purchases, with a withdrawn document counted as cancelled, each in
//! the return of the month it was issued.
//!
//! Provenance: `derived`.
//! * The form's Table 13 has the natures "Invoices for inward supply from unregistered person"
//!   (2) and "Payment Voucher" (7) with the columns serial numbers from and to, total number,
//!   cancelled and net issued (CGST Rules, Part B forms, GSTR-1, cbic-gst.gov.in, read
//!   2026-12-20, through the copy at img-www.gstzen.in). The portal's summary tile shows "Total
//!   Docs, Cancelled Docs and Net Issued Docs" (GSTR-1 user guide, tutorial.gst.gov.in, read
//!   2026-12-20). So a withdrawn number stays in the total and is also in the cancelled column.
//! * A run is consecutive numbers with one prefix: `RC/0001` to `RC/0003` is one run of three.
//! * The period of a document is that of its date of issue (the table lists "documents issued
//!   during the tax period"): a payment voucher is dated as its payment.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_core::{DrCr, Period, VoucherId};
use ledgerly_gst::gstr1::{IssuedDocument, IssuedKind};
use ledgerly_gst_formats::gstr1::{DocIssue, DocRange, DocType};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Voucher, VoucherMode, VoucherStatus};
use time::macros::date;

mod s71_fixture;
use s71_fixture::*;

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// A payment of `paise` to the transporter against bill `INV-1`, dated `on`.
fn pay_on(api: &mut Api, id: u64, paise: i64, on: time::Date) -> VoucherId {
    let mut party_line = line(TRANSPORTER, DrCr::Dr, paise);
    party_line.bills = vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, paise)].into();
    let v = Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Payment),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![party_line, line(BANK, DrCr::Cr, paise)].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    let _ = ok(api.execute(Command::PostVoucher(v)));
    VoucherId(id)
}

fn docs_of(api: &Api, period: Period) -> Vec<DocIssue> {
    ok(api.gstr1(&gstin_of(COMPANY), period)).gstr1.doc_issue
}

fn run(from: &str, to: &str, total: u32, cancelled: u32) -> DocRange {
    DocRange {
        from: from.to_owned(),
        to: to.to_owned(),
        total,
        cancelled,
    }
}

// derived: three recipient's invoices RC/0001, RC/0002 and RC/0003 are one run of three; the
// middle one is withdrawn, so the run has total 3, cancelled 1 and net issued 3 - 1 = 2.
#[test]
fn a_run_of_recipients_invoices_with_one_withdrawn_in_the_middle() {
    let (_dir, mut api) = books();
    for (n, serial) in [(1_u64, "RC/0001"), (2, "RC/0002"), (3, "RC/0003")] {
        let bill_name = format!("INV-{n}");
        let id = post_purchase(&mut api, n, TRANSPORTER, &bill_name, VoucherStatus::Regular);
        let _ =
            ok(api.issue_rcm_self_invoice(id, serial, date!(2026 - 10 - 20), RECEIPT, &setup()));
    }
    let _ = ok(api.withdraw_rcm_self_invoice(VoucherId(2), "typed twice", date!(2026 - 10 - 21)));
    let expected = vec![DocIssue {
        doc_type: DocType::InwardFromUnregistered,
        ranges: vec![run("RC/0001", "RC/0003", 3, 1)],
    }];
    assert_eq!(docs_of(&api, october()), expected);
    assert_eq!(docs_of(&api, november()), Vec::<DocIssue>::new());
    // The section count and the JSON read the same list.
    let ret = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let sections = ret.sections().unwrap();
    let table13 = sections.iter().find(|s| s.code == "13").unwrap();
    assert_eq!(table13.records, 3);
    let json: serde_json::Value =
        serde_json::from_str(&ok(api.gstr1_json(&gstin_of(COMPANY), october()))).unwrap();
    let det = &json["doc_issue"]["doc_det"];
    assert_eq!(det.as_array().unwrap().len(), 1);
    assert_eq!(det[0]["doc_num"].as_u64(), Some(2));
    let first = &det[0]["docs"][0];
    assert_eq!(first["from"], "RC/0001");
    assert_eq!(first["to"], "RC/0003");
    assert_eq!(first["totnum"].as_u64(), Some(3));
    assert_eq!(first["cancel"].as_u64(), Some(1));
    assert_eq!(first["net_issue"].as_u64(), Some(2));
}

// derived: PV/1 is issued on the payment of 25 October and PV/2 on the payment of 10 November, so
// each is in the return of its own month and the other month does not list it.
#[test]
fn payment_vouchers_are_in_the_month_of_their_payment() {
    let (_dir, mut api) = books();
    let purchase = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let first = pay_on(&mut api, 2, 600_000, date!(2026 - 10 - 25));
    let second = pay_on(&mut api, 3, 400_000, date!(2026 - 11 - 10));
    let _ = ok(api.issue_rcm_payment_voucher(purchase, first, "PV/1", &setup()));
    let _ = ok(api.issue_rcm_payment_voucher(purchase, second, "PV/2", &setup()));
    let in_october = vec![DocIssue {
        doc_type: DocType::PaymentVoucher,
        ranges: vec![run("PV/1", "PV/1", 1, 0)],
    }];
    let in_november = vec![DocIssue {
        doc_type: DocType::PaymentVoucher,
        ranges: vec![run("PV/2", "PV/2", 1, 0)],
    }];
    assert_eq!(docs_of(&api, october()), in_october);
    assert_eq!(docs_of(&api, november()), in_november);
}

// derived: documents are kept under the GSTIN they were issued under, so a registration with no
// document of its own lists none, and the company's own lists the one it issued.
#[test]
fn each_registration_lists_only_its_own_documents() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(api.issue_rcm_self_invoice(id, "RC/0001", date!(2026 - 10 - 20), RECEIPT, &setup()));
    let own = api
        .rcm_issued_documents(&gstin_of(COMPANY), october())
        .unwrap();
    let expected = vec![IssuedDocument {
        kind: IssuedKind::InwardFromUnregistered,
        number: "RC/0001".to_owned(),
        issued_on: date!(2026 - 10 - 20),
        withdrawn: false,
    }];
    assert_eq!(own, expected);
    let other = api
        .rcm_issued_documents(&gstin_of("27FGHIJ5678K1Z"), october())
        .unwrap();
    assert_eq!(other, Vec::<IssuedDocument>::new());
}
