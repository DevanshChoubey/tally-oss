//! Round s77: a company with an input and an output ledger for the same tax head.
//!
//! Provenance: `derived`.
//! * Who picks the ledger: the product's pages for a sale and a purchase say the user selects the
//!   tax ledgers on the voucher ("Select the CGST and SGST ledgers", "Select the IGST ledger";
//!   <https://help.tallysolutions.com/tally-prime/gst-regular-sales/gst-sales-tally/> and
//!   <https://help.tallysolutions.com/tally-prime/gst-purchase/gst-purchases-tally/>, read
//!   2026-12-20). They say nothing of filling the ledgers in or remembering them, and nothing of
//!   input or output, so the books ask and never guess from a name.
//! * Tax: Service Charges at the 18 per cent slab (bundled pack entry `slab.eighteen`), intra-State
//!   (company and buyer in State 29): CGST 9% and SGST 9%. On Rs 10,000.00 that is 900.00 each
//!   (10,000.00 x 9 / 100), the invoice Rs 11,800.00 (10,000.00 + 900.00 + 900.00), no round-off.
//!   On Rs 20,000.00: 1,800.00 each, Rs 23,600.00. Inter-State (buyer in 27): IGST 18% of
//!   10,000.00 = 1,800.00, Rs 11,800.00 (IGST Act s.5, s.7 and s.8 for the split).
//! * The posted total of a head does not depend on the ledger it is posted to: it is the engine's
//!   figure above for any ledger chosen.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, TaxLedgerPicks, TaxLedgerQuestion, saved_tax_picks};
use ledgerly_core::{
    Clock, CompanyId, Decimal, DrCr, GroupId, Gstin, LedgerId, Outcome, Paise, Rate, SignedAmount,
    StateCode, VoucherId, VoucherTypeId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    TaxDetails, TaxLedgerKind, Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const COMPANY: &str = "29ABCDE1234F1Z";
const KA_BUYER: LedgerId = LedgerId(10);
const MH_BUYER: LedgerId = LedgerId(11);
const SUPPLIER: LedgerId = LedgerId(12);
const SERVICES: LedgerId = LedgerId(20);
const PURCHASES: LedgerId = LedgerId(21);
const OUT_CGST: LedgerId = LedgerId(30);
const OUT_SGST: LedgerId = LedgerId(31);
const IGST: LedgerId = LedgerId(32);
const IN_CGST: LedgerId = LedgerId(33);
const IN_SGST: LedgerId = LedgerId(34);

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

fn party(id: LedgerId, name: &str, kind: ReservedGroup, gstin: &str, code: u8) -> Ledger {
    Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Regular,
            gstin: Some(gstin_of(gstin)),
            pan: None,
            state: Some(state(code)),
            address: Address::default(),
            price_level: None,
            uin: None,
        }),
        ..plain(id, name, kind)
    }
}

fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind, percent: Option<i64>) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: percent.map(|p| Rate(Decimal::from(p))),
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

fn taxable(l: Ledger) -> Ledger {
    Ledger {
        gst: Some(GstClassification {
            hsn: None,
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
            nature: None,
            reverse_charge: false,
        }),
        ..l
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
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

/// A company with an input and an output ledger for CGST and for SGST, one IGST ledger, a
/// Karnataka and a Maharashtra buyer, a Karnataka supplier, Service Charges (a sales ledger) and
/// Purchase of Services, both taxable at 18 per cent.
fn books_with_two_ledgers_a_head() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let ledgers = vec![
        party(
            KA_BUYER,
            "Ka Buyer",
            ReservedGroup::SundryDebtors,
            "29FGHIJ5678K1Z",
            29,
        ),
        party(
            MH_BUYER,
            "Mh Buyer",
            ReservedGroup::SundryDebtors,
            "27RSTUV3456W1Z",
            27,
        ),
        party(
            SUPPLIER,
            "Supplier",
            ReservedGroup::SundryCreditors,
            "29LMNOP9012Q1Z",
            29,
        ),
        taxable(plain(
            SERVICES,
            "Service Charges",
            ReservedGroup::SalesAccounts,
        )),
        taxable(plain(
            PURCHASES,
            "Purchase of Services",
            ReservedGroup::PurchaseAccounts,
        )),
        tax(OUT_CGST, "Output CGST", TaxLedgerKind::Cgst, None),
        tax(OUT_SGST, "Output SGST", TaxLedgerKind::Sgst, None),
        tax(IGST, "IGST", TaxLedgerKind::Igst, None),
        tax(IN_CGST, "Input CGST", TaxLedgerKind::Cgst, None),
        tax(IN_SGST, "Input SGST", TaxLedgerKind::Sgst, None),
    ];
    for l in ledgers {
        let _ = ok(api.execute(Command::CreateLedger(l)));
    }
    (dir, api)
}

/// An accounting invoice dated 5 Oct 2026 with only its particular typed.
fn accounting(base: BaseVoucherKind, party: LedgerId, pos: u8, particular: LedgerLine) -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: vtype(base),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(pos)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![particular].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn sale(paise: i64) -> Voucher {
    accounting(
        BaseVoucherKind::Sales,
        KA_BUYER,
        29,
        line(SERVICES, DrCr::Cr, paise),
    )
}

fn purchase(paise: i64) -> Voucher {
    accounting(
        BaseVoucherKind::Purchase,
        SUPPLIER,
        29,
        line(PURCHASES, DrCr::Dr, paise),
    )
}

fn out_picks() -> TaxLedgerPicks {
    TaxLedgerPicks {
        cgst: Some(OUT_CGST),
        sgst: Some(OUT_SGST),
        ..TaxLedgerPicks::default()
    }
}

fn in_picks() -> TaxLedgerPicks {
    TaxLedgerPicks {
        cgst: Some(IN_CGST),
        sgst: Some(IN_SGST),
        ..TaxLedgerPicks::default()
    }
}

fn ids(q: &TaxLedgerQuestion) -> Vec<LedgerId> {
    q.candidates.iter().map(|c| c.id).collect()
}

#[test]
fn a_sale_with_two_ledgers_a_head_asks_which_instead_of_refusing_bare() {
    let (_dir, api) = books_with_two_ledgers_a_head();
    let draft = sale(1_000_000);
    // Without a choice the invoice cannot be made.
    let reason = refusal(api.invoice_gst(&draft));
    assert!(reason.contains("exactly one ledger"), "{reason}");
    // The question lists the two ledgers of CGST and of SGST, in the order of their ids.
    let asked = ok(api.tax_ledger_questions(&draft, &TaxLedgerPicks::default()));
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].head, "CGST");
    assert_eq!(ids(&asked[0]), vec![OUT_CGST, IN_CGST]);
    assert_eq!(asked[1].head, "SGST");
    assert_eq!(ids(&asked[1]), vec![OUT_SGST, IN_SGST]);
    assert_eq!(asked[0].candidates[0].name, "Output CGST");
    // Once both are chosen, nothing is asked.
    assert_eq!(
        ok(api.tax_ledger_questions(&draft, &out_picks())),
        Vec::<TaxLedgerQuestion>::new()
    );
}

#[test]
fn a_sale_on_the_output_ledgers_posts_900_and_900() {
    // Rs 10,000.00 at 9% + 9% = 900.00 + 900.00; the invoice is Rs 11,800.00 (see the top).
    let (_dir, mut api) = books_with_two_ledgers_a_head();
    let draft = sale(1_000_000);
    let built = ok(api.invoice_gst_picked(&draft, &[], &out_picks()));
    assert_eq!(built.invoice_total, Paise::new(1_180_000));
    assert_eq!(
        built.ledger_lines,
        vec![
            line(KA_BUYER, DrCr::Dr, 1_180_000),
            line(SERVICES, DrCr::Cr, 1_000_000),
            line(OUT_CGST, DrCr::Cr, 90_000),
            line(OUT_SGST, DrCr::Cr, 90_000),
        ]
    );
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap();
    let on: Vec<_> = posted
        .gst
        .unwrap()
        .lines
        .iter()
        .map(|l| (l.ledger, l.tax))
        .collect();
    assert_eq!(
        on,
        vec![
            (OUT_CGST, Paise::new(90_000)),
            (OUT_SGST, Paise::new(90_000))
        ]
    );
}

#[test]
fn a_purchase_on_the_input_ledgers_posts_the_same_figures_on_the_debit_side() {
    // The same Rs 10,000.00 bought: 900.00 + 900.00 debited, the invoice Rs 11,800.00 owed.
    let (_dir, mut api) = books_with_two_ledgers_a_head();
    let draft = purchase(1_000_000);
    let built = ok(api.invoice_gst_picked(&draft, &[], &in_picks()));
    assert_eq!(built.invoice_total, Paise::new(1_180_000));
    assert_eq!(
        built.ledger_lines,
        vec![
            line(SUPPLIER, DrCr::Cr, 1_180_000),
            line(PURCHASES, DrCr::Dr, 1_000_000),
            line(IN_CGST, DrCr::Dr, 90_000),
            line(IN_SGST, DrCr::Dr, 90_000),
        ]
    );
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    assert!(ok(api.execute(Command::PostVoucher(v))).posted.is_some());
}

#[test]
fn the_amount_of_a_head_is_the_same_whichever_ledger_is_chosen() {
    // Choosing the input ledgers for a sale is the user's choice to make (the books do not read
    // "input" or "output" from a name); the engine's 900.00 does not change with it.
    let (_dir, api) = books_with_two_ledgers_a_head();
    let draft = sale(1_000_000);
    let on_out = ok(api.invoice_gst_picked(&draft, &[], &out_picks()));
    let on_in = ok(api.invoice_gst_picked(&draft, &[], &in_picks()));
    assert_eq!(on_out.invoice_total, on_in.invoice_total);
    assert_eq!(on_out.breakup.totals, on_in.breakup.totals);
    assert_eq!(on_in.ledger_lines[2], line(IN_CGST, DrCr::Cr, 90_000));
    assert_eq!(on_in.ledger_lines[3], line(IN_SGST, DrCr::Cr, 90_000));
}

#[test]
fn a_head_with_one_ledger_is_unchanged_and_asks_nothing() {
    // Inter-State: IGST 18% of 10,000.00 = 1,800.00; IGST has the one ledger, so the two CGST
    // ledgers do not matter and no choice is needed.
    let (_dir, api) = books_with_two_ledgers_a_head();
    let draft = accounting(
        BaseVoucherKind::Sales,
        MH_BUYER,
        27,
        line(SERVICES, DrCr::Cr, 1_000_000),
    );
    assert_eq!(
        ok(api.tax_ledger_questions(&draft, &TaxLedgerPicks::default())),
        Vec::<TaxLedgerQuestion>::new()
    );
    let built = ok(api.invoice_gst(&draft));
    assert_eq!(
        built.ledger_lines,
        vec![
            line(MH_BUYER, DrCr::Dr, 1_180_000),
            line(SERVICES, DrCr::Cr, 1_000_000),
            line(IGST, DrCr::Cr, 180_000),
        ]
    );
}

#[test]
fn a_ledger_of_another_head_is_refused_with_the_reason() {
    let (_dir, api) = books_with_two_ledgers_a_head();
    let wrong = TaxLedgerPicks {
        cgst: Some(OUT_SGST),
        sgst: Some(OUT_SGST),
        ..TaxLedgerPicks::default()
    };
    let reason = refusal(api.invoice_gst_picked(&sale(1_000_000), &[], &wrong));
    assert!(
        reason.contains("'Output SGST' is not a CGST tax ledger"),
        "{reason}"
    );
}

#[test]
fn a_ledger_fixed_to_another_rate_is_refused_with_the_reason() {
    // A CGST ledger fixed to 6% cannot take the 9% CGST of an 18% sale.
    let (_dir, mut api) = books_with_two_ledgers_a_head();
    let six = LedgerId(35);
    let _ = ok(api.execute(Command::CreateLedger(tax(
        six,
        "CGST 6%",
        TaxLedgerKind::Cgst,
        Some(6),
    ))));
    let picks = TaxLedgerPicks {
        cgst: Some(six),
        ..out_picks()
    };
    let reason = refusal(api.invoice_gst_picked(&sale(1_000_000), &[], &picks));
    assert!(reason.contains("'CGST 6%' is fixed to 6%"), "{reason}");
    // The ledger of the right rate is taken without a choice being asked of the others.
    let nine = LedgerId(36);
    let _ = ok(api.execute(Command::CreateLedger(tax(
        nine,
        "CGST 9%",
        TaxLedgerKind::Cgst,
        Some(9),
    ))));
    let picks = TaxLedgerPicks {
        cgst: Some(nine),
        ..out_picks()
    };
    let built = ok(api.invoice_gst_picked(&sale(1_000_000), &[], &picks));
    assert_eq!(built.ledger_lines[2], line(nine, DrCr::Cr, 90_000));
}

#[test]
fn altering_keeps_the_ledgers_the_voucher_was_saved_with() {
    // Save a sale of Rs 10,000.00 on the output ledgers, then alter it to Rs 20,000.00: CGST and
    // SGST of 1,800.00 each (20,000.00 x 9 / 100), invoice Rs 23,600.00, on the same ledgers.
    let (_dir, mut api) = books_with_two_ledgers_a_head();
    let draft = sale(1_000_000);
    let built = ok(api.invoice_gst_picked(&draft, &[], &out_picks()));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap();

    let masters = ok(api.books()).masters;
    let saved = saved_tax_picks(&masters, &posted);
    assert_eq!(saved, out_picks());

    // The alteration starts from the particular alone, as the screen does.
    let mut again = posted.clone();
    again.ledger_lines = vec![line(SERVICES, DrCr::Cr, 2_000_000)].into();
    again.gst = None;
    // Without the saved ledgers it cannot be made, with them it keeps them.
    assert!(matches!(
        api.invoice_gst(&again),
        Ok(Outcome::Unsupported(_))
    ));
    let rebuilt = ok(api.invoice_gst_picked(&again, &[], &saved));
    assert_eq!(rebuilt.invoice_total, Paise::new(2_360_000));
    assert_eq!(rebuilt.ledger_lines[2], line(OUT_CGST, DrCr::Cr, 180_000));
    assert_eq!(rebuilt.ledger_lines[3], line(OUT_SGST, DrCr::Cr, 180_000));
    again.ledger_lines = rebuilt.ledger_lines.into();
    again.gst = Some(Box::new(rebuilt.stored));
    let _ = ok(api.execute(Command::AlterVoucher(again)));
}

#[test]
fn a_voucher_with_one_ledger_a_head_has_no_saved_picks() {
    // With one ledger of each head nothing needs remembering, so the screen of an old company
    // behaves as it did.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    for l in [
        party(
            KA_BUYER,
            "Ka Buyer",
            ReservedGroup::SundryDebtors,
            "29FGHIJ5678K1Z",
            29,
        ),
        taxable(plain(
            SERVICES,
            "Service Charges",
            ReservedGroup::SalesAccounts,
        )),
        tax(OUT_CGST, "CGST", TaxLedgerKind::Cgst, None),
        tax(OUT_SGST, "SGST", TaxLedgerKind::Sgst, None),
    ] {
        let _ = ok(api.execute(Command::CreateLedger(l)));
    }
    let draft = sale(1_000_000);
    let built = ok(api.invoice_gst(&draft));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    let masters = ok(api.books()).masters;
    assert_eq!(saved_tax_picks(&masters, &v), TaxLedgerPicks::default());
}
