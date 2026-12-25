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

use ledgerly_api::{
    Api, ApiError, Command, MissingTaxLedger, TaxLedgerPicks, TaxLedgerQuestion, saved_tax_picks,
};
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
        closing_values: Vec::new(),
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
            ecommerce_operator: None,
            registration_changes: Vec::new(),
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

/// A company with an input and an output ledger for CGST and for SGST, one IGST ledger, a
/// Karnataka and a Maharashtra buyer, a Karnataka supplier, Service Charges (a sales ledger) and
/// Purchase of Services, both taxable at 18 per cent.
fn books_with_two_ledgers_a_head() -> (tempfile::TempDir, Api) {
    books_with(vec![
        tax(OUT_CGST, "Output CGST", TaxLedgerKind::Cgst, None),
        tax(OUT_SGST, "Output SGST", TaxLedgerKind::Sgst, None),
        tax(IGST, "IGST", TaxLedgerKind::Igst, None),
        tax(IN_CGST, "Input CGST", TaxLedgerKind::Cgst, None),
        tax(IN_SGST, "Input SGST", TaxLedgerKind::Sgst, None),
    ])
}

/// The same company with `tax_ledgers` as its ledgers under Duties & Taxes.
fn books_with(tax_ledgers: Vec<Ledger>) -> (tempfile::TempDir, Api) {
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
    ];
    for l in ledgers.into_iter().chain(tax_ledgers) {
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

/// A ledger chosen for a head at every rate.
fn all_rates(picks: TaxLedgerPicks, kind: TaxLedgerKind, ledger: LedgerId) -> TaxLedgerPicks {
    picks.with(kind, None, Some(ledger))
}

fn out_picks() -> TaxLedgerPicks {
    let picks = all_rates(TaxLedgerPicks::default(), TaxLedgerKind::Cgst, OUT_CGST);
    all_rates(picks, TaxLedgerKind::Sgst, OUT_SGST)
}

fn in_picks() -> TaxLedgerPicks {
    let picks = all_rates(TaxLedgerPicks::default(), TaxLedgerKind::Cgst, IN_CGST);
    all_rates(picks, TaxLedgerKind::Sgst, IN_SGST)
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
    assert_eq!(asked[0].chosen, None);
    // Once both are chosen, the questions carry the choice, and the picks they hold are those.
    let answered = ok(api.tax_ledger_questions(&draft, &out_picks()));
    assert_eq!(answered[0].chosen, Some(OUT_CGST));
    assert_eq!(answered[1].chosen, Some(OUT_SGST));
    let held = TaxLedgerPicks::from_questions(&answered);
    let nine = Decimal::from(9);
    assert_eq!(held.of(TaxLedgerKind::Cgst, nine), Some(OUT_CGST));
    // A pick that is not one of the candidates is not carried.
    let stale = out_picks().with(TaxLedgerKind::Cgst, None, Some(IN_SGST));
    let dropped = ok(api.tax_ledger_questions(&draft, &stale));
    assert_eq!(dropped[0].chosen, None);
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
    let wrong = out_picks().with(TaxLedgerKind::Cgst, None, Some(OUT_SGST));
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
    let picks = out_picks().with(TaxLedgerKind::Cgst, None, Some(six));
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
    let picks = out_picks().with(TaxLedgerKind::Cgst, None, Some(nine));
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
    assert_eq!(
        saved.of(TaxLedgerKind::Cgst, Decimal::from(9)),
        Some(OUT_CGST)
    );
    assert_eq!(
        saved.of(TaxLedgerKind::Sgst, Decimal::from(9)),
        Some(OUT_SGST)
    );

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

// ---------------------------------------------------------------------------------------------
// Several rates on one invoice
// ---------------------------------------------------------------------------------------------

const FREIGHT: LedgerId = LedgerId(22);
const IN_CGST_9: LedgerId = LedgerId(40);
const OUT_CGST_9: LedgerId = LedgerId(41);
const IN_SGST_9: LedgerId = LedgerId(42);
const OUT_SGST_9: LedgerId = LedgerId(43);
const IN_CGST_25: LedgerId = LedgerId(44);
const OUT_CGST_25: LedgerId = LedgerId(45);
const IN_SGST_25: LedgerId = LedgerId(46);
const OUT_SGST_25: LedgerId = LedgerId(47);

fn freight(api: &mut Api) {
    let l = Ledger {
        gst: Some(GstClassification {
            hsn: None,
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(5))),
            nature: None,
            reverse_charge: false,
        }),
        ..plain(FREIGHT, "Freight Charges", ReservedGroup::SalesAccounts)
    };
    let _ = ok(api.execute(Command::CreateLedger(l)));
}

/// A sale of Service Charges 10,000.00 at 18% and Freight Charges 4,000.00 at 5%: CGST and SGST
/// 9% of 10,000.00 = 900.00 each and 2.5% of 4,000.00 = 100.00 each; the invoice is
/// 14,000.00 + 1,800.00 + 200.00 = Rs 16,000.00, no round-off.
fn two_rate_sale() -> Voucher {
    Voucher {
        ledger_lines: vec![
            line(SERVICES, DrCr::Cr, 1_000_000),
            line(FREIGHT, DrCr::Cr, 400_000),
        ]
        .into(),
        ..sale(0)
    }
}

/// The company with an input and an output ledger for each head at 9% and at 2.5%.
fn rated_ledgers() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rated.ledgerly");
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
        tax(IN_CGST_9, "Input CGST 9%", TaxLedgerKind::Cgst, Some(9)),
        tax(OUT_CGST_9, "Output CGST 9%", TaxLedgerKind::Cgst, Some(9)),
        tax(IN_SGST_9, "Input SGST 9%", TaxLedgerKind::Sgst, Some(9)),
        tax(OUT_SGST_9, "Output SGST 9%", TaxLedgerKind::Sgst, Some(9)),
    ] {
        let _ = ok(api.execute(Command::CreateLedger(l)));
    }
    freight(&mut api);
    let rest = [
        (IN_CGST_25, "Input CGST 2.5%", TaxLedgerKind::Cgst),
        (OUT_CGST_25, "Output CGST 2.5%", TaxLedgerKind::Cgst),
        (IN_SGST_25, "Input SGST 2.5%", TaxLedgerKind::Sgst),
        (OUT_SGST_25, "Output SGST 2.5%", TaxLedgerKind::Sgst),
    ];
    for (id, name, kind) in rest {
        let l = Ledger {
            tax: Some(TaxDetails {
                kind,
                rate_percent: Some(Rate(Decimal::new(25, 1))),
            }),
            ..plain(id, name, ReservedGroup::DutiesAndTaxes)
        };
        let _ = ok(api.execute(Command::CreateLedger(l)));
    }
    (dir, api)
}

#[test]
fn rated_input_and_output_ledgers_ask_one_question_per_head_and_rate() {
    let (_dir, api) = rated_ledgers();
    let draft = two_rate_sale();
    assert!(matches!(
        api.invoice_gst(&draft),
        Ok(Outcome::Unsupported(_))
    ));
    let asked = ok(api.tax_ledger_questions(&draft, &TaxLedgerPicks::default()));
    let shape: Vec<_> = asked
        .iter()
        .map(|q| (q.head.as_str(), q.rates.clone(), ids(q)))
        .collect();
    let (c25, c9) = (Decimal::new(25, 1), Decimal::from(9));
    assert_eq!(
        shape,
        vec![
            ("CGST", vec![c25], vec![IN_CGST_25, OUT_CGST_25]),
            ("SGST", vec![c25], vec![IN_SGST_25, OUT_SGST_25]),
            ("CGST", vec![c9], vec![IN_CGST_9, OUT_CGST_9]),
            ("SGST", vec![c9], vec![IN_SGST_9, OUT_SGST_9]),
        ]
    );
    // Answer each: the invoice is made, 100.00 on the 2.5% ledgers and 900.00 on the 9% ones.
    let picks = asked
        .iter()
        .zip([OUT_CGST_25, OUT_SGST_25, OUT_CGST_9, OUT_SGST_9])
        .fold(TaxLedgerPicks::default(), |p, (q, l)| {
            p.answering(q, Some(l))
        });
    let built = ok(api.invoice_gst_picked(&draft, &[], &picks));
    assert_eq!(built.invoice_total, Paise::new(1_600_000));
    let tax_lines: Vec<_> = built
        .stored
        .lines
        .iter()
        .map(|l| (l.ledger, l.tax))
        .collect();
    assert_eq!(
        tax_lines,
        vec![
            (OUT_CGST_25, Paise::new(10_000)),
            (OUT_SGST_25, Paise::new(10_000)),
            (OUT_CGST_9, Paise::new(90_000)),
            (OUT_SGST_9, Paise::new(90_000)),
        ]
    );
}

#[test]
fn unrated_ledgers_fitting_both_rates_need_one_answer_per_head() {
    let (_dir, mut api) = books_with_two_ledgers_a_head();
    freight(&mut api);
    let draft = two_rate_sale();
    let asked = ok(api.tax_ledger_questions(&draft, &TaxLedgerPicks::default()));
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].rates, vec![Decimal::new(25, 1), Decimal::from(9)]);
    let picks = TaxLedgerPicks::default()
        .answering(&asked[0], Some(IN_CGST))
        .answering(&asked[1], Some(IN_SGST));
    let built = ok(api.invoice_gst_picked(&draft, &[], &picks));
    assert_eq!(built.invoice_total, Paise::new(1_600_000));
    let on: Vec<_> = built.stored.lines.iter().map(|l| l.ledger).collect();
    assert_eq!(on, vec![IN_CGST, IN_SGST, IN_CGST, IN_SGST]);
}

#[test]
fn altering_a_two_rate_invoice_keeps_all_four_ledgers() {
    // The same sale altered to Services 20,000.00 and Freight 4,000.00: 9% of 20,000.00 =
    // 1,800.00 each, 2.5% of 4,000.00 = 100.00 each; the invoice is 24,000.00 + 3,600.00 +
    // 200.00 = Rs 27,800.00.
    let (_dir, mut api) = rated_ledgers();
    let draft = two_rate_sale();
    let asked = ok(api.tax_ledger_questions(&draft, &TaxLedgerPicks::default()));
    let picks = asked
        .iter()
        .zip([OUT_CGST_25, OUT_SGST_25, OUT_CGST_9, OUT_SGST_9])
        .fold(TaxLedgerPicks::default(), |p, (q, l)| {
            p.answering(q, Some(l))
        });
    let built = ok(api.invoice_gst_picked(&draft, &[], &picks));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap();
    let masters = ok(api.books()).masters;
    let saved = saved_tax_picks(&masters, &posted);
    assert_eq!(saved.picks().len(), 4);

    let mut again = posted.clone();
    again.ledger_lines = vec![
        line(SERVICES, DrCr::Cr, 2_000_000),
        line(FREIGHT, DrCr::Cr, 400_000),
    ]
    .into();
    again.gst = None;
    let rebuilt = ok(api.invoice_gst_picked(&again, &[], &saved));
    assert_eq!(rebuilt.invoice_total, Paise::new(2_780_000));
    let on: Vec<_> = rebuilt
        .stored
        .lines
        .iter()
        .map(|l| (l.ledger, l.tax))
        .collect();
    assert_eq!(
        on,
        vec![
            (OUT_CGST_25, Paise::new(10_000)),
            (OUT_SGST_25, Paise::new(10_000)),
            (OUT_CGST_9, Paise::new(180_000)),
            (OUT_SGST_9, Paise::new(180_000)),
        ]
    );
    // A voucher without a stored block gives the same picks from its posted lines.
    let mut bare = posted;
    bare.gst = None;
    assert_eq!(saved_tax_picks(&masters, &bare).picks().len(), 4);
}

// Round s110: the ledgers a new company does not have. Provenance: `derived`: the heads are those
// of the tax worked out at the top of this file (CGST and SGST at 9% inside the State, IGST at 18%
// outside it), and the user makes the ledgers (help.tallysolutions.com/set-up-tax-ledgers-for-gst/,
// read 2026-12-21).

fn heads(missing: &[MissingTaxLedger]) -> Vec<(&str, Vec<Decimal>, Option<LedgerId>)> {
    missing
        .iter()
        .map(|m| (m.head.as_str(), m.rates.clone(), m.same_name))
        .collect()
}

#[test]
fn a_company_with_no_tax_ledgers_is_told_which_ones_the_invoice_needs() {
    let (_dir, mut api) = books_with(Vec::new());
    let nine = Decimal::from(9);
    let draft = sale(1_000_000);
    let missing = ok(api.missing_tax_ledgers(&draft));
    assert_eq!(
        heads(&missing),
        vec![("CGST", vec![nine], None), ("SGST", vec![nine], None)]
    );
    let reason = refusal(api.invoice_gst(&draft));
    assert!(
        reason.contains("no tax ledger for CGST and SGST"),
        "{reason}"
    );
    let outside = accounting(
        BaseVoucherKind::Sales,
        MH_BUYER,
        27,
        line(SERVICES, DrCr::Cr, 1_000_000),
    );
    let missing = ok(api.missing_tax_ledgers(&outside));
    assert_eq!(
        heads(&missing),
        vec![("IGST", vec![Decimal::from(18)], None)]
    );
    // With one ledger made, only the other is missing; with both, none is and the tax is posted.
    let _ = ok(api.execute(Command::CreateLedger(tax(
        OUT_CGST,
        "CGST",
        TaxLedgerKind::Cgst,
        None,
    ))));
    let missing = ok(api.missing_tax_ledgers(&draft));
    assert_eq!(heads(&missing), vec![("SGST", vec![nine], None)]);
    let _ = ok(api.execute(Command::CreateLedger(tax(
        OUT_SGST,
        "SGST",
        TaxLedgerKind::Sgst,
        None,
    ))));
    assert_eq!(ok(api.missing_tax_ledgers(&draft)), Vec::new());
    assert_eq!(
        ok(api.invoice_gst(&draft)).invoice_total,
        Paise::new(1_180_000)
    );
}

#[test]
fn a_ledger_with_the_name_but_not_the_type_of_tax_is_named() {
    let (_dir, api) = books_with(vec![
        plain(OUT_CGST, "Cgst", ReservedGroup::DutiesAndTaxes),
        tax(OUT_SGST, "SGST", TaxLedgerKind::Sgst, None),
    ]);
    let draft = sale(1_000_000);
    let missing = ok(api.missing_tax_ledgers(&draft));
    assert_eq!(
        heads(&missing),
        vec![("CGST", vec![Decimal::from(9)], Some(OUT_CGST))]
    );
    let reason = refusal(api.invoice_gst(&draft));
    assert!(reason.contains("set its type of tax"), "{reason}");
}

#[test]
fn several_ledgers_for_a_head_are_not_missing_ones() {
    let (_dir, api) = books_with_two_ledgers_a_head();
    assert_eq!(ok(api.missing_tax_ledgers(&sale(1_000_000))), Vec::new());
}
