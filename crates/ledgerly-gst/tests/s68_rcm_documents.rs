//! Round s68 tests: the particulars of the recipient's invoice (Rule 46) and the payment voucher
//! (Rule 52) for a reverse-charge purchase.
//!
//! Provenance: `derived`.
//! * Rule 46 and Rule 52 of the CGST Rules, 2017, Part A, read 2026-12-18 on cbic-gst.gov.in (the
//!   24.09.2021 compilation). Rule 46(g) and (i) ask for the HSN/SAC and the quantity; Rule 52 asks
//!   for neither. Rule 46(b) and 52(b): a serial of at most sixteen characters.
//! * Rule 47A (as read in round s23): thirty days from receipt. Received 5 October 2026: 5 Oct + 30
//!   days = 4 November 2026. A receipt on 31 October 2024 is before the rule and has no known limit.
//! * Tax: the document carries the reverse-charge working's figure, so the fixture states it by
//!   hand: GTA freight, SAC 996791 at 5%, intra-state, taxable 10,000.00 = 1,000,000 paise, CGST
//!   2.5% = 250.00 and SGST 2.5% = 250.00 (25,000 paise each).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CompanyId, Date, Decimal, Gstin, Hsn, LedgerId, Outcome, Paise, Rate, SignedAmount, StateCode,
    VoucherId, VoucherTypeId,
};
use ledgerly_gst::compute::{LineSource, TaxHeads, TaxTotals};
use ledgerly_gst::rcm::{RcmItc, RcmLine, RcmPayable};
use ledgerly_gst::rcm_documents::{
    DocumentInputs, payment_voucher, payment_voucher_after, self_invoice,
};
use ledgerly_model::{
    Address, Company, EntityKind, Features, GstClassification, GstRegistration, Ledger, Masters,
    NegativeStockPolicy, PartyDetails, RegistrationType, Taxability, Voucher, VoucherMode,
    VoucherStatus,
};
use time::macros::date;

const SUPPLIER: LedgerId = LedgerId(40);
const GTA: LedgerId = LedgerId(41);
const RECEIPT: Date = date!(2026 - 10 - 05);
const ISSUED: Date = date!(2026 - 10 - 20);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn address() -> Address {
    Address {
        lines: vec!["12 Main Road".to_owned()],
        pincode: Some("560001".to_owned()),
        state: Some(state(29)),
        country: String::new(),
    }
}

fn ledger(id: LedgerId, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: None,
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

fn supplier(registration: RegistrationType, address: Address) -> Ledger {
    Ledger {
        party: Some(PartyDetails {
            registration,
            gstin: if registration == RegistrationType::Regular {
                Some(Gstin::parse("29ABCDE1234F1ZW").unwrap())
            } else {
                None
            },
            pan: None,
            state: Some(state(29)),
            address,
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..ledger(SUPPLIER, "Road Transporter")
    }
}

fn gta(hsn: Option<&str>) -> Ledger {
    Ledger {
        gst: Some(GstClassification {
            hsn: hsn.map(|h| Hsn::parse(h).unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(5))),
            nature: None,
            reverse_charge: true,
        }),
        ..ledger(GTA, "GTA freight")
    }
}

fn masters(
    registration: RegistrationType,
    supplier_address: Address,
    hsn: Option<&str>,
) -> Masters {
    let mut m = Masters::default();
    m.ledgers
        .insert(SUPPLIER, supplier(registration, supplier_address));
    m.ledgers.insert(GTA, gta(hsn));
    m
}

fn company(registrations: usize, address: Address) -> Company {
    let reg = || GstRegistration {
        gstin: Gstin::parse("29ABCDE1234F1ZW").unwrap(),
        state: state(29),
        effective_from: date!(2017 - 07 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    };
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address,
        state: state(29),
        pan: None,
        registrations: (0..registrations).map(|_| reg()).collect(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn purchase(status: VoucherStatus) -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(1),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: RECEIPT,
        status,
        mode: VoucherMode::AccountingInvoice,
        party: Some(SUPPLIER),
        place_of_supply: Some(state(29)),
        reverse_charge: true,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// What the reverse-charge working returns for the fixture purchase, written out by hand.
fn payable() -> RcmPayable {
    RcmPayable {
        pack_version: "test".to_owned(),
        class_id: "gta".to_owned(),
        legal_ref: "13/2017-CT(R) sl.1".to_owned(),
        heads: TaxHeads::CgstSgst,
        lines: vec![RcmLine {
            source: LineSource::Ledger { ledger: GTA },
            taxable: Paise::new(1_000_000),
            rate_percent: Decimal::from(5),
            cgst: Decimal::new(250, 0),
            sgst: Decimal::new(250, 0),
            utgst: Decimal::ZERO,
            igst: Decimal::ZERO,
        }],
        taxable_total: Paise::new(1_000_000),
        totals: TaxTotals {
            cgst: Paise::new(25_000),
            sgst: Paise::new(25_000),
            utgst: Paise::ZERO,
            igst: Paise::ZERO,
            cess: Paise::ZERO,
        },
        itc: RcmItc::AfterTaxPaid,
        marked_on_voucher: true,
        declared: None,
    }
}

struct Fixture {
    voucher: Voucher,
    masters: Masters,
    company: Company,
    payable: RcmPayable,
}

impl Fixture {
    fn standard() -> Self {
        Fixture {
            voucher: purchase(VoucherStatus::Regular),
            masters: masters(RegistrationType::Unregistered, address(), Some("996791")),
            company: company(1, address()),
            payable: payable(),
        }
    }

    fn inputs<'a>(&'a self, serial: &'a str, issued_on: Date, receipt: Date) -> DocumentInputs<'a> {
        DocumentInputs {
            voucher: &self.voucher,
            masters: &self.masters,
            company: &self.company,
            payable: &self.payable,
            serial,
            issued_on,
            receipt,
        }
    }
}

fn refusal<T: std::fmt::Debug>(out: Outcome<T>) -> String {
    match out {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(v) => panic!("expected a refusal, got {v:?}"),
    }
}

fn value<T: std::fmt::Debug>(out: Outcome<T>) -> T {
    match out {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("expected a value, got {u:?}"),
    }
}

#[test]
fn a_complete_self_invoice_carries_the_working_tax_and_the_rule_47a_day() {
    let f = Fixture::standard();
    let d = value(self_invoice(&f.inputs("RC/26-27/1", ISSUED, RECEIPT)));
    assert_eq!(d.serial, "RC/26-27/1");
    assert_eq!(d.supplier.name, "Road Transporter");
    assert_eq!(d.supplier.address, "12 Main Road, 560001");
    assert_eq!(d.supplier.gstin, None);
    assert_eq!(d.recipient.name, "Test Traders");
    assert!(d.recipient.gstin.is_some());
    assert_eq!(d.lines.len(), 1);
    assert_eq!(d.lines[0].hsn_sac.as_deref(), Some("996791"));
    assert_eq!(d.lines[0].taxable, Paise::new(1_000_000));
    assert_eq!(d.taxable_total, Paise::new(1_000_000));
    assert_eq!(d.tax.cgst, Paise::new(25_000));
    assert_eq!(d.tax.sgst, Paise::new(25_000));
    assert_eq!(d.place_of_supply, state(29));
    assert!(d.reverse_charge);
    assert_eq!(d.due_by, Outcome::Value(date!(2026 - 11 - 04)));
}

#[test]
fn a_receipt_before_rule_47a_still_builds_with_no_known_last_day() {
    let mut f = Fixture::standard();
    f.voucher.date = date!(2024 - 10 - 31);
    let d = value(self_invoice(&f.inputs(
        "RC-1",
        date!(2024 - 11 - 05),
        date!(2024 - 10 - 31),
    )));
    assert!(matches!(d.due_by, Outcome::Unsupported(_)));
}

#[test]
fn a_registered_supplier_gets_no_self_invoice_but_does_get_a_payment_voucher() {
    let mut f = Fixture::standard();
    f.masters = masters(RegistrationType::Regular, address(), Some("996791"));
    let reason = refusal(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT)));
    assert!(reason.contains("supplier is registered"), "{reason}");
    let d = value(payment_voucher(
        &f.inputs("PV-1", ISSUED, RECEIPT),
        Paise::new(1_000_000),
    ));
    assert!(d.supplier.gstin.is_some());
}

#[test]
fn a_missing_particular_is_named() {
    let mut f = Fixture::standard();
    f.company = company(1, Address::default());
    f.masters = masters(
        RegistrationType::Unregistered,
        Address::default(),
        Some("996791"),
    );
    let reason = refusal(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT)));
    assert!(reason.contains("the supplier's address"), "{reason}");
    assert!(reason.contains("the company's address"), "{reason}");
}

#[test]
fn a_company_with_several_gstins_is_refused() {
    let mut f = Fixture::standard();
    f.company = company(2, address());
    let reason = refusal(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT)));
    assert!(reason.contains("several GSTINs"), "{reason}");
}

#[test]
fn a_payment_voucher_needs_no_hsn_but_the_self_invoice_does() {
    // Rule 52 lists no HSN/SAC; Rule 46(g) does.
    let mut f = Fixture::standard();
    f.masters = masters(RegistrationType::Unregistered, address(), None);
    let reason = refusal(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT)));
    assert!(reason.contains("the HSN/SAC of 'GTA freight'"), "{reason}");
    let d = value(payment_voucher(
        &f.inputs("PV-1", ISSUED, RECEIPT),
        Paise::new(1_000_000),
    ));
    assert_eq!(d.amount_paid, Paise::new(1_000_000));
    assert_eq!(d.tax.cgst, Paise::new(25_000));
    assert_eq!(d.tax.sgst, Paise::new(25_000));
}

// Round s89 (was `a_part_payment_is_refused`): a part payment now has its voucher.
// derived: Rule 52(f) and (h) ask for the amount paid and the tax payable on it. 5,000.00 of the
// 10,000.00 at 2.5% central and 2.5% state tax is 125.00 of each (12,500 paise).
#[test]
fn a_part_payment_carries_the_tax_on_the_amount_paid() {
    let f = Fixture::standard();
    let d = value(payment_voucher(
        &f.inputs("PV-1", ISSUED, RECEIPT),
        Paise::new(500_000),
    ));
    assert_eq!(d.amount_paid, Paise::new(500_000));
    assert_eq!(d.paid_before, Paise::ZERO);
    assert_eq!(d.purchase_value, Paise::new(1_000_000));
    assert_eq!(d.tax.cgst, Paise::new(12_500));
    assert_eq!(d.tax.sgst, Paise::new(12_500));
}

// derived: three payments of 3,333.33, 3,333.33 and 3,333.34 against 10,000.00 (tax 250.00 each
// head). Tax up to the first: 333,333 paise x 2.5% = 8,333.325 -> 8,333. Up to the second:
// 666,666 x 2.5% = 16,666.65 -> 16,667, so the second payment's tax is 16,667 - 8,333 = 8,334.
// Up to the third (the whole): 25,000, so the third is 25,000 - 16,667 = 8,333. 8,333 + 8,334 +
// 8,333 = 25,000. Rounding each payment alone would give 8,333 three times, which is 249.99.
#[test]
fn three_part_payments_add_up_to_the_working_tax_with_the_remainder_placed() {
    let f = Fixture::standard();
    let tax = |paid: i64, before: i64| {
        value(payment_voucher_after(
            &f.inputs("PV-1", ISSUED, RECEIPT),
            Paise::new(paid),
            Paise::new(before),
        ))
        .tax
    };
    let (first, second, third) = (
        tax(333_333, 0),
        tax(333_333, 333_333),
        tax(333_334, 666_666),
    );
    assert_eq!(first.cgst, Paise::new(8_333));
    assert_eq!(second.cgst, Paise::new(8_334));
    assert_eq!(third.cgst, Paise::new(8_333));
    assert_eq!(second.sgst, Paise::new(8_334));
}

#[test]
fn payments_over_the_value_of_the_purchase_are_refused() {
    let f = Fixture::standard();
    let reason = refusal(payment_voucher_after(
        &f.inputs("PV-2", ISSUED, RECEIPT),
        Paise::new(600_000),
        Paise::new(500_000),
    ));
    assert!(reason.contains("more than the value"), "{reason}");
}

// A part payment of a purchase with two rates cannot say which line it settles.
#[test]
fn a_part_payment_of_a_purchase_at_two_rates_is_refused() {
    let mut f = Fixture::standard();
    let mut second = f.payable.lines[0].clone();
    second.rate_percent = Decimal::from(12);
    f.payable.lines.push(second);
    let reason = refusal(payment_voucher(
        &f.inputs("PV-1", ISSUED, RECEIPT),
        Paise::new(500_000),
    ));
    assert!(reason.contains("different rates"), "{reason}");
}

// Two GSTINs, the second taking effect in 2027: only the first is in force on 5 Oct 2026, so the
// documents carry it. With both in force the books cannot say, and the document is refused.
#[test]
fn the_gstin_in_force_on_the_purchase_date_is_used() {
    let mut f = Fixture::standard();
    f.company = company(2, address());
    f.company.registrations[1].effective_from = date!(2027 - 01 - 01);
    let d = value(payment_voucher(
        &f.inputs("PV-1", ISSUED, RECEIPT),
        Paise::new(1_000_000),
    ));
    assert_eq!(d.recipient.gstin.as_deref(), Some("29ABCDE1234F1ZW"));
}

// provenance: derived. Rule 52 asks for the recipient's address and GSTIN; the address on record is
// of the company's first GSTIN, so a purchase in force under the second alone has none to show.
#[test]
fn a_purchase_under_the_second_gstin_alone_is_refused() {
    let mut f = Fixture::standard();
    f.company = company(2, address());
    f.company.registrations[0].effective_from = date!(2027 - 01 - 01);
    // A GSTIN of its own (round s111): the address is looked up by GSTIN, and no company holds one
    // GSTIN twice.
    f.company.registrations[1].gstin = Gstin::parse("29ABCDE1234F2ZV").unwrap();
    let reason = refusal(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT)));
    assert!(reason.contains("several GSTINs"), "{reason}");
}

#[test]
fn an_optional_purchase_is_refused_for_both_documents() {
    let mut f = Fixture::standard();
    f.voucher = purchase(VoucherStatus::Optional);
    assert!(refusal(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT))).contains("optional"));
    assert!(
        refusal(payment_voucher(
            &f.inputs("PV-1", ISSUED, RECEIPT),
            Paise::new(1_000_000)
        ))
        .contains("optional")
    );
}

#[test]
fn a_post_dated_purchase_counts_from_its_own_date() {
    let mut f = Fixture::standard();
    f.voucher = purchase(VoucherStatus::PostDated);
    // Dated 5 Oct 2026: a document of 1 Oct 2026 comes before it enters the books...
    let early = date!(2026 - 10 - 01);
    assert!(refusal(self_invoice(&f.inputs("RC-1", early, early))).contains("post-dated"));
    // ...and one of 20 Oct 2026 comes after.
    value(self_invoice(&f.inputs("RC-1", ISSUED, RECEIPT)));
}

#[test]
fn a_document_dated_before_the_receipt_is_refused() {
    let f = Fixture::standard();
    let reason = refusal(self_invoice(&f.inputs(
        "RC-1",
        date!(2026 - 10 - 04),
        RECEIPT,
    )));
    assert!(
        reason.contains("before the day the supply was received"),
        "{reason}"
    );
}

#[test]
fn a_serial_the_rule_does_not_allow_is_refused() {
    let f = Fixture::standard();
    let reason = refusal(self_invoice(&f.inputs("RC 1", ISSUED, RECEIPT)));
    assert!(reason.contains("' '"), "{reason}");
}
