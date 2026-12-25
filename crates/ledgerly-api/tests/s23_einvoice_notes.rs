//! S23: credit and debit notes as IRP e-invoice JSON (INV-01, schema version 1.1).
//!
//! Provenance: derived by hand. 10 Widgets for Rs 10,000.00 taxable at 18% (bundled slab entry
//! `slab.eighteen`, Notification No. 9/2025-Central Tax (Rate), as in `c2_voucher_gst.rs`).
//! Intra-state (Karnataka to Karnataka, 29): CGST 9% = 900.00 and SGST 9% = 900.00, note value
//! 11,800.00, round-off nil. The document types (`DocDtls.Typ` INV, CRN, DBN) and
//! `RefDtls.PrecDocDtls.{InvNo,InvDt}` are the NIC schema page's
//! (<https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, raw HTML read 2026-11-27).
//!
//! A debit note in these books is the purchase-side document (the party is the supplier:
//! `ledgerly-gst` `compute.rs`, and `return_against.rs` finds its original among purchases), so it
//! is not a supplier's e-invoice and is refused with that reason; a debit note raised by the
//! seller to a buyer is not modelled by voucher tax yet.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{
    Clock, CompanyId, Decimal, GodownId, GroupId, Gstin, LedgerId, Outcome, Paise, Qty, Rate,
    SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId, gstin_check_character,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GodownAllocation, GstHistory,
    GstRegistration, InventoryLine, Ledger, LedgerLine, NegativeStockPolicy, PartyDetails,
    RegistrationType, ReservedGroup, StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit,
    UnitKind, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const COMPANY: &str = "29ABCDE1234F1Z";
const BUYER_GSTIN: &str = "27RSTUV3456W1Z";
const SUPPLIER_GSTIN: &str = "29LMNOP9012Q1Z";

const KA_BUYER: LedgerId = LedgerId(10);
const MH_BUYER: LedgerId = LedgerId(11);
const SUPPLIER: LedgerId = LedgerId(12);
const SALES: LedgerId = LedgerId(20);
const PURCHASE: LedgerId = LedgerId(21);
const CGST: LedgerId = LedgerId(30);
const SGST: LedgerId = LedgerId(31);
const IGST: LedgerId = LedgerId(32);
const ITEM: StockItemId = StockItemId(1);
const UNIT: UnitId = UnitId(1);
const MAIN: GodownId = GodownId(1);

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
            address: Address {
                lines: vec!["7 Buyer Lane".to_owned(), "Bengaluru".to_owned()],
                pincode: Some("560001".to_owned()),
                ..Address::default()
            },
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(id, name, kind)
    }
}

fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address {
            lines: vec![
                "12 Test Road".to_owned(),
                "Industrial Area".to_owned(),
                "Mysuru".to_owned(),
            ],
            pincode: Some("570001".to_owned()),
            ..Address::default()
        },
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

/// A company file with the masters: a Karnataka buyer (state 29, intra-state for the company), a
/// Maharashtra buyer (27, inter-state), a Karnataka supplier, one ledger per tax head, and a
/// Widget item taxed at 18 per cent.
fn company_file() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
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
            BUYER_GSTIN,
            27,
        ),
        party(
            SUPPLIER,
            "Supplier",
            ReservedGroup::SundryCreditors,
            SUPPLIER_GSTIN,
            29,
        ),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(PURCHASE, "Purchases", ReservedGroup::PurchaseAccounts),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
        tax(IGST, "IGST", TaxLedgerKind::Igst),
    ];
    for l in ledgers {
        ok(api.execute(Command::CreateLedger(l)));
    }
    ok(api.execute(Command::CreateUnit(Unit {
        id: UNIT,
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    })));
    ok(api.execute(Command::CreateStockItem(widget())));
    // Main Location is Tally's default godown and every company file holds it from creation as
    // godown 1 (seed_godowns; TallyPrime godowns FAQ, accessed 2026-11-21), so this test no
    // longer creates it by hand (updated 2026-11-21 on the owner's "follow Tally" instruction).
    assert_eq!(MAIN, MAIN_LOCATION);
    (dir, api)
}

fn widget() -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: ITEM,
        name: "Widget".to_owned(),
        aliases: Vec::new(),
        group: None,
        unit: UNIT,
        alt_unit: None,
        hsn: Some(ledgerly_core::Hsn::parse("8501").unwrap()),
        gst_history: vec![GstHistory {
            effective_from: date!(2025 - 09 - 22),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(18))),
        }],
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// An accounting-invoice voucher dated 5 Oct 2026 (the sale and purchase ledgers carry no GST
/// classification here, so the taxable base of an accounting invoice is the classified ledger; the
/// helper classifies them through [`classify`] before use).
fn invoice(
    base: BaseVoucherKind,
    mode: VoucherMode,
    party: LedgerId,
    pos: Option<u8>,
    lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: vtype(base),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode,
        party: Some(party),
        place_of_supply: pos.map(state),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// Item invoice lines: `qty` Widgets, `amount` in paise, posted to `ledger`.
fn items(qty: i64, amount: i64, ledger: LedgerId) -> Vec<InventoryLine> {
    vec![InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::new(qty, 0)),
        unit: UNIT,
        rate: Rate(Decimal::new(amount, 2) / Decimal::new(qty, 0)),
        discount_percent: None,
        amount: Paise::new(amount),
        ledger: Some(ledger),
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::new(qty, 0)),
            amount: Paise::new(amount),
        }],
    }]
}

fn note_of(
    base: BaseVoucherKind,
    party: LedgerId,
    pos: Option<u8>,
    qty: i64,
    amount: i64,
) -> Voucher {
    Voucher {
        inventory_lines: (items(qty, amount, SALES)).into(),
        ..invoice(base, VoucherMode::ItemInvoice, party, pos, Vec::new())
    }
}

/// Saves `draft` with its engine-built GST block under number `number`.
fn save_note(api: &mut Api, number: &str, draft: Voucher) -> VoucherId {
    let built = ok(api.invoice_gst(&draft));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(number.to_owned().into());
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap();
    posted.id
}

// provenance: derived (see the module docs): CGST 900.00, SGST 900.00, value 11,800.00; the
// document type of a credit note is CRN; it names the invoice it corrects by the number in its
// reference (SI/0001, saved on 5 Oct 2026) in RefDtls.PrecDocDtls.
#[test]
fn a_credit_note_maps_with_document_type_crn_and_its_invoice() {
    let (_dir, mut api) = company_file();
    let sale = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 10, 1_000_000);
    save_note(&mut api, "SI/0001", sale);
    let mut note = note_of(
        BaseVoucherKind::CreditNote,
        KA_BUYER,
        Some(29),
        10,
        1_000_000,
    );
    note.reference = Some("SI/0001".into());
    note.id = VoucherId(2);
    let id = save_note(&mut api, "CN/0001", note);
    let json = ok(api.einvoice_json(id));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["DocDtls"]["Typ"], "CRN");
    assert_eq!(v["DocDtls"]["No"], "CN/0001");
    assert_eq!(v["ItemList"][0]["CgstAmt"], 900.0);
    assert_eq!(v["ItemList"][0]["SgstAmt"], 900.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 11_800.0);
    assert_eq!(v["RefDtls"]["PrecDocDtls"][0]["InvNo"], "SI/0001");
    assert_eq!(v["RefDtls"]["PrecDocDtls"][0]["InvDt"], "05/10/2026");
}

// provenance: derived: RefDtls is optional in the schema, so a credit note with no reference
// writes none (nothing is guessed).
#[test]
fn a_credit_note_without_a_reference_writes_no_ref_details() {
    let (_dir, mut api) = company_file();
    let note = note_of(
        BaseVoucherKind::CreditNote,
        KA_BUYER,
        Some(29),
        10,
        1_000_000,
    );
    let id = save_note(&mut api, "CN/0002", note);
    let v: serde_json::Value = serde_json::from_str(&ok(api.einvoice_json(id))).unwrap();
    assert_eq!(v["DocDtls"]["Typ"], "CRN");
    assert!(v.get("RefDtls").is_none());
}

// provenance: derived (module docs): a debit note of these books is the purchase-side document.
#[test]
fn a_debit_note_is_refused_as_a_purchase_side_document() {
    let (_dir, mut api) = company_file();
    let note = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    let note = Voucher {
        inventory_lines: (items(10, 1_000_000, PURCHASE)).into(),
        ..note
    };
    let id = save_note(&mut api, "DN/0001", note);
    match api.einvoice_json(id) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("purchase"), "{}", u.reason),
        other => panic!("expected unsupported, got {other:?}"),
    }
}
