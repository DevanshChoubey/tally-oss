//! GSTR-3B payment of tax (table 6.1) for a period with a purchase under reverse charge (round
//! s66).
//!
//! Sources, read 2026-12-09: CGST Act s.2(82) ("output tax" excludes tax payable on reverse
//! charge basis) and s.49(4) (the credit ledger pays output tax), so the tax of table 3.1(d) is
//! paid in cash; GSTN "FAQs on IMS Dashboard" FAQ 8 ("RCM records" will not be part of IMS but
//! flow directly to GSTR-2B) and FAQ 17 (RCM invoices are not part of IMS but continue to be part
//! of GSTR-2B), <https://tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm>, so the credit of
//! table 4(A)(3) is the books' and a 2B record marked reverse charge has no IMS action to count.
//! Set-off as `s16_payment.rs` (s.49(5), s.49A, Rule 88A, s.170).
//!
//! Every expected value is `derived` by hand, as written next to it, from the sample's November
//! figures (`s16_payment.rs`) and the purchase this file adds.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests stop on any failure"
)]

use ledgerly_api::{Api, Command, ImsAction};
use ledgerly_core::{
    Clock, Decimal, DrCr, GroupId, Gstin, LedgerId, Outcome, Paise, Period, Rate, SignedAmount,
    StateCode, VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, GstClassification, Ledger, LedgerLine, PartyDetails,
    RegistrationType, ReservedGroup, Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

fn sample() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (dir, api)
}

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn paise(rupees: i64, p: i64) -> Paise {
    Paise::new(rupees * 100 + p)
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(kind)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn line(ledger: LedgerId, side: DrCr, amount: Paise) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount { amount, side },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn value<T: std::fmt::Debug>(out: Result<Outcome<T>, ledgerly_api::ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other @ (Ok(Outcome::Unsupported(_)) | Err(_)) => panic!("expected a value, got {other:?}"),
    }
}

/// Adds a road transporter in Maharashtra with no GSTIN and a GTA freight ledger (SAC 996791 at
/// 5%, marked reverse charge), and posts a purchase of 10,010.00 freight from it on 10 Nov 2026,
/// supplied that day.
fn with_gta_purchase(api: &mut Api) {
    let books = value(api.books());
    let next = books.masters.ledgers.keys().map(|l| l.0).max().unwrap_or(0);
    let voucher = books.vouchers.keys().map(|v| v.0).max().unwrap_or(0) + 1;
    let transporter = LedgerId(next + 1);
    let freight = LedgerId(next + 2);
    value(api.execute(Command::CreateLedger(Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Unregistered,
            gstin: None,
            pan: None,
            state: Some(StateCode::new(27).unwrap()),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(
            transporter,
            "Road Transporter",
            ReservedGroup::SundryCreditors,
        )
    })));
    value(api.execute(Command::CreateLedger(Ledger {
        gst: Some(GstClassification {
            hsn: Some(ledgerly_core::Hsn::parse("996791").unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(5))),
            nature: None,
            reverse_charge: true,
        }),
        ..plain(freight, "GTA freight", ReservedGroup::PurchaseAccounts)
    })));
    let purchase = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Purchase)
        .unwrap()
        .id;
    let mut v = Voucher {
        id: VoucherId(voucher),
        type_id: purchase,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 11 - 10),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(transporter),
        place_of_supply: Some(StateCode::new(27).unwrap()),
        reverse_charge: true,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(freight, DrCr::Dr, paise(10_010, 0))].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    v.rare.supply_date = Some(date!(2026 - 11 - 10));
    let gst = value(api.invoice_gst(&v));
    v.ledger_lines = gst.ledger_lines.into();
    v.gst = Some(Box::new(gst.stored));
    value(api.execute(Command::PostVoucher(v)));
}

#[test]
fn reverse_charge_tax_is_paid_in_cash_and_its_credit_joins_the_set_off() {
    // provenance: derived. GTA by road, 13/2017-CT(R) sl.1, SAC 996791 at 5%, intra-State
    // (Maharashtra both): 10,010.00 x 2.5% = 250.25 CGST and 250.25 SGST, owed by the company in
    // 3.1(d), and the same credit in 4(A)(3) (a business freight purchase: not blocked).
    // Output tax as s16_payment.rs: IGST 20,370.00, CGST = SGST 15,323.65. Credit: accepted IGST
    // 11,520.00 (KP/2231) + 4(A)(3) CGST 250.25 and SGST 250.25.
    // IGST credit pays IGST: 20,370.00 - 11,520.00 = 8,850.00 left. CGST credit pays CGST:
    // 15,323.65 - 250.25 = 15,073.40; SGST likewise 15,073.40. s.170: 8,850.00, 15,073.00,
    // 15,073.00. 3.1(d) in cash, each head rounded: 250.25 -> 250.00 CGST and SGST.
    // Each of these is its own cell: the GSTN user manual "Create and Submit GSTR-3B"
    // (tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm, read 2026-12-09)
    // shows, for each tax head, "Net Tax Payable - Reverse charge and supplies made u/s 9(5)"
    // beside "Net Tax Payable - Other than reverse charge", and says reverse charge liabilities
    // "can be paid off only through balance available in the cash ledger". Rounding (s.170) is
    // per cell; the page says nothing of rounding across the two cells of a head.
    // The total shown is the sum of the rounded cells, not a challan amount:
    // 8,850 + 15,073 + 15,073 + 250 + 250 = 39,496.00.
    let (_d, mut api) = sample();
    with_gta_purchase(&mut api);
    let p = value(api.gstr3b_payment(&gstin(), november()));
    assert_eq!(p.credit_accepted.integrated, paise(11_520, 0));
    assert_eq!(p.credit_reverse_charge.central, paise(250, 25));
    assert_eq!(p.credit_reverse_charge.state_ut, paise(250, 25));
    assert_eq!(p.set_off.left_to_pay.integrated, paise(8_850, 0));
    assert_eq!(p.set_off.left_to_pay.central, paise(15_073, 40));
    assert_eq!(p.set_off.left_to_pay.state_ut, paise(15_073, 40));
    assert_eq!(p.set_off.cash_payable.central, paise(15_073, 0));
    assert_eq!(p.reverse_charge_cash.central, paise(250, 0));
    assert_eq!(p.reverse_charge_cash.state_ut, paise(250, 0));
    assert_eq!(p.reverse_charge_cash.integrated, Paise::ZERO);
    assert_eq!(p.cash_total().unwrap(), paise(39_496, 0));
    // Home shows the same total.
    let home = api.home_gst(date!(2026 - 11 - 21)).unwrap();
    assert_eq!(home.cash_payable, Outcome::Value(paise(39_496, 0)));
}

#[test]
fn a_2b_record_under_reverse_charge_is_not_counted_as_ims_credit() {
    // provenance: derived. The sample's 2B file with one more record, from a registered GTA in
    // Gujarat marked reverse charge ("rev": "Y"), IGST 600.00. It is not part of IMS, so the user
    // cannot accept it (round s66, second change: the action is refused), and neither the
    // accepted credit (still KP/2231's IGST 11,520.00) nor the no-action count (still 3) changes,
    // and the cash stays 39,498.00 (s16_payment.rs).
    let (_d, mut api) = sample();
    let json = include_str!("../assets/gstr2b-nov-2026.json");
    let mut doc: serde_json::Value = serde_json::from_str(json).unwrap();
    let ctin = format!(
        "24ZZZZZ0005Z1Z{}",
        ledgerly_core::gstin_check_character("24ZZZZZ0005Z1Z").unwrap()
    );
    let rcm = serde_json::json!({
        "ctin": ctin, "trdnm": "Sabarmati Roadways", "supprd": "112026",
        "inv": [{"inum": "SR/77", "typ": "R", "dt": "12-11-2026", "val": 12000, "pos": "27",
                 "rev": "Y", "itcavl": "Y",
                 "items": [{"num": 1, "rt": 5, "txval": 12000, "igst": 600, "cgst": 0,
                            "sgst": 0, "cess": 0}]}]
    });
    doc["data"]["docdata"]["b2b"]
        .as_array_mut()
        .unwrap()
        .push(rcm);
    let text = serde_json::to_string(&doc).unwrap();
    value(api.import_gstr2b(&gstin(), november(), "gstr2b-nov-2026-rcm.json", &text));
    assert!(matches!(
        api.set_ims_action(&gstin(), november(), &ctin, "SR/77", ImsAction::Accept),
        Err(ledgerly_api::ApiError::ImsReverseChargeRecord { .. })
    ));
    let p = value(api.gstr3b_payment(&gstin(), november()));
    assert_eq!(p.credit_accepted.integrated, paise(11_520, 0));
    assert_eq!(p.no_action_documents, 3);
    assert_eq!(p.cash_total().unwrap(), paise(39_498, 0));
}

#[test]
fn an_accepted_2b_record_that_does_not_say_whether_it_is_reverse_charge_is_refused() {
    // provenance: derived. Whether a record is part of IMS depends on its reverse-charge flag
    // (FAQ 8 and 17); an accepted record without "rev" cannot be counted either way.
    let (_d, mut api) = sample();
    let json = include_str!("../assets/gstr2b-nov-2026.json");
    let mut doc: serde_json::Value = serde_json::from_str(json).unwrap();
    let ctin = format!(
        "24ZZZZZ0005Z1Z{}",
        ledgerly_core::gstin_check_character("24ZZZZZ0005Z1Z").unwrap()
    );
    let unsaid = serde_json::json!({
        "ctin": ctin, "trdnm": "Sabarmati Roadways", "supprd": "112026",
        "inv": [{"inum": "SR/78", "typ": "R", "dt": "12-11-2026", "val": 12000, "pos": "27",
                 "itcavl": "Y",
                 "items": [{"num": 1, "rt": 5, "txval": 12000, "igst": 600, "cgst": 0,
                            "sgst": 0, "cess": 0}]}]
    });
    doc["data"]["docdata"]["b2b"]
        .as_array_mut()
        .unwrap()
        .push(unsaid);
    let text = serde_json::to_string(&doc).unwrap();
    value(api.import_gstr2b(&gstin(), november(), "gstr2b-nov-2026-unsaid.json", &text));
    api.set_ims_action(&gstin(), november(), &ctin, "SR/78", ImsAction::Accept)
        .unwrap();
    match api.gstr3b_payment(&gstin(), november()).unwrap() {
        Outcome::Unsupported(u) => assert!(
            u.reason
                .contains("does not say whether it is under reverse charge"),
            "{}",
            u.reason
        ),
        Outcome::Value(p) => panic!("expected a refusal, got {p:?}"),
    }
}

#[test]
fn a_2b_record_with_no_action_that_does_not_say_whether_it_is_reverse_charge_is_shown_apart() {
    // provenance: derived. Credit of a record with no IMS action is never used in the payment,
    // so not knowing whether it is part of IMS changes no figure the payment uses: the cash
    // stays at the figure of `a_2b_record_under_reverse_charge_is_not_counted_as_ims_credit`
    // and the record is counted as no action, as any other.
    let (_d, mut api) = sample();
    let json = include_str!("../assets/gstr2b-nov-2026.json");
    let mut doc: serde_json::Value = serde_json::from_str(json).unwrap();
    let ctin = format!(
        "24ZZZZZ0005Z1Z{}",
        ledgerly_core::gstin_check_character("24ZZZZZ0005Z1Z").unwrap()
    );
    let unsaid = serde_json::json!({
        "ctin": ctin, "trdnm": "Sabarmati Roadways", "supprd": "112026",
        "inv": [{"inum": "SR/79", "typ": "R", "dt": "12-11-2026", "val": 12000, "pos": "27",
                 "itcavl": "Y",
                 "items": [{"num": 1, "rt": 5, "txval": 12000, "igst": 600, "cgst": 0,
                            "sgst": 0, "cess": 0}]}]
    });
    doc["data"]["docdata"]["b2b"]
        .as_array_mut()
        .unwrap()
        .push(unsaid);
    let text = serde_json::to_string(&doc).unwrap();
    value(api.import_gstr2b(&gstin(), november(), "gstr2b-nov-2026-unsaid.json", &text));
    let p = value(api.gstr3b_payment(&gstin(), november()));
    assert_eq!(p.no_action_documents, 4);
    assert_eq!(p.cash_total().unwrap(), paise(39_498, 0));
}

/// The sample's 2B file with one more record, SR/77 from a registered GTA in Gujarat marked
/// reverse charge ("rev": "Y"), IGST 600.00, imported for November. Returns the GTA's GSTIN.
fn import_with_reverse_charge_record(api: &mut Api) -> String {
    let json = include_str!("../assets/gstr2b-nov-2026.json");
    let mut doc: serde_json::Value = serde_json::from_str(json).unwrap();
    let ctin = format!(
        "24ZZZZZ0005Z1Z{}",
        ledgerly_core::gstin_check_character("24ZZZZZ0005Z1Z").unwrap()
    );
    let rcm = serde_json::json!({
        "ctin": ctin, "trdnm": "Sabarmati Roadways", "supprd": "112026",
        "inv": [{"inum": "SR/77", "typ": "R", "dt": "12-11-2026", "val": 12000, "pos": "27",
                 "rev": "Y", "itcavl": "Y",
                 "items": [{"num": 1, "rt": 5, "txval": 12000, "igst": 600, "cgst": 0,
                            "sgst": 0, "cess": 0}]}]
    });
    doc["data"]["docdata"]["b2b"]
        .as_array_mut()
        .unwrap()
        .push(rcm);
    let text = serde_json::to_string(&doc).unwrap();
    value(api.import_gstr2b(&gstin(), november(), "gstr2b-nov-2026-rcm.json", &text));
    ctin
}

#[test]
fn home_s_no_action_count_leaves_out_a_reverse_charge_record() {
    // provenance: derived. GSTN IMS FAQ 8 and 17: a record under reverse charge is not part of
    // IMS, so it has no IMS action to take. The sample's 2B file has 3 records with no action
    // (s16_payment.rs); SR/77 adds none. Home's count and the payment's count agree.
    let (_d, mut api) = sample();
    import_with_reverse_charge_record(&mut api);
    let p = value(api.gstr3b_payment(&gstin(), november()));
    assert_eq!(p.no_action_documents, 3);
    assert_eq!(
        value(api.ims_no_action_count(&gstin(), november())),
        Some(3)
    );
    // The record is still compared with the books (it flows to 2B), marked as outside IMS.
    let rec = value(api.gstr2b_reconciliation(&gstin(), november()));
    let row = rec.rows.iter().find(|r| r.doc_number == "SR/77").unwrap();
    assert_eq!(row.reverse_charge, Some(true));
    assert!(!row.in_ims());
    assert!(
        rec.rows
            .iter()
            .filter(|r| r.doc_number != "SR/77")
            .all(ledgerly_api::Gstr2bRow::in_ims)
    );
}

#[test]
fn no_ims_action_can_be_recorded_on_a_reverse_charge_record() {
    // provenance: derived. GSTN IMS FAQ 8 and 17: RCM records are not part of IMS. Accept,
    // Reject and Pending are all refused and nothing is recorded.
    let (_d, mut api) = sample();
    let ctin = import_with_reverse_charge_record(&mut api);
    for action in [ImsAction::Accept, ImsAction::Reject, ImsAction::Pending] {
        assert!(
            matches!(
                api.set_ims_action(&gstin(), november(), &ctin, "SR/77", action),
                Err(ledgerly_api::ApiError::ImsReverseChargeRecord { .. })
            ),
            "{action:?} was recorded"
        );
    }
}

/// The sample's 2B file with a credit note of Nilgiri Steel Traders that has the number of its
/// invoice, NST/1145: 10,000.00 at 18 per cent, IGST 1,800.00.
fn with_note_of_the_same_number() -> String {
    let json = include_str!("../assets/gstr2b-nov-2026.json");
    let mut doc: serde_json::Value = serde_json::from_str(json).unwrap();
    doc["data"]["docdata"]["cdnr"] = serde_json::json!([{
        "ctin": "29ZZZZZ0002Z1ZK", "trdnm": "Nilgiri Steel Traders", "supprd": "112026",
        "nt": [{"ntnum": "NST/1145", "typ": "C", "dt": "21-11-2026", "val": 11800, "pos": "27",
                "rev": "N", "itcavl": "Y",
                "items": [{"num": 1, "rt": 18, "txval": 10000, "igst": 1800, "cgst": 0,
                           "sgst": 0, "cess": 0}]}]
    }]);
    serde_json::to_string(&doc).unwrap()
}

#[test]
fn a_note_with_the_number_of_an_invoice_is_counted_as_itself() {
    // provenance: derived. Rule 46(b) and rule 53 ask for a number unique in its own series, so a
    // supplier's note can have the number of an invoice. With no action: IGST of the invoices
    // 18,450.00 + 12,240.00 = 30,690.00 (s16_payment.rs), less the credit note's 1,800.00 =
    // 28,890.00, in four documents.
    let (_d, mut api) = sample();
    let text = with_note_of_the_same_number();
    value(api.import_gstr2b(&gstin(), november(), "gstr2b-nov-2026-note.json", &text));
    let p = value(api.gstr3b_payment(&gstin(), november()));
    assert_eq!(p.no_action_documents, 4);
    assert_eq!(p.credit_no_action.integrated, paise(28_890, 0));
    assert_eq!(p.credit_no_action.central, paise(1_080, 0));
    assert_eq!(p.credit_accepted.integrated, paise(11_520, 0));
}
