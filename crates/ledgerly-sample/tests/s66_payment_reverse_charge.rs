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
    // Total cash 8,850 + 15,073 + 15,073 + 250 + 250 = 39,496.00.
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
    // Gujarat marked reverse charge ("rev": "Y"), IGST 600.00, accepted by the user. It is not
    // part of IMS, so neither the accepted credit (still KP/2231's IGST 11,520.00) nor the
    // no-action count (still 3) changes, and the cash stays 39,498.00 (s16_payment.rs).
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
    api.set_ims_action(&gstin(), november(), &ctin, "SR/77", ImsAction::Accept)
        .unwrap();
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
