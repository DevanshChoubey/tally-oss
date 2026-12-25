//! Round s68: the recipient's invoice (Rule 46) and the payment voucher (Rule 52) for a
//! reverse-charge purchase, printed from the saved books.
//!
//! Provenance: `derived`.
//! * Rules 46 and 52 of the CGST Rules, 2017, Part A, read 2026-12-18 on cbic-gst.gov.in (the
//!   24.09.2021 compilation): the particulars listed in each document's page.
//! * Rule 47A (Notification 20/2024-CT, as read in round s23): the invoice is issued within thirty
//!   days of receipt, so a receipt on 5 October 2026 gives 4 November 2026 as the last day.
//! * Tax: GTA freight, SAC 996791 at 5 per cent under 13/2017-CT(R) sl.1, supplier and place of
//!   supply both Karnataka: CGST 2.5% and SGST 2.5% of 10,000.00 = 250.00 each (the same
//!   derivation as `s23_rcm_purchase.rs`).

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
        closing_values: Vec::new(),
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
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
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
            type_changes: Vec::new(),
            address: None,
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
        ledger_lines: vec![line(GTA, DrCr::Dr, 1_000_000)].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    v.rare.supply_date = Some(RECEIPT);
    let gst = ok(api.invoice_gst(&v));
    let mut lines = gst.ledger_lines;
    lines[0].bills = vec![bill(BillRefKind::New, bill_name, DrCr::Cr, 1_000_000)].into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(gst.stored));
    let _ = ok(api.execute(Command::PostVoucher(v)));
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

fn invoice(api: &Api, id: VoucherId, serial: &str) -> Result<Outcome<PrintedDocument>, ApiError> {
    api.rcm_self_invoice(
        id,
        serial,
        date!(2026 - 10 - 20),
        RECEIPT,
        &PrintSetup::default(),
    )
}

#[test]
fn a_complete_self_invoice_prints_every_particular_and_the_working_tax() {
    // Derivation in the file header: 250.00 CGST and 250.00 SGST on 10,000.00; last day 4 Nov 2026.
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let t = text(&ok(invoice(&api, id, "RC/26-27/1")));
    for needle in [
        "RC/26-27/1",
        "20-10-2026",
        "Road Transporter",
        "12 Main Road",
        "not registered",
        "Test Traders",
        "996791",
        "10,000.00",
        "250.00",
        "Karnataka (29)",
        "Yes",
        "04-11-2026",
    ] {
        assert!(t.contains(needle), "missing {needle}: {t}");
    }
}

#[test]
fn a_serial_over_sixteen_characters_is_refused() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let reason = refusal(invoice(&api, id, "12345678901234567"));
    assert!(reason.contains("17 characters"), "{reason}");
}

#[test]
fn a_missing_supplier_address_is_named() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, NO_ADDRESS, "INV-1", VoucherStatus::Regular);
    let reason = refusal(invoice(&api, id, "RC-1"));
    assert!(reason.contains("the supplier's address"), "{reason}");
}

#[test]
fn a_registered_supplier_gets_no_self_invoice() {
    // s.31(3)(f) covers a supplier who is not registered; a registered one invoices.
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, REGISTERED, "INV-1", VoucherStatus::Regular);
    let reason = refusal(invoice(&api, id, "RC-1"));
    assert!(reason.contains("supplier is registered"), "{reason}");
}

#[test]
fn an_optional_purchase_is_refused() {
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Optional);
    let reason = refusal(invoice(&api, id, "RC-1"));
    assert!(reason.contains("optional"), "{reason}");
}

#[test]
fn a_purchase_post_dated_after_the_document_is_refused() {
    // The purchase is dated 5 Oct 2026; a document dated 1 Oct 2026 is before it enters the books.
    let (_dir, mut api) = books();
    let id = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::PostDated);
    let out = api.rcm_self_invoice(
        id,
        "RC-1",
        date!(2026 - 10 - 01),
        date!(2026 - 10 - 01),
        &PrintSetup::default(),
    );
    let reason = refusal(out);
    assert!(reason.contains("post-dated"), "{reason}");
}

#[test]
fn a_payment_of_the_whole_bill_prints_a_payment_voucher() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let pay = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 1_000_000)],
    );
    let t = text(&ok(api.rcm_payment_voucher(
        p,
        pay,
        "PV-1",
        &PrintSetup::default(),
    )));
    for needle in [
        "PV-1",
        "25-10-2026",
        "Road Transporter",
        "10,000.00",
        "250.00",
    ] {
        assert!(t.contains(needle), "missing {needle}: {t}");
    }
}

#[test]
fn a_payment_of_another_bill_is_refused() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let _other = post_purchase(&mut api, 2, TRANSPORTER, "INV-2", VoucherStatus::Regular);
    let pay = post_payment(
        &mut api,
        3,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::Against, "INV-2", DrCr::Dr, 1_000_000)],
    );
    let reason = refusal(api.rcm_payment_voucher(p, pay, "PV-1", &PrintSetup::default()));
    assert!(reason.contains("another bill"), "{reason}");
}

#[test]
fn an_on_account_payment_is_refused() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let pay = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        1_000_000,
        vec![bill(BillRefKind::OnAccount, "", DrCr::Dr, 1_000_000)],
    );
    let reason = refusal(api.rcm_payment_voucher(p, pay, "PV-1", &PrintSetup::default()));
    assert!(reason.contains("on account"), "{reason}");
}

// Round s89 (was `a_part_payment_is_refused`): a part payment now has its voucher.
// derived: 5,000.00 of the 10,000.00 bill at 2.5% central and 2.5% state tax is 125.00 of each.
#[test]
fn a_part_payment_prints_a_voucher_for_the_part() {
    let (_dir, mut api) = books();
    let p = post_purchase(&mut api, 1, TRANSPORTER, "INV-1", VoucherStatus::Regular);
    let pay = post_payment(
        &mut api,
        2,
        TRANSPORTER,
        500_000,
        vec![bill(BillRefKind::Against, "INV-1", DrCr::Dr, 500_000)],
    );
    let t = text(&ok(api.rcm_payment_voucher(
        p,
        pay,
        "PV-1",
        &PrintSetup::default(),
    )));
    for needle in ["PV-1", "5,000.00", "125.00", "10,000.00"] {
        assert!(t.contains(needle), "missing {needle}: {t}");
    }
}
