//! Round s71: the serial numbers and dates of the recipient's invoice (Rule 46) and the payment
//! voucher (Rule 52) are remembered, checked for duplicates in a financial year and shown again.
//!
//! Provenance: `derived`.
//! * Rules 46(b) and 52(b) of the CGST Rules, 2017, Part A, read 2026-12-18 on cbic-gst.gov.in:
//!   the serial number is "unique for a financial year". The financial year runs 1 April to
//!   31 March, so 20 October 2026 and 20 March 2027 are in 2026-27 and 10 April 2027 is in 2027-28.
//! * Tax: GTA freight, SAC 996791 at 5 per cent, Karnataka supplier and place of supply:
//!   CGST 2.5% and SGST 2.5% of 10,000.00 = 250.00 each; of 12,000.00 = 300.00 each (the same
//!   derivation as `s68_rcm_documents.rs`).
//! * The next number is the trailing digits plus one in the same width (round s71 brief), so
//!   "RC/26-27/0001" is followed by "RC/26-27/0002".

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, PageItem, PrintedDocument};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, DrCr, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Company, EntityKind,
    Features, GstClassification, GstRegistration, Ledger, LedgerLine, NegativeStockPolicy,
    PartyDetails, RegistrationType, ReservedGroup, Taxability, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_print::setup::PrintSetup;
use time::OffsetDateTime;
use time::macros::date;

const COMPANY: &str = "29ABCDE1234F1Z";
const SUPPLIER_GSTIN: &str = "29LMNOP9012Q1Z";
const TRANSPORTER: LedgerId = LedgerId(40);
const NO_ADDRESS: LedgerId = LedgerId(44);
const REGISTERED: LedgerId = LedgerId(45);
const GTA: LedgerId = LedgerId(41);
const BANK: LedgerId = LedgerId(50);
const RECEIPT: Date = date!(2026 - 10 - 05);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin_of(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn vtype(base: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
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

fn address() -> Address {
    Address {
        lines: vec!["12 Main Road".to_owned(), "Bengaluru".to_owned()],
        pincode: Some("560001".to_owned()),
        state: Some(state(29)),
        country: String::new(),
    }
}

fn supplier(
    id: LedgerId,
    name: &str,
    registration: RegistrationType,
    gstin: Option<&str>,
    address: Address,
) -> Ledger {
    Ledger {
        bill_wise: Some(BillWiseConfig {
            default_credit_days: None,
        }),
        party: Some(PartyDetails {
            registration,
            gstin: gstin.map(gstin_of),
            pan: None,
            state: Some(state(29)),
            address,
            price_level: None,
        }),
        ..plain(id, name, ReservedGroup::SundryCreditors)
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: address(),
        state: state(29),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin_of(COMPANY),
            state: state(29),
            effective_from: date!(2026 - 04 - 01),
            composition: false,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other @ (Ok(Outcome::Unsupported(_)) | Err(_)) => panic!("expected a value, got {other:?}"),
    }
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other @ (Ok(Outcome::Value(_)) | Err(_)) => panic!("expected a refusal, got {other:?}"),
    }
}

fn line(ledger: LedgerId, side: DrCr, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount {
            amount: Paise::new(paise),
            side,
        },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn bill(kind: BillRefKind, name: &str, side: DrCr, paise: i64) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount {
            amount: Paise::new(paise),
            side,
        },
    }
}

fn books() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let ledgers = vec![
        supplier(
            TRANSPORTER,
            "Road Transporter",
            RegistrationType::Unregistered,
            None,
            address(),
        ),
        supplier(
            NO_ADDRESS,
            "Nameless Carrier",
            RegistrationType::Unregistered,
            None,
            Address::default(),
        ),
        supplier(
            REGISTERED,
            "Registered Carrier",
            RegistrationType::Regular,
            Some(SUPPLIER_GSTIN),
            address(),
        ),
        Ledger {
            gst: Some(GstClassification {
                hsn: Some(Hsn::parse("996791").unwrap()),
                taxability: Taxability::Taxable,
                rate_percent: Some(Rate(Decimal::from(5))),
                nature: None,
                reverse_charge: true,
            }),
            ..plain(GTA, "GTA freight", ReservedGroup::PurchaseAccounts)
        },
        plain(BANK, "Bank", ReservedGroup::BankAccounts),
    ];
    for l in ledgers {
        ok(api.execute(Command::CreateLedger(l)));
    }
    (dir, api)
}

/// A reverse-charge GTA purchase of 10,000.00 from `party`, supplied 5 Oct 2026, opening bill
/// `bill_name`, posted as voucher `id` with `status`.
fn post_purchase(
    api: &mut Api,
    id: u64,
    party: LedgerId,
    bill_name: &str,
    status: VoucherStatus,
) -> VoucherId {
    post_purchase_of(api, id, party, bill_name, status, 1_000_000, false)
}

/// As [`post_purchase`] for `paise`, altering voucher `id` when `alter` is set.
fn post_purchase_of(
    api: &mut Api,
    id: u64,
    party: LedgerId,
    bill_name: &str,
    status: VoucherStatus,
    paise: i64,
    alter: bool,
) -> VoucherId {
    let mut v = Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Purchase),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: RECEIPT,
        status,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(29)),
        reverse_charge: true,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(GTA, DrCr::Dr, paise)].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    v.rare.supply_date = Some(RECEIPT);
    let gst = ok(api.invoice_gst(&v));
    let mut lines = gst.ledger_lines;
    lines[0].bills = vec![bill(BillRefKind::New, bill_name, DrCr::Cr, paise)].into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(gst.stored));
    let command = if alter {
        Command::AlterVoucher(v)
    } else {
        Command::PostVoucher(v)
    };
    let _ = ok(api.execute(command));
    VoucherId(id)
}

/// A payment of `paise` to `party` on 25 Oct 2026 carrying `bills` on the party line.
fn post_payment(
    api: &mut Api,
    id: u64,
    party: LedgerId,
    paise: i64,
    bills: Vec<BillAllocation>,
) -> VoucherId {
    let mut party_line = line(party, DrCr::Dr, paise);
    party_line.bills = bills.into();
    let v = Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Payment),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 10 - 25),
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

fn text(doc: &PrintedDocument) -> String {
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.as_str()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn setup() -> PrintSetup {
    PrintSetup::default()
}

fn issue(
    api: &mut Api,
    id: VoucherId,
    serial: &str,
    on: Date,
) -> Result<Outcome<PrintedDocument>, ApiError> {
    api.issue_rcm_self_invoice(id, serial, on, RECEIPT, &setup())
}

const OCT_20: Date = date!(2026 - 10 - 20);

#[test]
fn an_issued_invoice_reads_back_with_its_number_and_dates() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let before = api.rcm_card_status(id).unwrap();
    assert_eq!(before.self_invoice.issued, None);
    assert_eq!(before.self_invoice.refusal, None);
    assert_eq!(
        before.self_invoice.next_serial, None,
        "none issued: nothing offered"
    );
    let made = text(&ok(issue(&mut api, id, "RC/26-27/0001", OCT_20)));
    assert!(made.contains("RC/26-27/0001"), "{made}");
    let status = api.rcm_card_status(id).unwrap();
    let issued = status.self_invoice.issued.unwrap();
    assert_eq!(issued.serial, "RC/26-27/0001");
    assert_eq!(issued.issued_on, OCT_20);
    assert_eq!(issued.receipt, Some(RECEIPT));
    assert_eq!(status.self_invoice.altered, None);
    // Opening it again shows the same number, dates and figures (250.00 each, last day 4 Nov 2026).
    let again = text(&ok(api.rcm_self_invoice_issued(id, &setup())));
    for needle in ["RC/26-27/0001", "20-10-2026", "250.00", "04-11-2026"] {
        assert!(again.contains(needle), "missing {needle}: {again}");
    }
}

#[test]
fn issuing_twice_is_refused_and_keeps_the_first() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, id, "RC/26-27/0001", OCT_20));
    let reason = refusal(issue(&mut api, id, "RC/26-27/0002", OCT_20));
    assert!(
        reason.contains("issued already as RC/26-27/0001"),
        "{reason}"
    );
    let issued = api
        .rcm_card_status(id)
        .unwrap()
        .self_invoice
        .issued
        .unwrap();
    assert_eq!(issued.serial, "RC/26-27/0001");
}

#[test]
fn a_number_already_issued_in_the_year_is_refused_whatever_its_case() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let b = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "RC/26-27/0001", OCT_20));
    let reason = refusal(issue(&mut api, b, "rc/26-27/0001", date!(2027 - 03 - 20)));
    assert!(reason.contains("already issued"), "{reason}");
    assert!(reason.contains("2026-27"), "{reason}");
    assert_eq!(api.rcm_card_status(b).unwrap().self_invoice.issued, None);
}

#[test]
fn the_next_number_follows_the_last_one_of_the_year_only() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "RC/26-27/0009", OCT_20));
    let year = |d| {
        api.rcm_next_serial(ledgerly_api::RcmDocKind::SelfInvoice, d)
            .unwrap()
    };
    assert_eq!(
        year(date!(2026 - 11 - 01)).as_deref(),
        Some("RC/26-27/0010")
    );
    // Another financial year has none issued: nothing is offered.
    assert_eq!(year(date!(2027 - 04 - 10)), None);
    // The payment vouchers have a list of their own.
    let pay = ledgerly_api::RcmDocKind::PaymentVoucher;
    assert_eq!(api.rcm_next_serial(pay, OCT_20).unwrap(), None);
    // The card offers it for the second purchase.
    let status = api.rcm_card_status(ledgerly_core::VoucherId(2)).unwrap();
    assert_eq!(
        status.self_invoice.next_serial.as_deref(),
        Some("RC/26-27/0010")
    );
}

#[test]
fn a_number_without_trailing_digits_offers_no_next_number() {
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "ALPHA", OCT_20));
    let kind = ledgerly_api::RcmDocKind::SelfInvoice;
    assert_eq!(api.rcm_next_serial(kind, OCT_20).unwrap(), None);
}

#[test]
fn the_same_number_is_allowed_in_the_next_financial_year() {
    // 10 April 2027 is in 2027-28; 20 October 2026 is in 2026-27.
    let (_dir, mut api) = books();
    let a = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let b = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, a, "RC/1", OCT_20));
    let _ = ok(issue(&mut api, b, "RC/1", date!(2027 - 04 - 10)));
}

#[test]
fn another_company_registration_numbers_on_its_own() {
    // The number list is kept per GSTIN: a company under another GSTIN starts its own series.
    // (A company with two GSTINs is refused as before, so another GSTIN means another file.)
    let (_dir1, mut one) = books();
    let a = post_purchase(&mut one, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut one, a, "RC/1", OCT_20));
    let (_dir2, mut two) = books();
    let b = post_purchase(&mut two, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut two, b, "RC/1", OCT_20));
}

#[test]
fn a_purchase_altered_after_issue_is_not_shown_under_the_issued_number() {
    // 12,000.00 at 5% is 300.00 CGST and 300.00 SGST, not the 250.00 issued.
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = ok(issue(&mut api, id, "RC/26-27/0001", OCT_20));
    let _ = post_purchase_of(
        &mut api,
        1,
        TRANSPORTER,
        "INV-1",
        VoucherStatus::Regular,
        1_200_000,
        true,
    );
    let reason = refusal(api.rcm_self_invoice_issued(id, &setup()));
    assert!(reason.contains("altered after"), "{reason}");
    assert!(reason.contains("RC/26-27/0001"), "{reason}");
    let status = api.rcm_card_status(id).unwrap();
    assert!(status.self_invoice.altered.is_some());
    assert_eq!(status.self_invoice.issued.unwrap().serial, "RC/26-27/0001");
}

#[test]
fn a_registered_supplier_gets_the_engines_reason_and_nothing_is_stored() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, REGISTERED, "INV-1", VoucherStatus::Regular);
    let status = api.rcm_card_status(id).unwrap();
    assert!(
        status
            .self_invoice
            .refusal
            .unwrap()
            .contains("supplier is registered")
    );
    let reason = refusal(issue(&mut api, id, "RC/1", OCT_20));
    assert!(reason.contains("supplier is registered"), "{reason}");
    assert_eq!(api.rcm_card_status(id).unwrap().self_invoice.issued, None);
}

#[test]
fn a_payment_voucher_is_numbered_apart_from_the_invoice() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let pay = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 1_000_000)],
    );
    let status = api.rcm_card_status(p).unwrap();
    assert_eq!(status.payments.len(), 1);
    assert_eq!(status.payments[0].payment, pay);
    assert_eq!(status.payments[0].date, date!(2026 - 10 - 25));
    assert_eq!(status.payments[0].status.refusal, None);
    // The invoice and the payment voucher may both be "RC/1": they are two lists.
    let _ = ok(issue(&mut api, p, "RC/1", OCT_20));
    let made = text(&ok(api.issue_rcm_payment_voucher(p, pay, "RC/1", &setup())));
    for needle in ["RC/1", "25-10-2026", "250.00"] {
        assert!(made.contains(needle), "missing {needle}: {made}");
    }
    let issued = api.rcm_card_status(p).unwrap().payments[0]
        .status
        .issued
        .clone()
        .unwrap();
    assert_eq!(issued.serial, "RC/1");
    assert_eq!(issued.issued_on, date!(2026 - 10 - 25));
    assert_eq!(issued.receipt, None);
    let again = text(&ok(api.rcm_payment_voucher_issued(p, pay, &setup())));
    assert!(again.contains("25-10-2026"), "{again}");
    // A second payment voucher of the year may not reuse the number.
    let p2 = post_purchase(&mut api, 3, TRANSPORTER, "INV-3", VoucherStatus::Regular);
    let pay2 = post_payment(
        &mut api,
        4,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::Against, "INV-3", DrCr::Dr, 1_000_000)],
    );
    let reason = refusal(api.issue_rcm_payment_voucher(p2, pay2, "rc/1", &setup()));
    assert!(reason.contains("already issued"), "{reason}");
    let next = api
        .rcm_next_serial(
            ledgerly_api::RcmDocKind::PaymentVoucher,
            date!(2026 - 10 - 25),
        )
        .unwrap();
    // "RC/1": trailing digits "1" plus one is "RC/2".
    assert_eq!(next.as_deref(), Some("RC/2"));
}

#[test]
fn a_part_payment_is_listed_with_the_engines_reason() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _ = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        500_000,
        vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 500_000)],
    );
    let status = api.rcm_card_status(p).unwrap();
    let why = status.payments[0].status.refusal.clone().unwrap();
    assert!(why.contains("not the whole"), "{why}");
}
