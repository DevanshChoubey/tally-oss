//! Card G8 tests: the GSTR-1 builder and its exception buckets (spec 6.3).
//!
//! Provenance. Placement rules are derived from the GSTR-1 table definitions: a sale to a
//! registered recipient is a B2B invoice (Table 4A); a sale to an unregistered recipient is B2CL
//! (Table 5) when it is inter-state and the invoice value is above the threshold, otherwise B2CS
//! (Table 7); a credit note to a registered recipient is a CDNR note (Table 9B); Table 12 sums
//! taxable value and tax by HSN, unit quantity code and rate; Table 13 lists runs of document
//! numbers with the cancelled ones counted. Slab percentages come from `packs/rates-slabs.toml`
//! (GST 2.0, 18 percent from 22 Sep 2025, research 04-gst 2.2 `[V]`). The B2CL threshold and the
//! credit-note HSN treatment are parameters the tests put in their own fixture pack, so the
//! expected values below hold for those fixture parameters and say nothing about the real
//! threshold. Every expected figure is hand arithmetic written next to it; none is copied from
//! the engine.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::format_push_string,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fs;
use std::path::PathBuf;

use ledgerly_core::{
    CompanyId, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Qty, Rate,
    SignedAmount, StateCode, StockItemId, Uin, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr1::{Bucket, BucketedVoucher, HsnSplit, build_gstr1, build_gstr1_hsn_split};
use ledgerly_gst::gstr3b::build_gstr3b;
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst_formats::gstr1::{
    B2bInvoiceType, CdnurType, DocRange, DocType, Gstr1, ItemTax, NoteKind, gstr1_to_json,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstClassification, GstHistory,
    GstLine, GstRegistration, InventoryLine, Ledger, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, StockItem, StoredGst,
    TaxLedgerKind, Taxability, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode,
    VoucherStatus, VoucherType,
};
use time::macros::date;

const KARNATAKA: u8 = 29;
const GUJARAT: u8 = 24;

/// Fictional GSTIN from the core test vectors (Karnataka): the company's own registration.
const OWN_GSTIN: &str = "29ABCDE1234F1ZW";
/// Fictional GSTIN from the formats test vectors (Gujarat): a registered recipient.
const BUYER_GSTIN: &str = "24AAACB1111C1ZT";

const ITEM: StockItemId = StockItemId(1);
const SALES_LEDGER: LedgerId = LedgerId(10);
const REGISTERED: LedgerId = LedgerId(11);
const REGISTERED_NO_GSTIN: LedgerId = LedgerId(12);
const UNREGISTERED: LedgerId = LedgerId(13);
const IGST_LEDGER: LedgerId = LedgerId(14);

const SALES: VoucherTypeId = VoucherTypeId(1);
const CREDIT_NOTE: VoucherTypeId = VoucherTypeId(2);
const PURCHASE: VoucherTypeId = VoucherTypeId(3);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn january() -> Period {
    Period::new(date!(2026 - 01 - 01), date!(2026 - 01 - 31)).unwrap()
}

fn paise(n: i64) -> Paise {
    Paise::new(n)
}

fn rate(percent: i64) -> Rate {
    Rate(Decimal::new(percent, 0))
}

// ---------------------------------------------------------------------------------------------
// Fixtures

/// The real slab pack plus the two GSTR-1 entries, each only when asked for.
fn pack(threshold_rupees: Option<&str>, credit_note_treatment: Option<&str>) -> RulePack {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("packs")
        .join("rates-slabs.toml");
    let mut text = fs::read_to_string(path).unwrap();
    if let Some(t) = threshold_rupees {
        text.push_str(&format!(
            "\n[[entry]]\nid = \"gstr1.b2cl_threshold\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the G8 tests\"\n[entry.params]\ninvoice_value_rupees = \"{t}\"\n"
        ));
    }
    if let Some(t) = credit_note_treatment {
        text.push_str(&format!(
            "\n[[entry]]\nid = \"gstr1.hsn_credit_notes\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the G8 tests\"\n[entry.params]\ntreatment = \"{t}\"\n"
        ));
    }
    load_pack(&text).unwrap()
}

fn full_pack() -> RulePack {
    pack(Some("100000"), Some("net"))
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Co".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(KARNATAKA),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(OWN_GSTIN),
            state: state(KARNATAKA),
            effective_from: date!(2017 - 07 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst: true,
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn party_ledger(
    id: LedgerId,
    registration: RegistrationType,
    gstin_text: Option<&str>,
    code: u8,
) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Party {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: Some(PartyDetails {
            registration,
            gstin: gstin_text.map(gstin),
            pan: None,
            state: Some(state(code)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn voucher_type(id: VoucherTypeId, base: BaseVoucherKind, name: &str) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.to_owned(),
        numbering: NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: true,
            prefix: String::new(),
            suffix: String::new(),
            width: 0,
            restart: RestartPeriod::Yearly,
            series: vec![],
            start: 1,
            prefill_zero: true,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the fixture lists every master the tests use"
)]
fn masters() -> Masters {
    let mut m = Masters::default();
    m.voucher_types
        .insert(SALES, voucher_type(SALES, BaseVoucherKind::Sales, "Sales"));
    m.voucher_types.insert(
        CREDIT_NOTE,
        voucher_type(CREDIT_NOTE, BaseVoucherKind::CreditNote, "Credit Note"),
    );
    m.voucher_types.insert(
        PURCHASE,
        voucher_type(PURCHASE, BaseVoucherKind::Purchase, "Purchase"),
    );
    m.units.insert(
        UnitId(1),
        Unit {
            id: UnitId(1),
            symbol: "pcs".to_owned(),
            formal_name: "Pieces".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: Some("PCS".to_owned()),
            tally: None,
        },
    );
    m.stock_items.insert(
        ITEM,
        StockItem {
            ineligible_itc: None,
            id: ITEM,
            name: "Widget".to_owned(),
            aliases: vec![],
            group: None,
            unit: UnitId(1),
            alt_unit: None,
            hsn: Some(Hsn::parse("8471").unwrap()),
            gst_history: vec![GstHistory {
                effective_from: date!(2025 - 09 - 22),
                taxability: Taxability::Taxable,
                rate_percent: Some(rate(18)),
            }],
            valuation: ValuationMethod::AverageCost,
            batches_enabled: false,
            track_mfg_date: false,
            use_expiry_dates: false,
            reverse_charge: false,
            opening: vec![],
            standard_costs: vec![],
            tally: None,
            prices: Vec::new(),
            standard_prices: Vec::new(),
            boms: Vec::new(),
        },
    );
    m.ledgers.insert(
        SALES_LEDGER,
        Ledger {
            ineligible_itc: None,
            gst: Some(GstClassification {
                hsn: None,
                taxability: Taxability::Taxable,
                rate_percent: Some(rate(5)),
                nature: None,
                reverse_charge: false,
            }),
            party: None,
            ..party_ledger(SALES_LEDGER, RegistrationType::Regular, None, KARNATAKA)
        },
    );
    m.ledgers.insert(
        REGISTERED,
        party_ledger(
            REGISTERED,
            RegistrationType::Regular,
            Some(BUYER_GSTIN),
            GUJARAT,
        ),
    );
    m.ledgers.insert(
        REGISTERED_NO_GSTIN,
        party_ledger(
            REGISTERED_NO_GSTIN,
            RegistrationType::Regular,
            None,
            GUJARAT,
        ),
    );
    m.ledgers.insert(
        UNREGISTERED,
        party_ledger(UNREGISTERED, RegistrationType::Unregistered, None, GUJARAT),
    );
    m
}

fn books(vouchers: Vec<Voucher>) -> Books {
    Books {
        company: company(),
        masters: masters(),
        vouchers: vouchers.into_iter().map(|v| (v.id, v)).collect(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

fn voucher(id: u64, type_id: VoucherTypeId, number: &str, party: LedgerId, pos: u8) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(number.to_owned().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 01 - 15),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: Some(party),
        place_of_supply: Some(state(pos)),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![].into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
}

fn inv_line(amount_paise: i64) -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::new(amount_paise, 2)),
        discount_percent: None,
        amount: paise(amount_paise),
        ledger: Some(SALES_LEDGER),
        godowns: vec![],
    }
}

/// A sales voucher with one inventory line per amount (in paise).
fn sale(id: u64, number: &str, party: LedgerId, pos: u8, amounts: &[i64]) -> Voucher {
    Voucher {
        inventory_lines: amounts.iter().map(|a| inv_line(*a)).collect(),
        ..voucher(id, SALES, number, party, pos)
    }
}

fn build(books: &Books, pack: &RulePack) -> (Gstr1, Vec<BucketedVoucher>) {
    match build_gstr1(books, &gstin(OWN_GSTIN), january(), pack).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn bucket_of(buckets: &[BucketedVoucher], id: u64) -> &BucketedVoucher {
    buckets
        .iter()
        .find(|b| b.voucher == VoucherId(id))
        .unwrap_or_else(|| panic!("voucher {id} has no bucket"))
}

fn assert_needs_correction(buckets: &[BucketedVoucher], id: u64, reason_part: &str) {
    let b = bucket_of(buckets, id);
    assert_eq!(b.bucket, Bucket::NeedsCorrection, "voucher {id}: {b:?}");
    let reason = b.reason.as_deref().unwrap_or("");
    assert!(
        reason.contains(reason_part),
        "voucher {id}: reason `{reason}` lacks `{reason_part}`"
    );
}

// ---------------------------------------------------------------------------------------------
// Tests

#[test]
fn b2b_invoice_lands_in_table_4a_and_hsn() {
    // provenance: derived. Sale to a registered recipient in another state: Table 4A, IGST only
    // (IGST Act s.5). Rs 10,000.00 = 1,000,000 paise at 18 percent: IGST = 180,000 paise, invoice
    // value 1,180,000 paise, already whole rupees. Table 12: one row, qty 1, taxable 1,000,000,
    // IGST 180,000, value 1,180,000.
    let b = books(vec![sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000])]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(buckets.len(), 1);
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert_eq!(bucket_of(&buckets, 1).reason, None);
    assert_eq!(r.b2b.len(), 1);
    let party = r.b2b.first().unwrap();
    assert_eq!(party.ctin, gstin(BUYER_GSTIN));
    let inv = party.invoices.first().unwrap();
    assert_eq!(inv.num, "INV-1");
    assert_eq!(inv.date, date!(2026 - 01 - 15));
    assert_eq!(inv.value, paise(1_180_000));
    assert_eq!(inv.pos, state(GUJARAT));
    assert!(!inv.reverse_charge);
    assert_eq!(inv.inv_type, B2bInvoiceType::Regular);
    let item = inv.items.first().unwrap();
    assert_eq!(item.rate, rate(18));
    assert_eq!(item.taxable, paise(1_000_000));
    assert_eq!(item.tax, ItemTax::Igst(paise(180_000)));
    assert_eq!(item.cess, Paise::ZERO);
    assert!(r.b2cl.is_empty() && r.b2cs.is_empty() && r.cdnr.is_empty());
    assert_eq!(r.hsn.len(), 1);
    let h = r.hsn.first().unwrap();
    assert_eq!(h.hsn.as_str(), "8471");
    assert_eq!(h.uqc, "PCS");
    assert_eq!(h.qty, Qty(Decimal::ONE));
    assert_eq!(h.rate, rate(18));
    assert_eq!(h.taxable, paise(1_000_000));
    assert_eq!(h.igst, paise(180_000));
    assert_eq!(h.value, paise(1_180_000));
}

#[test]
fn intra_state_b2b_invoice_splits_cgst_and_sgst() {
    // provenance: derived. Intra-state supply is CGST + SGST (CGST Act s.9); 18 percent is 9 + 9.
    // 1,000,000 paise x 9 percent = 90,000 paise each; value 1,180,000.
    let b = books(vec![sale(1, "INV-1", REGISTERED, KARNATAKA, &[1_000_000])]);
    let (r, _) = build(&b, &full_pack());
    let item = r
        .b2b
        .first()
        .unwrap()
        .invoices
        .first()
        .unwrap()
        .items
        .first()
        .unwrap();
    assert_eq!(
        item.tax,
        ItemTax::CgstSgst {
            cgst: paise(90_000),
            sgst: paise(90_000)
        }
    );
}

#[test]
fn inter_state_unregistered_above_threshold_is_b2cl() {
    // provenance: derived. Inter-state sale to an unregistered recipient with invoice value above
    // the threshold is B2CL (Table 5). Fixture threshold Rs 100,000. Taxable Rs 100,000.00 =
    // 10,000,000 paise; IGST 18 percent = 1,800,000; value 11,800,000 paise = Rs 118,000 > Rs 100,000.
    let b = books(vec![sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000])]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert!(r.b2cs.is_empty() && r.b2b.is_empty());
    let g = r.b2cl.first().unwrap();
    assert_eq!(g.pos, state(GUJARAT));
    let inv = g.invoices.first().unwrap();
    assert_eq!(inv.num, "INV-1");
    assert_eq!(inv.value, paise(11_800_000));
    assert_eq!(
        inv.items.first().unwrap().tax,
        ItemTax::Igst(paise(1_800_000))
    );
}

#[test]
fn invoice_value_equal_to_threshold_is_b2cs_and_one_paisa_below_is_b2cl() {
    // provenance: derived. B2CL needs the value to exceed the threshold, so a value equal to it
    // stays B2CS. Invoice value is 11,800,000 paise = Rs 118,000.00. Threshold Rs 118000: equal,
    // B2CS. Threshold Rs 117999.99: the value is one paisa above, B2CL.
    let b = books(vec![sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000])]);
    let (r, _) = build(&b, &pack(Some("118000"), Some("net")));
    assert_eq!(r.b2cl, [] as [ledgerly_gst_formats::gstr1::B2clGroup; 0]);
    assert_eq!(r.b2cs.len(), 1);
    let (r, _) = build(&b, &pack(Some("117999.99"), Some("net")));
    assert_eq!(r.b2cl.len(), 1);
    assert_eq!(r.b2cs, [] as [ledgerly_gst_formats::gstr1::B2csRow; 0]);
}

#[test]
fn small_inter_state_unregistered_sale_is_b2cs_igst_row() {
    // provenance: derived. Value 1,180,000 paise is below the Rs 100,000 fixture threshold: B2CS,
    // one row by place of supply and rate, inter-state, IGST 180,000 on taxable 1,000,000.
    let b = books(vec![sale(1, "INV-1", UNREGISTERED, GUJARAT, &[1_000_000])]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert_eq!(r.b2cl, [] as [ledgerly_gst_formats::gstr1::B2clGroup; 0]);
    let row = r.b2cs.first().unwrap();
    assert!(!row.intra_state);
    assert_eq!(row.pos, state(GUJARAT));
    assert_eq!(row.line.rate, rate(18));
    assert_eq!(row.line.taxable, paise(1_000_000));
    assert_eq!(row.line.tax, ItemTax::Igst(paise(180_000)));
}

#[test]
fn intra_state_unregistered_sale_is_never_b2cl() {
    // provenance: derived. B2CL covers inter-state supplies only. Rs 118,000 intra-state is B2CS:
    // taxable 10,000,000, CGST = SGST = 900,000.
    let b = books(vec![sale(
        1,
        "INV-1",
        UNREGISTERED,
        KARNATAKA,
        &[10_000_000],
    )]);
    let (r, _) = build(&b, &full_pack());
    assert_eq!(r.b2cl, [] as [ledgerly_gst_formats::gstr1::B2clGroup; 0]);
    let row = r.b2cs.first().unwrap();
    assert!(row.intra_state);
    assert_eq!(
        row.line.tax,
        ItemTax::CgstSgst {
            cgst: paise(900_000),
            sgst: paise(900_000)
        }
    );
}

#[test]
fn b2cs_rows_add_up_vouchers_of_one_place_and_rate() {
    // provenance: derived. Two intra-state unregistered sales at 18 percent: taxable 1,000,000 and
    // 500,000. CGST 9 percent: 90,000 + 45,000 = 135,000; SGST the same. Taxable 1,500,000. One row.
    let b = books(vec![
        sale(1, "INV-1", UNREGISTERED, KARNATAKA, &[1_000_000]),
        sale(2, "INV-2", UNREGISTERED, KARNATAKA, &[500_000]),
    ]);
    let (r, _) = build(&b, &full_pack());
    assert_eq!(r.b2cs.len(), 1);
    let row = r.b2cs.first().unwrap();
    assert_eq!(row.line.taxable, paise(1_500_000));
    assert_eq!(
        row.line.tax,
        ItemTax::CgstSgst {
            cgst: paise(135_000),
            sgst: paise(135_000)
        }
    );
}

#[test]
fn unregistered_sale_without_a_threshold_in_the_pack_needs_correction() {
    // provenance: derived. An inter-state sale to an unregistered recipient cannot be placed
    // between B2CL and B2CS without the threshold; with no verified pack entry the builder says
    // so and does not guess.
    let b = books(vec![sale(1, "INV-1", UNREGISTERED, GUJARAT, &[1_000_000])]);
    let (r, buckets) = build(&b, &pack(None, Some("net")));
    assert_needs_correction(&buckets, 1, "unsupported");
    assert!(r.b2cl.is_empty() && r.b2cs.is_empty() && r.hsn.is_empty());
}

#[test]
fn credit_note_to_registered_recipient_lands_in_9b() {
    // provenance: derived. A credit note to a registered recipient is a CDNR note (Table 9B).
    // Rs 5,000.00 = 500,000 paise inter-state at 18 percent: IGST 90,000; value 590,000.
    // The HSN table treatment is the fixture's `net`: the note reduces the invoice's row.
    // Invoice 1,000,000 taxable, IGST 180,000, qty 1; note 500,000, IGST 90,000, qty 1.
    // Net row: qty 0, taxable 500,000, IGST 90,000, value 590,000.
    let mut note = voucher(2, CREDIT_NOTE, "CN-1", REGISTERED, GUJARAT);
    note.inventory_lines = vec![inv_line(500_000)].into();
    let b = books(vec![
        sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]),
        note,
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready);
    let party = r.cdnr.first().unwrap();
    assert_eq!(party.ctin, gstin(BUYER_GSTIN));
    let n = party.notes.first().unwrap();
    assert_eq!(n.kind, NoteKind::Credit);
    assert_eq!(n.num, "CN-1");
    assert_eq!(n.value, paise(590_000));
    assert_eq!(n.items.first().unwrap().tax, ItemTax::Igst(paise(90_000)));
    assert_eq!(r.b2b.first().unwrap().invoices.len(), 1);
    let h = r.hsn.first().unwrap();
    assert_eq!(h.qty, Qty(Decimal::ZERO));
    assert_eq!(h.taxable, paise(500_000));
    assert_eq!(h.igst, paise(90_000));
    assert_eq!(h.value, paise(590_000));
}

#[test]
fn credit_note_without_hsn_treatment_in_the_pack_needs_correction() {
    // provenance: derived. How a credit note enters Table 12 is a rule the pack must state; with
    // no entry the note is listed for correction. The note itself is still a Table 9B entry,
    // because HSN is a field of Table 12 only (GSTN GSTR-1 user guide, read 2026-11-25,
    // https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm),
    // so only Table 12 stays empty. Rs 5,000.00 at 18 percent inter-state: IGST 90,000 paise.
    let mut note = voucher(2, CREDIT_NOTE, "CN-1", REGISTERED, GUJARAT);
    note.inventory_lines = vec![inv_line(500_000)].into();
    let b = books(vec![note]);
    let (r, buckets) = build(&b, &pack(Some("100000"), None));
    assert_needs_correction(&buckets, 2, "unsupported");
    assert_eq!(r.cdnr.len(), 1);
    assert_eq!(r.cdnr.first().unwrap().notes.first().unwrap().num, "CN-1");
    assert_eq!(r.hsn.len(), 0, "no HSN row without a treatment");
    assert!(bucket_of(&buckets, 2).in_tables);
}

#[test]
fn registered_party_without_gstin_needs_correction_with_voucher_id() {
    // provenance: derived. A B2B row is keyed by the recipient GSTIN, so a registered party with
    // none cannot be placed: NeedsCorrection, naming the voucher.
    let b = books(vec![sale(
        7,
        "INV-7",
        REGISTERED_NO_GSTIN,
        GUJARAT,
        &[1_000_000],
    )]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(buckets.len(), 1);
    assert_eq!(buckets.first().unwrap().voucher, VoucherId(7));
    assert_needs_correction(&buckets, 7, "GSTIN");
    assert!(r.b2b.is_empty() && r.hsn.is_empty());
}

#[test]
fn voucher_with_no_number_or_no_hsn_needs_correction() {
    // provenance: derived. Every document needs a number (CGST Rules 2017 r.46) and Table 12
    // needs an HSN or SAC code.
    let mut unnumbered = sale(1, "x", REGISTERED, GUJARAT, &[1_000_000]);
    unnumbered.number = None;
    let mut b = books(vec![
        unnumbered,
        sale(2, "INV-2", REGISTERED, GUJARAT, &[1_000_000]),
    ]);
    let (_, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 1, "number");
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready);
    b.masters.stock_items.get_mut(&ITEM).unwrap().hsn = None;
    let (_, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "HSN");
}

#[test]
fn a_missing_hsn_keeps_the_invoice_in_its_tables_and_only_table_12_waits() {
    // provenance: observed. GSTN's GSTR-1 user guide (read 2026-11-25,
    // https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm)
    // lists HSN as a field of Table 12 only; the invoice entries of Tables 4, 5 and 7 and the
    // documents of Table 13 have no HSN field. So an item without an HSN must not drop the
    // invoice from Table 4A; only Table 12 cannot be filled and the voucher stays flagged.
    // Rs 10,000.00 at 18 percent to a registered buyer in another state: Table 4A, IGST 180,000
    // paise, value 1,180,000 paise.
    let mut b = books(vec![sale(2, "INV-2", REGISTERED, GUJARAT, &[1_000_000])]);
    b.masters.stock_items.get_mut(&ITEM).unwrap().hsn = None;
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "HSN");
    assert_eq!(r.b2b.len(), 1, "the invoice is still reported in Table 4A");
    let inv = r.b2b.first().unwrap().invoices.first().unwrap();
    assert_eq!(inv.num, "INV-2");
    assert_eq!(inv.value, paise(1_180_000));
    assert!(r.hsn.is_empty(), "no HSN row can be made without an HSN");
    assert_eq!(r.doc_issue.len(), 1, "Table 13 still counts the document");
    assert!(bucket_of(&buckets, 2).in_tables);
    // A voucher held back whole (no number) is in no table.
    let mut unnumbered = sale(3, "x", REGISTERED, GUJARAT, &[1_000_000]);
    unnumbered.number = None;
    let (_, buckets) = build(&books(vec![unnumbered]), &full_pack());
    assert!(!bucket_of(&buckets, 3).in_tables);
}

#[test]
fn duplicate_document_numbers_need_correction() {
    // provenance: derived. Two invoices with one number cannot both be reported; both are listed.
    let b = books(vec![
        sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]),
        sale(2, "INV-1", REGISTERED, GUJARAT, &[500_000]),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 1, "INV-1");
    assert_needs_correction(&buckets, 2, "INV-1");
    assert_eq!(r.b2b, [] as [ledgerly_gst_formats::gstr1::B2bParty; 0]);
}

#[test]
fn purchases_are_not_relevant_and_other_months_get_no_entry() {
    // provenance: derived. A purchase is an inward supply, not reported in GSTR-1. A voucher dated
    // in February is not part of the January return.
    let purchase = Voucher {
        inventory_lines: vec![inv_line(1_000_000)].into(),
        ..voucher(1, PURCHASE, "P-1", REGISTERED, GUJARAT)
    };
    let mut february = sale(2, "INV-2", REGISTERED, GUJARAT, &[1_000_000]);
    february.date = date!(2026 - 02 - 02);
    let b = books(vec![purchase, february]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(buckets.len(), 1);
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::NotRelevant);
    assert!(bucket_of(&buckets, 1).reason.is_some());
    assert_eq!(r.b2b, [] as [ledgerly_gst_formats::gstr1::B2bParty; 0]);
}

#[test]
fn stored_tax_that_disagrees_with_the_masters_is_a_mismatch() {
    // provenance: derived. The masters give IGST 180,000 paise on 1,000,000 at 18 percent. A
    // voucher that stores IGST of 170,000 disagrees with its own books: Mismatch, left out.
    let mut v = sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]);
    v.gst = Some(Box::new(StoredGst {
        pack_version: "2026.1-slabs".to_owned(),
        lines: vec![GstLine {
            ledger: IGST_LEDGER,
            kind: TaxLedgerKind::Igst,
            taxable: paise(1_000_000),
            rate_percent: rate(18),
            tax: paise(170_000),
        }],
        round_off: Paise::ZERO,
    }));
    let (r, buckets) = build(&books(vec![v]), &full_pack());
    let b = bucket_of(&buckets, 1);
    assert_eq!(b.bucket, Bucket::Mismatch);
    assert!(b.reason.is_some());
    assert_eq!(r.b2b, [] as [ledgerly_gst_formats::gstr1::B2bParty; 0]);
}

#[test]
fn documents_issued_list_runs_with_cancelled_counted_and_gaps_split() {
    // provenance: derived from the Table 13 instructions: from and to serial number, total number
    // and cancelled number. INV-1, INV-2 (cancelled), INV-3 are one run of 3 with 1 cancelled;
    // INV-4 is missing, so INV-5 starts a new run of 1.
    let mut cancelled = sale(2, "INV-2", REGISTERED, GUJARAT, &[1_000_000]);
    cancelled.status = VoucherStatus::Cancelled;
    let b = books(vec![
        sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]),
        cancelled,
        sale(3, "INV-3", REGISTERED, GUJARAT, &[1_000_000]),
        sale(5, "INV-5", REGISTERED, GUJARAT, &[1_000_000]),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::NotRelevant);
    assert_eq!(r.doc_issue.len(), 1);
    let d = r.doc_issue.first().unwrap();
    assert_eq!(d.doc_type, DocType::OutwardInvoice);
    assert_eq!(
        d.ranges,
        vec![
            DocRange {
                from: "INV-1".to_owned(),
                to: "INV-3".to_owned(),
                total: 3,
                cancelled: 1
            },
            DocRange {
                from: "INV-5".to_owned(),
                to: "INV-5".to_owned(),
                total: 1,
                cancelled: 0
            },
        ]
    );
}

#[test]
fn a_period_that_is_not_a_month_or_quarter_is_unsupported() {
    // provenance: derived. GSTR-1 is filed monthly or quarterly; a 16-day period is neither.
    let b = books(vec![]);
    let p = Period::new(date!(2026 - 01 - 05), date!(2026 - 01 - 20)).unwrap();
    let out = build_gstr1(&b, &gstin(OWN_GSTIN), p, &full_pack()).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)));
}

#[test]
fn a_gstin_that_is_not_a_registration_of_the_company_is_an_error() {
    // provenance: derived. Asking for another taxpayer's return from these books is a caller
    // error, not an empty return.
    let b = books(vec![]);
    let out = build_gstr1(&b, &gstin(BUYER_GSTIN), january(), &full_pack());
    assert!(matches!(out, Err(GstError::Invalid { .. })));
}

#[test]
fn quarter_period_is_accepted() {
    // provenance: derived. QRMP filers file GSTR-1 quarterly; Jan-Mar is one quarter.
    let b = books(vec![sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000])]);
    let p = Period::new(date!(2026 - 01 - 01), date!(2026 - 03 - 31)).unwrap();
    let out = build_gstr1(&b, &gstin(OWN_GSTIN), p, &full_pack()).unwrap();
    let Outcome::Value((r, buckets)) = out else {
        panic!("quarter should be supported");
    };
    assert_eq!(buckets.len(), 1);
    assert_eq!(r.b2b.len(), 1);
}

#[test]
fn a_company_with_two_registrations_is_unsupported() {
    // provenance: derived. A voucher carries no registration, so with two GSTINs the same
    // vouchers would appear in both returns; the builder refuses instead of double counting.
    let mut b = books(vec![sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000])]);
    b.company.registrations.push(GstRegistration {
        gstin: gstin(BUYER_GSTIN),
        state: state(GUJARAT),
        effective_from: date!(2017 - 07 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    });
    let out = build_gstr1(&b, &gstin(OWN_GSTIN), january(), &full_pack()).unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)));
}

fn february() -> Period {
    Period::new(date!(2026 - 02 - 01), date!(2026 - 02 - 28)).unwrap()
}

#[test]
fn a_sale_is_reported_in_the_period_of_its_time_of_supply_not_its_voucher_date() {
    // provenance: derived — the product rule shared with GSTR-3B (card G10): a sale is reported in
    // the period of its time of supply, which is the supply date when it is set. Hand arithmetic:
    //   V1 dated 31 Jan 2026, supply date 1 Feb 2026: February's return, not January's.
    //   V2 dated 3 Feb 2026, supply date 31 Jan 2026: January's return, not February's.
    // Old code selected by voucher date, so V1 was in January and V2 in February, and the same
    // invoice could sit in GSTR-1 for one month and GSTR-3B for the other. The invoice date on the
    // return stays the voucher date.
    let v1 = {
        let mut v = Voucher {
            date: date!(2026 - 01 - 31),
            ..sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000])
        };
        v.rare.supply_date = Some(date!(2026 - 02 - 01));
        v
    };
    let v2 = {
        let mut v = Voucher {
            date: date!(2026 - 02 - 03),
            ..sale(2, "INV-2", REGISTERED, GUJARAT, &[1_000_000])
        };
        v.rare.supply_date = Some(date!(2026 - 01 - 31));
        v
    };
    let b = books(vec![v1, v2]);

    let (jan, jan_buckets) = build(&b, &full_pack());
    assert!(jan_buckets.iter().all(|x| x.voucher != VoucherId(1)));
    assert_eq!(bucket_of(&jan_buckets, 2).bucket, Bucket::Ready);
    assert_eq!(jan.b2b.first().unwrap().invoices.len(), 1);
    assert_eq!(
        jan.b2b.first().unwrap().invoices.first().unwrap().num,
        "INV-2"
    );
    assert_eq!(
        jan.b2b.first().unwrap().invoices.first().unwrap().date,
        date!(2026 - 02 - 03)
    );

    let feb = match build_gstr1(&b, &gstin(OWN_GSTIN), february(), &full_pack()).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    };
    let (feb_r, feb_buckets) = feb;
    assert!(feb_buckets.iter().all(|x| x.voucher != VoucherId(2)));
    assert_eq!(bucket_of(&feb_buckets, 1).bucket, Bucket::Ready);
    assert_eq!(
        feb_r.b2b.first().unwrap().invoices.first().unwrap().num,
        "INV-1"
    );
    assert_eq!(
        feb_r.b2b.first().unwrap().invoices.first().unwrap().date,
        date!(2026 - 01 - 31)
    );
}

// ---------------------------------------------------------------------------------------------
// S23: Table 12 in two tabs, B2B and B2C (from the May 2025 return period)

fn split(books: &Books, period: Period) -> Outcome<HsnSplit> {
    build_gstr1_hsn_split(books, &gstin(OWN_GSTIN), period, &full_pack()).unwrap()
}

#[test]
fn table_12_splits_hsn_rows_by_whether_the_recipient_is_registered() {
    // provenance: derived. GSTN advisory "Reporting of HSN codes in Table 12 of GSTR-1/1A"
    // (https://tutorial.gst.gov.in/downloads/news/updated_advisory_hsn_table12_25042025.pdf,
    // read 2026-11-28): from the May 2025 return period Table 12 has "B2B Supplies" and "B2C
    // Supplies" tabs; B2B is checked against Tables 4A, 4B, 6B, 6C, 8 (recipient registered) and
    // 9B (registered), B2C against 5A, 6A, 7A, 7B, 8 (unregistered) and 9B (unregistered). The
    // registered sale (1,000,000 paise at 18 percent inter-state: IGST 180,000, value 1,180,000)
    // is the B2B tab's one row; the unregistered B2CS sale (500,000: IGST 90,000, value 590,000)
    // is the B2C tab's one row. Each has quantity 1.
    let b = books(vec![
        sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]),
        sale(2, "INV-2", UNREGISTERED, GUJARAT, &[500_000]),
    ]);
    let Outcome::Value(s) = split(&b, january()) else {
        panic!("unexpected Unsupported")
    };
    assert_eq!(s.b2b.len(), 1);
    assert_eq!(s.b2c.len(), 1);
    let (b2b, b2c) = (s.b2b.first().unwrap(), s.b2c.first().unwrap());
    assert_eq!(b2b.hsn.as_str(), "8471");
    assert_eq!(b2b.qty, Qty(Decimal::ONE));
    assert_eq!(b2b.taxable, paise(1_000_000));
    assert_eq!(b2b.igst, paise(180_000));
    assert_eq!(b2b.value, paise(1_180_000));
    assert_eq!(b2c.qty, Qty(Decimal::ONE));
    assert_eq!(b2c.taxable, paise(500_000));
    assert_eq!(b2c.igst, paise(90_000));
    assert_eq!(b2c.value, paise(590_000));
}

#[test]
fn a_credit_note_to_a_registered_recipient_nets_in_the_b2b_tab() {
    // provenance: derived. The advisory checks the B2B tab against 9B for registered recipients,
    // so the CDNR note of `credit_note_to_registered_recipient_lands_in_9b` (500,000, IGST 90,000,
    // qty 1, fixture treatment `net`) reduces the B2B row: qty 0, taxable 500,000, IGST 90,000,
    // value 590,000. Nothing is in the B2C tab.
    let mut note = voucher(2, CREDIT_NOTE, "CN-1", REGISTERED, GUJARAT);
    note.inventory_lines = vec![inv_line(500_000)].into();
    let b = books(vec![
        sale(1, "INV-1", REGISTERED, GUJARAT, &[1_000_000]),
        note,
    ]);
    let Outcome::Value(s) = split(&b, january()) else {
        panic!("unexpected Unsupported")
    };
    assert_eq!(s.b2c.len(), 0);
    let h = s.b2b.first().unwrap();
    assert_eq!(h.qty, Qty(Decimal::ZERO));
    assert_eq!(h.taxable, paise(500_000));
    assert_eq!(h.igst, paise(90_000));
    assert_eq!(h.value, paise(590_000));
}

#[test]
fn a_voucher_short_of_an_hsn_is_held_in_the_tab_of_its_recipient() {
    // provenance: derived. The advisory puts a registered recipient's supplies in the B2B tab and
    // an unregistered one's in the B2C tab, and an item with no HSN cannot be reported in Table 12
    // (`a_missing_hsn_keeps_the_invoice_in_its_tables_and_only_table_12_waits`), so the tab that
    // cannot be completed is the recipient's: INV-2 (registered) holds back B2B, INV-3
    // (unregistered) holds back B2C.
    let mut b = books(vec![
        sale(2, "INV-2", REGISTERED, GUJARAT, &[1_000_000]),
        sale(3, "INV-3", UNREGISTERED, GUJARAT, &[500_000]),
    ]);
    b.masters.stock_items.get_mut(&ITEM).unwrap().hsn = None;
    let Outcome::Value(s) = split(&b, january()) else {
        panic!("unexpected Unsupported")
    };
    let ids =
        |gaps: &[ledgerly_gst::gstr1::HsnGap]| gaps.iter().map(|g| g.voucher).collect::<Vec<_>>();
    assert_eq!(ids(&s.b2b_gaps), vec![VoucherId(2)]);
    assert_eq!(ids(&s.b2c_gaps), vec![VoucherId(3)]);
    assert!(s.b2b_gaps.first().unwrap().reason.contains("HSN"));
}

#[test]
fn the_split_before_the_may_2025_return_period_is_unsupported() {
    // provenance: derived. The advisory implements the two tabs "from May 2025 return period";
    // April 2025 has one Table 12, so a split of it is not a layout the portal had.
    let b = books(vec![]);
    let april = Period::new(date!(2025 - 04 - 01), date!(2025 - 04 - 30)).unwrap();
    match split(&b, april) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("May 2025"), "{}", u.reason),
        Outcome::Value(v) => panic!("expected Unsupported, got {v:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// S23 round 2: zero-rated supplies, Tables 6A (exports) and 6B (SEZ)
//
// Source: GSTN user manual "Creation and Submission of Statement of Outward Supplies"
// (https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm,
// read 2026-11-28). The tile "4A, 4B, 4C, 6B, 6C - B2B Invoices" takes SEZ supplies, with the
// checkbox "SEZ Supplies with payment or SEZ supplies without payment"; the tile 6A Exports takes
// export invoices with a "GST Payment" choice (paid against the invoice or not), the port code
// and the shipping bill, which the sale records under its export keys (or the portal lets the
// supplier add).
// Tax: IGST Act s.7(5)(a)/(b) (inter-State, so IGST) and s.16(3)/(4) (under LUT no tax; on
// payment IGST at the rate).

const SEZ_UNIT: LedgerId = LedgerId(20);
const OVERSEAS: LedgerId = LedgerId(21);
const UIN_HOLDER: LedgerId = LedgerId(22);

fn zero_rated_books(vouchers: Vec<Voucher>) -> Books {
    let mut b = books(vouchers);
    b.masters.ledgers.insert(
        SEZ_UNIT,
        party_ledger(SEZ_UNIT, RegistrationType::Sez, Some(BUYER_GSTIN), GUJARAT),
    );
    let mut abroad = party_ledger(OVERSEAS, RegistrationType::Overseas, None, GUJARAT);
    if let Some(p) = abroad.party.as_mut() {
        p.state = None;
    }
    b.masters.ledgers.insert(OVERSEAS, abroad);
    b.masters.ledgers.insert(
        UIN_HOLDER,
        party_ledger(UIN_HOLDER, RegistrationType::Uin, None, KARNATAKA),
    );
    b
}

fn zero_rated_sale(id: u64, number: &str, party: LedgerId, option: &str) -> Voucher {
    let mut v = sale(id, number, party, GUJARAT, &[1_000_000]);
    if party == OVERSEAS {
        v.place_of_supply = None;
    }
    v.rare.extra.insert(
        ledgerly_gst::classify::SUPPLY_OPTION_KEY.to_owned(),
        option.to_owned(),
    );
    v
}

#[test]
fn an_sez_supply_with_payment_is_a_b2b_invoice_of_type_sez_with_payment() {
    // provenance: derived. 1,000,000 paise at 18 percent, IGST 180,000, value 1,180,000; the
    // B2B tile with "SEZ Supplies with payment" (Table 6B).
    let b = zero_rated_books(vec![zero_rated_sale(1, "INV-1", SEZ_UNIT, "with_payment")]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    let inv = r.b2b.first().unwrap().invoices.first().unwrap();
    assert_eq!(inv.inv_type, B2bInvoiceType::SezWithPayment);
    assert_eq!(inv.value, paise(1_180_000));
    assert_eq!(inv.pos, state(GUJARAT));
    let item = inv.items.first().unwrap();
    assert_eq!(item.taxable, paise(1_000_000));
    assert_eq!(item.tax, ItemTax::Igst(paise(180_000)));
    assert_eq!(r.exp, [] as [ledgerly_gst_formats::gstr1::ExpGroup; 0]);
}

#[test]
fn an_sez_supply_under_lut_is_a_b2b_invoice_of_type_sez_without_payment() {
    // provenance: derived. Under LUT no IGST is paid (s.16(3)): IGST 0, value 1,000,000.
    let b = zero_rated_books(vec![zero_rated_sale(1, "INV-1", SEZ_UNIT, "under_lut")]);
    let (r, _) = build(&b, &full_pack());
    let inv = r.b2b.first().unwrap().invoices.first().unwrap();
    assert_eq!(inv.inv_type, B2bInvoiceType::SezWithoutPayment);
    assert_eq!(inv.value, paise(1_000_000));
    let item = inv.items.first().unwrap();
    assert_eq!(item.rate, rate(18));
    assert_eq!(item.tax, ItemTax::Igst(Paise::ZERO));
}

#[test]
fn exports_with_and_without_payment_are_table_6a_groups() {
    // provenance: derived. Export with payment: IGST 180,000, value 1,180,000; export under LUT:
    // IGST 0, value 1,000,000 (s.16(3)). These sales record no port code or shipping bill.
    let b = zero_rated_books(vec![
        zero_rated_sale(1, "EXP-1", OVERSEAS, "with_payment"),
        zero_rated_sale(2, "EXP-2", OVERSEAS, "under_lut"),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready);
    assert!(r.b2b.is_empty() && r.b2cl.is_empty() && r.b2cs.is_empty());
    assert_eq!(r.exp.len(), 2);
    let paid = r.exp.iter().find(|g| g.with_payment).unwrap();
    let lut = r.exp.iter().find(|g| !g.with_payment).unwrap();
    let p = paid.invoices.first().unwrap();
    assert_eq!(p.num, "EXP-1");
    assert_eq!(p.value, paise(1_180_000));
    assert_eq!(p.port_code, None);
    assert_eq!(p.shipping_bill, None);
    let pi = p.items.first().unwrap();
    assert_eq!(pi.rate, rate(18));
    assert_eq!(pi.taxable, paise(1_000_000));
    assert_eq!(pi.igst, paise(180_000));
    let l = lut.invoices.first().unwrap();
    assert_eq!(l.num, "EXP-2");
    assert_eq!(l.value, paise(1_000_000));
    assert_eq!(l.items.first().unwrap().igst, Paise::ZERO);
}

#[test]
fn an_export_of_services_is_a_table_6a_row_without_a_shipping_bill() {
    // provenance: derived. IGST Act s.2(6) and s.16(1)(a) (CBIC tax information portal, read
    // 2026-12-09): a service to a recipient outside India whose voucher states its s.13 place of
    // supply outside India is an export of services, zero-rated, reported in 6A as an export.
    // A service has no shipping bill or port, so none is written. Under LUT: IGST 0, value
    // 1,000,000; the HSN summary (Table 12) carries the SAC 9983.
    let mut v = zero_rated_sale(1, "EXP-S1", OVERSEAS, "under_lut");
    v.rare.extra.insert(
        ledgerly_gst::classify::EXPORT_SERVICE_PLACE_KEY.to_owned(),
        "outside_india".to_owned(),
    );
    let mut b = zero_rated_books(vec![v]);
    if let Some(item) = b.masters.stock_items.get_mut(&ITEM) {
        item.hsn = Some(Hsn::parse("9983").unwrap());
    }
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    let group = r.exp.first().unwrap();
    assert!(!group.with_payment);
    let inv = group.invoices.first().unwrap();
    assert_eq!(inv.num, "EXP-S1");
    assert_eq!(inv.value, paise(1_000_000));
    assert_eq!(inv.port_code, None);
    assert_eq!(inv.shipping_bill, None);
    assert_eq!(inv.items.first().unwrap().igst, Paise::ZERO);
    assert_eq!(r.hsn.first().unwrap().hsn.as_str(), "9983");
}

#[test]
fn an_export_carries_the_port_code_and_shipping_bill_the_sale_records() {
    // provenance: derived. The GSTN manual cited above: the 6A Exports tile takes the port code
    // and the shipping bill (number and date) of an export invoice. The sale records them under
    // the `Voucher::extra` keys the e-invoice reads; the row carries them as typed.
    let mut v = zero_rated_sale(1, "EXP-1", OVERSEAS, "under_lut");
    v.rare.extra.insert(
        ledgerly_gst::classify::EXPORT_SHIPPING_BILL_NO_KEY.to_owned(),
        "4411207".to_owned(),
    );
    v.rare.extra.insert(
        ledgerly_gst::classify::EXPORT_SHIPPING_BILL_DATE_KEY.to_owned(),
        "2026-01-12".to_owned(),
    );
    v.rare.extra.insert(
        ledgerly_gst::classify::EXPORT_PORT_CODE_KEY.to_owned(),
        "INNSA1".to_owned(),
    );
    let (r, buckets) = build(&zero_rated_books(vec![v]), &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    let inv = r.exp.first().unwrap().invoices.first().unwrap();
    assert_eq!(inv.port_code.as_deref(), Some("INNSA1"));
    assert_eq!(
        inv.shipping_bill,
        Some(("4411207".to_owned(), date!(2026 - 01 - 12)))
    );
}

#[test]
fn a_shipping_bill_number_without_its_date_needs_correction() {
    // provenance: derived. The tile takes the shipping bill as a number and a date; one without
    // the other is not a shipping bill, so the invoice is listed, never placed with half of it.
    let mut v = zero_rated_sale(1, "EXP-1", OVERSEAS, "under_lut");
    v.rare.extra.insert(
        ledgerly_gst::classify::EXPORT_SHIPPING_BILL_NO_KEY.to_owned(),
        "4411207".to_owned(),
    );
    let (_, buckets) = build(&zero_rated_books(vec![v]), &full_pack());
    assert_needs_correction(&buckets, 1, "shipping bill");
}

#[test]
fn table_12_puts_sez_supplies_in_the_b2b_tab_and_exports_in_the_b2c_tab() {
    // provenance: derived. The Table 12 advisory (see the split tests above) checks the B2B tab
    // against 6B and the B2C tab against 6A. SEZ with payment: taxable 1,000,000, IGST 180,000;
    // export under LUT: taxable 1,000,000, IGST 0, value 1,000,000.
    let b = zero_rated_books(vec![
        zero_rated_sale(1, "INV-1", SEZ_UNIT, "with_payment"),
        zero_rated_sale(2, "EXP-1", OVERSEAS, "under_lut"),
    ]);
    let Outcome::Value(s) = split(&b, january()) else {
        panic!("unexpected Unsupported")
    };
    let (b2b, b2c) = (s.b2b.first().unwrap(), s.b2c.first().unwrap());
    assert_eq!(b2b.igst, paise(180_000));
    assert_eq!(b2b.value, paise(1_180_000));
    assert_eq!(b2c.taxable, paise(1_000_000));
    assert_eq!(b2c.igst, Paise::ZERO);
    assert_eq!(b2c.value, paise(1_000_000));
}

#[test]
fn an_sez_credit_note_naming_no_invoice_and_uin_sales_need_correction() {
    // provenance: derived. Round s82 builds a credit note on an SEZ supply (see the s82 tests
    // below), but only through the invoice it corrects, found by the note's reference: this note
    // names none, so its invoice type is not known and it is listed, never placed. A UIN holder
    // is reported by its UIN, which the party ledger cannot hold (its GSTIN field checks a PAN
    // shape): also listed.
    let mut sez_note = voucher(2, CREDIT_NOTE, "CN-1", SEZ_UNIT, GUJARAT);
    sez_note.inventory_lines = vec![inv_line(100_000)].into();
    sez_note.rare.extra.insert(
        ledgerly_gst::classify::SUPPLY_OPTION_KEY.to_owned(),
        "under_lut".to_owned(),
    );
    let b = zero_rated_books(vec![
        sez_note,
        sale(3, "INV-3", UIN_HOLDER, KARNATAKA, &[1_000_000]),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "names no original invoice");
    assert_needs_correction(&buckets, 3, "UIN");
    assert!(r.b2b.is_empty() && r.cdnr.is_empty() && r.exp.is_empty());
}

// ---------------------------------------------------------------------------------------------
// Credit notes to unregistered recipients: CDNUR (Table 9B) or Table 7
//
// Sources, read 2026-11-28:
// * GST Council flyer "Statement of Outward Supplies (GSTR-1) in GST", chapter 33
//   (https://gstcouncil.gov.in/sites/default/files/e-version-gst-flyers/51_GST_Flyer_Chapter33.pdf):
//   Table 7 is "Taxable supplies (Net of debit notes and credit notes) to unregistered persons
//   other than the supplies covered in Table 5"; Table 9 holds the notes on supplies reported in
//   Tables 4, 5 and 6.
// * GSTN manual "Creation of Outward Supplies Return in GSTR-1"
//   (https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm),
//   Table 9B Credit/Debit Notes (Unregistered): the type is B2CL, exports with payment or
//   exports without payment, and "if UR type is B2CL, then POS will be inter-state always".
// * A credit note names the invoice it corrects (CGST Rules rule 53(1A)); the books keep that
//   invoice's number in the note's reference, and its date in the reference date.
//
// So a note on a B2CL invoice (Table 5) is a CDNUR note of type B2CL with the invoice's place of
// supply, and a note on a B2CS invoice (Table 7) reduces Table 7's row of its place and rate. B2CL
// is inter-State only, so an intra-State note can only be on a B2CS invoice.

/// A credit note to the unregistered party with one line of `amount` paise, naming `reference`.
fn ur_note(id: u64, number: &str, pos: u8, amount: i64, reference: Option<&str>) -> Voucher {
    let mut n = voucher(id, CREDIT_NOTE, number, UNREGISTERED, pos);
    n.inventory_lines = vec![inv_line(amount)].into();
    n.reference = reference.map(Into::into);
    n
}

#[test]
fn a_credit_note_on_a_b2cl_invoice_is_a_cdnur_note_of_type_b2cl() {
    // provenance: derived (sources above). INV-1: taxable 10,000,000 paise to Gujarat at 18%
    // IGST, value 11,800,000 > the fixture threshold Rs 100,000: B2CL. CN-1 names INV-1: taxable
    // 500,000, IGST 90,000, value 590,000; CDNUR type B2CL, place of supply Gujarat (24). Table 7
    // is untouched.
    let b = books(vec![
        sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000]),
        ur_note(2, "CN-1", GUJARAT, 500_000, Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(r.cdnur.len(), 1);
    let n = r.cdnur.first().unwrap();
    assert_eq!(
        n.ur_type,
        CdnurType::B2cl {
            pos: state(GUJARAT)
        }
    );
    assert_eq!(n.kind, NoteKind::Credit);
    assert_eq!(n.num, "CN-1");
    assert_eq!(n.date, date!(2026 - 01 - 15));
    assert_eq!(n.value, paise(590_000));
    let item = n.items.first().unwrap();
    assert_eq!(item.taxable, paise(500_000));
    assert_eq!(item.tax, ItemTax::Igst(paise(90_000)));
    assert_eq!(r.b2cs, [] as [ledgerly_gst_formats::gstr1::B2csRow; 0]);
    assert_eq!(r.b2cl.len(), 1);
}

#[test]
fn a_credit_note_on_a_small_inter_state_invoice_reduces_its_table_7_row() {
    // provenance: derived (sources above). INV-1: taxable 1,000,000 to Gujarat, IGST 180,000,
    // value 1,180,000 below the threshold: B2CS. CN-1 names INV-1: taxable 400,000, IGST 72,000.
    // Table 7 is net of the note: one inter-State Gujarat row at 18%, taxable 1,000,000 - 400,000
    // = 600,000, IGST 180,000 - 72,000 = 108,000. CDNUR stays empty.
    let b = books(vec![
        sale(1, "INV-1", UNREGISTERED, GUJARAT, &[1_000_000]),
        ur_note(2, "CN-1", GUJARAT, 400_000, Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(r.cdnur, [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]);
    assert_eq!(r.b2cs.len(), 1);
    let row = r.b2cs.first().unwrap();
    assert!(!row.intra_state);
    assert_eq!(row.pos, state(GUJARAT));
    assert_eq!(row.line.taxable, paise(600_000));
    assert_eq!(row.line.tax, ItemTax::Igst(paise(108_000)));
}

#[test]
fn an_intra_state_credit_note_to_an_unregistered_recipient_reduces_table_7() {
    // provenance: derived (sources above): B2CL is inter-State only, so an intra-State note can
    // only be on a B2CS invoice, and no reference is needed. INV-1: taxable 1,000,000 in
    // Karnataka, CGST = SGST = 90,000. CN-1 (no reference): taxable 400,000, CGST = SGST =
    // 36,000. Row: taxable 600,000, CGST = SGST = 54,000.
    let b = books(vec![
        sale(1, "INV-1", UNREGISTERED, KARNATAKA, &[1_000_000]),
        ur_note(2, "CN-1", KARNATAKA, 400_000, None),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    let row = r.b2cs.first().unwrap();
    assert!(row.intra_state);
    assert_eq!(row.line.taxable, paise(600_000));
    assert_eq!(
        row.line.tax,
        ItemTax::CgstSgst {
            cgst: paise(54_000),
            sgst: paise(54_000)
        }
    );
}

#[test]
fn an_inter_state_credit_note_whose_invoice_is_not_found_needs_correction() {
    // provenance: derived (sources above): whether an inter-State note is CDNUR or Table 7
    // depends on its invoice's table, so a note naming no invoice, or one this party was not
    // issued, is listed and placed nowhere.
    let b = books(vec![
        sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000]),
        ur_note(2, "CN-1", GUJARAT, 500_000, None),
        ur_note(3, "CN-2", GUJARAT, 500_000, Some("INV-9")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "names no original invoice");
    assert_needs_correction(&buckets, 3, "INV-9");
    assert!(r.cdnur.is_empty() && r.b2cs.is_empty());
}

#[test]
fn a_reference_that_names_two_invoices_is_settled_by_the_reference_date() {
    // provenance: derived (sources above). Two sales numbered INV-1 (numbering restarted): one of
    // 15 Oct 2025 above the threshold (B2CL), one of 10 Jan 2026 below it (B2CS). A note naming
    // INV-1 with no date cannot tell them apart; with the reference date 15 Oct 2025 it is a
    // CDNUR note, with 10 Jan 2026 it reduces Table 7 (taxable 1,000,000 - 400,000 = 600,000).
    let mut old = sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000]);
    old.date = date!(2025 - 10 - 15);
    let mut new = sale(2, "INV-1", UNREGISTERED, GUJARAT, &[1_000_000]);
    new.date = date!(2026 - 01 - 10);
    let undated = ur_note(3, "CN-1", GUJARAT, 400_000, Some("INV-1"));
    let (_, buckets) = build(
        &books(vec![old.clone(), new.clone(), undated.clone()]),
        &full_pack(),
    );
    assert_needs_correction(&buckets, 3, "reference date");

    let mut to_old = undated.clone();
    to_old.reference_date = Some(date!(2025 - 10 - 15));
    let (r, buckets) = build(&books(vec![old.clone(), new.clone(), to_old]), &full_pack());
    assert_eq!(bucket_of(&buckets, 3).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(r.cdnur.len(), 1);
    assert_eq!(r.b2cs.first().unwrap().line.taxable, paise(1_000_000));

    let mut to_new = undated;
    to_new.reference_date = Some(date!(2026 - 01 - 10));
    let (r, buckets) = build(&books(vec![old, new, to_new]), &full_pack());
    assert_eq!(bucket_of(&buckets, 3).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(r.cdnur, [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]);
    assert_eq!(r.b2cs.first().unwrap().line.taxable, paise(600_000));
}

#[test]
fn a_credit_note_whose_place_of_supply_differs_from_its_invoices_needs_correction() {
    // provenance: derived (sources above): a note corrects its invoice's supply, so it has that
    // invoice's place of supply; a note of Maharashtra (27) on a Gujarat invoice is listed rather
    // than put in either place's row.
    let b = books(vec![
        sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000]),
        ur_note(2, "CN-1", 27, 500_000, Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "place of supply");
    assert_eq!(r.cdnur, [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]);
}

#[test]
fn credit_notes_that_take_a_table_7_row_below_zero_give_the_row_with_its_sign() {
    // provenance: derived (round s111 replaced the refusal). FORM GSTR-1 instruction 12(ii), Table 7:
    // "Negative value can be mentioned in this table, if required" (CGST Rules Part B,
    // https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf), and since Notification
    // 26/2022-Central Tax "Values shall be net of credit and debit notes"
    // (https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf), both read 2026-12-25. CN-1 (taxable
    // 400,000 paise, Karnataka, 18%) with no sale of that place and rate this month: taxable
    // -400,000, CGST = SGST = -(400,000 x 9%) = -36,000.
    let b = books(vec![ur_note(2, "CN-1", KARNATAKA, 400_000, None)]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready);
    assert_eq!(r.b2cs.len(), 1);
    assert!(r.b2cs[0].intra_state);
    assert_eq!(r.b2cs[0].line.taxable, paise(-400_000));
    assert_eq!(
        r.b2cs[0].line.tax,
        ItemTax::CgstSgst {
            cgst: paise(-36_000),
            sgst: paise(-36_000)
        }
    );
}

#[test]
fn a_notes_original_invoice_is_placed_by_the_rules_of_its_own_date() {
    // provenance: derived (sources above; the B2CL threshold is a dated pack entry, as the real
    // one changed on 1 Aug 2024). Fixture thresholds: Rs 100,000 from 1 Aug 2024 and Rs 10,000
    // from 1 Jan 2026. INV-1 of 15 Dec 2025 to Gujarat: taxable 1,000,000 paise, IGST 180,000,
    // value Rs 11,800: B2CS under December's Rs 100,000, though it would be B2CL under January's.
    // INV-2 of January: taxable 800,000, value Rs 9,440, B2CS. CN-1 (January) names INV-1, so it
    // reduces Table 7: taxable 800,000 - 400,000 = 400,000, IGST 144,000 - 72,000 = 72,000.
    let mut text = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("packs")
            .join("rates-slabs.toml"),
    )
    .unwrap();
    for (from, to, rupees) in [
        ("2024-08-01", "effective_to = \"2025-12-31\"\n", "100000"),
        ("2026-01-01", "", "10000"),
    ] {
        text.push_str(&format!(
            "\n[[entry]]\nid = \"gstr1.b2cl_threshold\"\neffective_from = \"{from}\"\n{to}legal_ref = \"fixture for the G8 tests\"\n[entry.params]\ninvoice_value_rupees = \"{rupees}\"\n"
        ));
    }
    text.push_str("\n[[entry]]\nid = \"gstr1.hsn_credit_notes\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture for the G8 tests\"\n[entry.params]\ntreatment = \"net\"\n");
    let dated = load_pack(&text).unwrap();
    let mut december = sale(1, "INV-1", UNREGISTERED, GUJARAT, &[1_000_000]);
    december.date = date!(2025 - 12 - 15);
    let b = books(vec![
        december,
        sale(2, "INV-2", UNREGISTERED, GUJARAT, &[800_000]),
        ur_note(3, "CN-1", GUJARAT, 400_000, Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &dated);
    assert_eq!(bucket_of(&buckets, 3).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(r.cdnur, [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]);
    let row = r.b2cs.first().unwrap();
    assert_eq!(row.line.taxable, paise(400_000));
    assert_eq!(row.line.tax, ItemTax::Igst(paise(72_000)));
}

#[test]
fn a_note_whose_original_invoice_is_itself_not_placed_needs_correction() {
    // provenance: derived (sources above): the note's table follows its invoice's, so when the
    // invoice cannot be placed (here it has no place of supply) neither can the note.
    let mut original = sale(1, "INV-1", UNREGISTERED, GUJARAT, &[10_000_000]);
    original.place_of_supply = None;
    let b = books(vec![
        original,
        ur_note(2, "CN-1", GUJARAT, 500_000, Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "original invoice `INV-1` is not in");
    assert_eq!(r.cdnur, [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]);
}

// ---------------------------------------------------------------------------------------------
// S74: a supply to a UIN holder (a UN body, an embassy)
//
// Sources, read 2026-12-20:
// * the GSTR-1 form (https://taxindiaonline.com/RC2/pdfnoti/gst/gst_forms/2017/GSTR-01-u.pdf):
//   Table 4 is "Taxable outward supplies made to registered persons (including UIN-holders)",
//   its first column "GSTIN/UIN";
// * GSTN advisory "Reporting of HSN codes in Table 12 of GSTR-1/1A" (link above): the Table 12
//   B2B tab is checked against Tables 4A, 4B, 6B, ..., so a supply reported in Table 4A has its
//   HSN row in the B2B tab;
// * GSTN's registration FAQ (https://cbic-gst.gov.in/pdf/faq-manual/faqs-registration-part2.pdf,
//   section 2.2 MF-15): a UIN is `22YYAAA99999UN*` (see `ledgerly_core::Uin`). The UINs below are made up to that layout.

const UIN_WITH_NUMBER: LedgerId = LedgerId(40);
const UIN_WITHOUT_NUMBER: LedgerId = LedgerId(41);
const UIN_AND_GSTIN: LedgerId = LedgerId(42);
/// Made up: state 29 (Karnataka), year 24, country code XYZ, serial 00123.
const INTRA_UIN: &str = "2924XYZ00123UNY";
/// Made up: state 07 (Delhi), year 24, country code XYZ, serial 00124.
const INTER_UIN: &str = "0724XYZ00124UN2";

fn uin_holder(id: LedgerId, uin: Option<&str>, gstin_text: Option<&str>, code: u8) -> Ledger {
    let mut l = party_ledger(id, RegistrationType::Uin, gstin_text, code);
    if let Some(p) = l.party.as_mut() {
        p.uin = uin.map(|u| Uin::parse(u).unwrap());
    }
    l
}

fn uin_books(vouchers: Vec<Voucher>, number: &str) -> Books {
    let mut b = books(vouchers);
    b.masters.ledgers.insert(
        UIN_WITH_NUMBER,
        uin_holder(UIN_WITH_NUMBER, Some(number), None, KARNATAKA),
    );
    b.masters.ledgers.insert(
        UIN_WITHOUT_NUMBER,
        uin_holder(UIN_WITHOUT_NUMBER, None, None, KARNATAKA),
    );
    b.masters.ledgers.insert(
        UIN_AND_GSTIN,
        uin_holder(UIN_AND_GSTIN, Some(number), Some(BUYER_GSTIN), KARNATAKA),
    );
    b
}

#[test]
fn an_intra_state_sale_to_a_uin_holder_is_a_b2b_row_under_its_uin() {
    // provenance: derived. Table 4 holds supplies to "registered persons (including
    // UIN-holders)" under "GSTIN/UIN". 1,000,000 paise at 18 percent within Karnataka: CGST
    // 90,000 + SGST 90,000, value 1,180,000. The HSN row is in the B2B tab (advisory above).
    let b = uin_books(
        vec![sale(1, "INV-1", UIN_WITH_NUMBER, KARNATAKA, &[1_000_000])],
        INTRA_UIN,
    );
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    assert_eq!(r.b2b.len(), 1);
    let party = r.b2b.first().unwrap();
    assert_eq!(party.ctin.as_str(), INTRA_UIN);
    assert_ne!(party.ctin, gstin(BUYER_GSTIN));
    let inv = party.invoices.first().unwrap();
    assert_eq!(inv.value, paise(1_180_000));
    assert_eq!(inv.inv_type, B2bInvoiceType::Regular);
    assert_eq!(
        inv.items.first().unwrap().tax,
        ItemTax::CgstSgst {
            cgst: paise(90_000),
            sgst: paise(90_000)
        }
    );
    assert!(r.b2cl.is_empty() && r.b2cs.is_empty());
    let Outcome::Value(s) = split(&b, january()) else {
        panic!("unexpected Unsupported")
    };
    assert_eq!(s.b2b.len(), 1);
    assert_eq!(s.b2c.len(), 0);
    assert_eq!(s.b2b.first().unwrap().taxable, paise(1_000_000));
}

#[test]
fn an_inter_state_sale_to_a_uin_holder_is_igst_and_its_json_carries_the_uin_as_ctin() {
    // provenance: derived. 1,000,000 paise at 18 percent to Delhi: IGST 180,000, value
    // 1,180,000, place of supply 07. The "GSTIN/UIN" column of Table 4 is the `ctin` of the
    // B2B JSON; the key names are the repository's recalled offline-tool layout (not checked
    // against a GSTN sample), so only the `ctin` pair is asserted here.
    let b = uin_books(
        vec![sale(1, "INV-1", UIN_WITH_NUMBER, 7, &[1_000_000])],
        INTER_UIN,
    );
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 1).bucket, Bucket::Ready);
    let inv = r.b2b.first().unwrap().invoices.first().unwrap();
    assert_eq!(inv.value, paise(1_180_000));
    assert_eq!(inv.pos, state(7));
    assert_eq!(
        inv.items.first().unwrap().tax,
        ItemTax::Igst(paise(180_000))
    );
    let json = ledgerly_gst_formats::gstr1::gstr1_to_json(&r).unwrap();
    assert!(
        json.contains(r#""b2b":[{"ctin":"0724XYZ00124UN2","inv":["#),
        "{json}"
    );
}

#[test]
fn a_sale_to_a_uin_holder_with_no_uin_is_refused_naming_the_party() {
    // provenance: derived (rule "never a wrong number"): the B2B row needs the number, and the
    // ledger holds none.
    let b = uin_books(
        vec![sale(
            1,
            "INV-1",
            UIN_WITHOUT_NUMBER,
            KARNATAKA,
            &[1_000_000],
        )],
        INTRA_UIN,
    );
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 1, "Party 41");
    assert_needs_correction(&buckets, 1, "UIN");
    assert_eq!(r.b2b, Vec::<ledgerly_gst_formats::gstr1::B2bParty>::new());
}

#[test]
fn a_uin_holder_that_also_carries_a_gstin_is_refused() {
    // provenance: derived: a party has a GSTIN or a UIN, never both; nothing is picked.
    let b = uin_books(
        vec![sale(1, "INV-1", UIN_AND_GSTIN, KARNATAKA, &[1_000_000])],
        INTRA_UIN,
    );
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 1, "Party 42");
    assert_eq!(r.b2b, Vec::<ledgerly_gst_formats::gstr1::B2bParty>::new());
}

#[test]
fn a_credit_note_to_a_uin_holder_is_a_9b_note_under_its_uin() {
    // provenance: derived. The portal's "Credit / Debit Notes (Registered) - Add Note" page has the
    // field "Receiver GSTIN/UIN" and says what happens "On entering UIN number in Recipient
    // GSTIN/UIN field" (GSTR-1 manual, sections 6.3 and 6.8, read 2026-12-25,
    // https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm).
    // 100,000 paise at 18 percent within Karnataka: CGST and SGST 9,000 each, value 118,000.
    // (Before that page was read for UIN holders, this test asserted a refusal.)
    let mut note = voucher(2, CREDIT_NOTE, "CN-1", UIN_WITH_NUMBER, KARNATAKA);
    note.inventory_lines = vec![inv_line(100_000)].into();
    let b = uin_books(vec![note], INTRA_UIN);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready);
    assert_eq!(r.b2b, [] as [ledgerly_gst_formats::gstr1::B2bParty; 0]);
    let party = r.cdnr.first().unwrap();
    assert_eq!(party.ctin.as_str(), INTRA_UIN);
    let n = party.notes.first().unwrap();
    assert_eq!(n.kind, NoteKind::Credit);
    assert_eq!(n.value, paise(118_000));
    assert_eq!(
        n.items.first().unwrap().tax,
        ItemTax::CgstSgst {
            cgst: paise(9_000),
            sgst: paise(9_000)
        }
    );
}

// ---------------------------------------------------------------------------------------------
// Round s82: credit notes on supplies to an SEZ and on exports
//
// Sources, read 2026-12-20:
// * GSTN manual "Creation of Outward Supplies Return in GSTR-1"
//   (https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm),
//   Table 9B: a note to a registered recipient is a CDNR note with the checkboxes "Deemed Exports",
//   "SEZ Supplies with payment" and "SEZ supplies without payment" (section 6.4); a note to an
//   unregistered recipient has a Type of B2CL, "exports without payment" or "exports with payment"
//   (section 7.4), and for an export type the place of supply is not shown (section 7.9).
// * GSTR-3B help FAQ 6 (https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm): table 3.1(b)
//   is filled from tables 6A and 6B and the notes "pertaining to invoices declared in
//   Table-6A,6B" of table 9B.
// * The nature of a note is the nature of the invoice it corrects, found through the note's
//   reference (CGST Rules rule 53(1A)); the party alone does not say it.
// All sales below are 18 percent inter-State: IGST is 18 percent of the taxable value, none under
// LUT.

/// A sale of `amount` paise to `party` under `option`.
fn zr_sale(id: u64, number: &str, party: LedgerId, amount: i64, option: &str) -> Voucher {
    let mut v = zero_rated_sale(id, number, party, option);
    v.inventory_lines = vec![inv_line(amount)].into();
    v
}

/// A credit note of `amount` paise to `party` under `option`, naming `reference`.
fn zr_note(
    id: u64,
    number: &str,
    party: LedgerId,
    amount: i64,
    option: &str,
    reference: Option<&str>,
) -> Voucher {
    let mut n = voucher(id, CREDIT_NOTE, number, party, GUJARAT);
    if party == OVERSEAS {
        n.place_of_supply = None;
    }
    n.inventory_lines = vec![inv_line(amount)].into();
    n.rare.extra.insert(
        ledgerly_gst::classify::SUPPLY_OPTION_KEY.to_owned(),
        option.to_owned(),
    );
    n.reference = reference.map(Into::into);
    n
}

#[test]
fn a_partial_credit_note_on_an_sez_supply_with_payment_is_a_cdnr_note_of_that_type() {
    // provenance: derived (sources above). INV-1: taxable 1,000,000, IGST 180,000. CN-1 names
    // INV-1: taxable 400,000, IGST 18% = 72,000, value 472,000. CDNR of the SEZ unit's GSTIN,
    // invoice type SEWP, place of supply Gujarat. The invoice stays in Table 4 as it was.
    // Table 12 nets it: taxable 1,000,000 - 400,000 = 600,000, IGST 180,000 - 72,000 = 108,000,
    // value 708,000. Table 13 counts one credit note.
    let b = zero_rated_books(vec![
        zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "with_payment"),
        zr_note(2, "CN-1", SEZ_UNIT, 400_000, "with_payment", Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    let party = r.cdnr.first().unwrap();
    assert_eq!(party.ctin, gstin(BUYER_GSTIN));
    let n = party.notes.first().unwrap();
    assert_eq!(n.kind, NoteKind::Credit);
    assert_eq!(n.inv_type, B2bInvoiceType::SezWithPayment);
    assert_eq!(n.value, paise(472_000));
    assert_eq!(n.pos, state(GUJARAT));
    let item = n.items.first().unwrap();
    assert_eq!(item.taxable, paise(400_000));
    assert_eq!(item.tax, ItemTax::Igst(paise(72_000)));
    assert_eq!(r.b2b.first().unwrap().invoices.len(), 1);
    assert_eq!(r.cdnur, [] as [ledgerly_gst_formats::gstr1::CdnurNote; 0]);
    let h = r.hsn.first().unwrap();
    assert_eq!(h.taxable, paise(600_000));
    assert_eq!(h.igst, paise(108_000));
    assert_eq!(h.value, paise(708_000));
    let notes = r
        .doc_issue
        .iter()
        .find(|d| d.doc_type == DocType::CreditNote)
        .unwrap();
    assert_eq!(notes.ranges.first().unwrap().total, 1);
}

#[test]
fn a_full_credit_note_on_an_sez_supply_under_lut_is_a_cdnr_note_without_payment() {
    // provenance: derived (sources above). INV-1 under LUT: taxable 1,000,000, IGST 0. CN-1 for
    // all of it: taxable 1,000,000, IGST 0, value 1,000,000; invoice type SEWOP. Table 12 nets to
    // zero taxable value.
    let b = zero_rated_books(vec![
        zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "under_lut"),
        zr_note(2, "CN-1", SEZ_UNIT, 1_000_000, "under_lut", Some("INV-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    let n = r.cdnr.first().unwrap().notes.first().unwrap();
    assert_eq!(n.inv_type, B2bInvoiceType::SezWithoutPayment);
    assert_eq!(n.value, paise(1_000_000));
    let item = n.items.first().unwrap();
    assert_eq!(item.taxable, paise(1_000_000));
    assert_eq!(item.tax, ItemTax::Igst(Paise::ZERO));
    assert_eq!(r.hsn.first().unwrap().taxable, Paise::ZERO);
}

#[test]
fn a_partial_credit_note_on_an_export_with_payment_is_a_cdnur_note_of_export_type() {
    // provenance: derived (sources above). EXP-1: taxable 1,000,000, IGST 180,000. CN-1 names it:
    // taxable 250,000, IGST 45,000, value 295,000; CDNUR type "exports with payment", no place
    // of supply. Table 12's B2C tab nets: taxable 750,000, IGST 135,000; its B2B tab is empty.
    let b = zero_rated_books(vec![
        zr_sale(1, "EXP-1", OVERSEAS, 1_000_000, "with_payment"),
        zr_note(2, "CN-1", OVERSEAS, 250_000, "with_payment", Some("EXP-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    let n = r.cdnur.first().unwrap();
    assert_eq!(n.ur_type, CdnurType::ExportWithPayment);
    assert_eq!(n.kind, NoteKind::Credit);
    assert_eq!(n.value, paise(295_000));
    let item = n.items.first().unwrap();
    assert_eq!(item.taxable, paise(250_000));
    assert_eq!(item.tax, ItemTax::Igst(paise(45_000)));
    assert!(r.cdnr.is_empty() && r.b2cs.is_empty());
    let Outcome::Value(s) = split(&b, january()) else {
        panic!("unexpected Unsupported")
    };
    assert_eq!(s.b2b, [] as [ledgerly_gst_formats::gstr1::HsnRow; 0]);
    let row = s.b2c.first().unwrap();
    assert_eq!(row.taxable, paise(750_000));
    assert_eq!(row.igst, paise(135_000));
}

#[test]
fn a_full_credit_note_on_an_export_under_lut_is_a_cdnur_note_without_payment() {
    // provenance: derived (sources above). EXP-1 under LUT: taxable 1,000,000, IGST 0. CN-1 for
    // all of it: value 1,000,000, IGST 0; CDNUR type "exports without payment".
    let b = zero_rated_books(vec![
        zr_sale(1, "EXP-1", OVERSEAS, 1_000_000, "under_lut"),
        zr_note(2, "CN-1", OVERSEAS, 1_000_000, "under_lut", Some("EXP-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    let n = r.cdnur.first().unwrap();
    assert_eq!(n.ur_type, CdnurType::ExportWithoutPayment);
    assert_eq!(n.value, paise(1_000_000));
    assert_eq!(n.items.first().unwrap().tax, ItemTax::Igst(Paise::ZERO));
}

#[test]
fn a_note_in_a_later_period_than_its_invoice_is_placed_in_its_own_period() {
    // provenance: derived (sources above). INV-1 is dated 10 Dec 2025 (an earlier return), the
    // note 15 Jan 2026 names it with its date. January's return holds the CDNR note (taxable
    // 400,000, IGST 72,000) and no invoice; the invoice has no bucket in January.
    let mut invoice = zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "with_payment");
    invoice.date = date!(2025 - 12 - 10);
    let mut note = zr_note(2, "CN-1", SEZ_UNIT, 400_000, "with_payment", Some("INV-1"));
    note.reference_date = Some(date!(2025 - 12 - 10));
    let (r, buckets) = build(&zero_rated_books(vec![invoice, note]), &full_pack());
    assert_eq!(buckets.len(), 1);
    assert_eq!(bucket_of(&buckets, 2).bucket, Bucket::Ready, "{buckets:?}");
    assert_eq!(r.b2b, [] as [ledgerly_gst_formats::gstr1::B2bParty; 0]);
    let n = r.cdnr.first().unwrap().notes.first().unwrap();
    assert_eq!(n.inv_type, B2bInvoiceType::SezWithPayment);
    assert_eq!(n.items.first().unwrap().tax, ItemTax::Igst(paise(72_000)));
}

#[test]
fn a_note_whose_nature_differs_from_its_invoices_needs_correction() {
    // provenance: derived (sources above). INV-1 is with payment but CN-1 says under LUT: the
    // note has the invoice's nature, so it is listed with both natures named, and the export
    // note likewise.
    let b = zero_rated_books(vec![
        zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "with_payment"),
        zr_note(2, "CN-1", SEZ_UNIT, 400_000, "under_lut", Some("INV-1")),
        zr_sale(3, "EXP-1", OVERSEAS, 1_000_000, "under_lut"),
        zr_note(4, "CN-2", OVERSEAS, 400_000, "with_payment", Some("EXP-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 2, "an SEZ supply with payment of IGST");
    assert_needs_correction(&buckets, 4, "an export without payment of IGST");
    assert!(r.cdnr.is_empty() && r.cdnur.is_empty());
}

#[test]
fn a_note_with_no_usable_reference_needs_correction_and_says_what_to_enter() {
    // provenance: derived (sources above). No reference, or a reference no sale of the party
    // carries, leaves the invoice unknown, so neither note is placed.
    let b = zero_rated_books(vec![
        zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "with_payment"),
        zr_sale(2, "EXP-1", OVERSEAS, 1_000_000, "with_payment"),
        zr_note(3, "CN-1", SEZ_UNIT, 400_000, "with_payment", None),
        zr_note(4, "CN-2", OVERSEAS, 400_000, "with_payment", Some("EXP-9")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    assert_needs_correction(&buckets, 3, "enter the number of the invoice it corrects");
    assert_needs_correction(&buckets, 4, "names no sales invoice of this party");
    assert!(r.cdnr.is_empty() && r.cdnur.is_empty());
}

#[test]
fn the_json_writes_the_sez_note_in_cdnr_and_the_export_note_in_cdnur() {
    // provenance: derived (sources above) for the placement; the key names are those the writer
    // already uses and are not checked against an official sample. CN-1 (SEZ, with payment):
    // taxable 4,000.00, IGST 720.00, value 4,720.00. CN-2 (export, under LUT): taxable and value
    // 10,000.00, IGST 0.00. Both dated 15 Jan 2026.
    let b = zero_rated_books(vec![
        zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "with_payment"),
        zr_note(2, "CN-1", SEZ_UNIT, 400_000, "with_payment", Some("INV-1")),
        zr_sale(3, "EXP-1", OVERSEAS, 1_000_000, "under_lut"),
        zr_note(4, "CN-2", OVERSEAS, 1_000_000, "under_lut", Some("EXP-1")),
    ]);
    let (r, _) = build(&b, &full_pack());
    let json = gstr1_to_json(&r).unwrap();
    let registered = concat!(
        r#""cdnr":[{"ctin":"24AAACB1111C1ZT","nt":[{"ntty":"C","nt_num":"CN-1","#,
        r#""nt_dt":"15-01-2026","val":4720.00,"pos":"24","rchrg":"N","inv_typ":"SEWP","#,
        r#""itms":[{"num":1,"itm_det":{"rt":18,"txval":4000.00,"iamt":720.00}}]}]}]"#,
    );
    let export = concat!(
        r#""cdnur":[{"typ":"EXPWOP","ntty":"C","nt_num":"CN-2","nt_dt":"15-01-2026","#,
        r#""val":10000.00,"itms":[{"num":1,"itm_det":{"rt":18,"txval":10000.00,"iamt":0.00}}]}]"#,
    );
    assert!(json.contains(registered), "{json}");
    assert!(json.contains(export), "{json}");
}

/// The IGST of a line (these returns carry no other head).
fn igst_of(tax: ItemTax) -> i64 {
    match tax {
        ItemTax::Igst(i) => i.get(),
        ItemTax::CgstSgst { cgst, sgst } => cgst.get() + sgst.get(),
    }
}

#[test]
fn gstr_1_zero_rated_tables_net_of_notes_equal_gstr_3b_table_3_1_b() {
    // provenance: derived (sources above). Supplies: SEZ with payment 1,000,000 (IGST 180,000),
    // SEZ under LUT 500,000, export with payment 800,000 (IGST 144,000), export under LUT 200,000.
    // Notes: SEZ with payment 400,000 (IGST 72,000), export with payment 300,000 (IGST 54,000).
    // Net taxable value 1,000,000 + 500,000 + 800,000 + 200,000 - 400,000 - 300,000 = 1,800,000;
    // net IGST 180,000 + 144,000 - 72,000 - 54,000 = 198,000. GSTR-1 and GSTR-3B 3.1(b) agree.
    let b = zero_rated_books(vec![
        zr_sale(1, "INV-1", SEZ_UNIT, 1_000_000, "with_payment"),
        zr_sale(2, "INV-2", SEZ_UNIT, 500_000, "under_lut"),
        zr_sale(3, "EXP-1", OVERSEAS, 800_000, "with_payment"),
        zr_sale(4, "EXP-2", OVERSEAS, 200_000, "under_lut"),
        zr_note(5, "CN-1", SEZ_UNIT, 400_000, "with_payment", Some("INV-1")),
        zr_note(6, "CN-2", OVERSEAS, 300_000, "with_payment", Some("EXP-1")),
    ]);
    let (r, buckets) = build(&b, &full_pack());
    for id in 1..=6 {
        assert_eq!(bucket_of(&buckets, id).bucket, Bucket::Ready, "{buckets:?}");
    }
    let (mut taxable, mut igst) = (0_i64, 0_i64);
    for item in r
        .b2b
        .iter()
        .flat_map(|p| &p.invoices)
        .flat_map(|i| &i.items)
    {
        taxable += item.taxable.get();
        igst += igst_of(item.tax);
    }
    for item in r
        .exp
        .iter()
        .flat_map(|g| &g.invoices)
        .flat_map(|i| &i.items)
    {
        taxable += item.taxable.get();
        igst += item.igst.get();
    }
    for item in r.cdnr.iter().flat_map(|p| &p.notes).flat_map(|n| &n.items) {
        taxable -= item.taxable.get();
        igst -= igst_of(item.tax);
    }
    for item in r.cdnur.iter().flat_map(|n| &n.items) {
        taxable -= item.taxable.get();
        igst -= igst_of(item.tax);
    }
    assert_eq!((taxable, igst), (1_800_000, 198_000));
    let Outcome::Value(w) =
        build_gstr3b(&b, &gstin(OWN_GSTIN), january(), &full_pack(), None).unwrap()
    else {
        panic!("GSTR-3B is unexpectedly Unsupported")
    };
    assert_eq!(w.zero_rated_value, paise(taxable));
    assert_eq!(w.zero_rated_tax.integrated, paise(igst));
}

/// Table 13's invoice rows for sales with these numbers, as (from, to, total).
fn invoice_runs(numbers: &[&str]) -> Vec<(String, String, u32)> {
    let vouchers = (1_u64..)
        .zip(numbers)
        .map(|(id, number)| sale(id, number, REGISTERED, GUJARAT, &[1_000_000]))
        .collect();
    let (r, _) = build(&books(vouchers), &full_pack());
    assert_eq!(r.doc_issue.len(), 1);
    r.doc_issue
        .first()
        .unwrap()
        .ranges
        .iter()
        .map(|d| (d.from.clone(), d.to.clone(), d.total))
        .collect()
}

#[test]
fn numbers_with_a_suffix_are_one_series_in_table_13() {
    // provenance: derived from the Table 13 columns: "Sr. No. From", "To", "Total number". A voucher
    // type whose suffix is `/25-26` numbers its invoices 9/25-26, 10/25-26, 11/25-26: one series of
    // three, not three series of one. 13/25-26 leaves a gap (12), so it is a run of its own.
    let run = |from: &str, to: &str, n| (from.to_owned(), to.to_owned(), n);
    assert_eq!(
        invoice_runs(&["9/25-26", "10/25-26", "11/25-26", "13/25-26"]),
        vec![
            run("13/25-26", "13/25-26", 1),
            run("9/25-26", "11/25-26", 3),
        ]
    );
}

#[test]
fn the_digits_at_the_end_count_when_numbers_share_the_text_before_them() {
    // provenance: derived. Two series, 04/ and 05/, each counted by its last digits: 04/1 to 04/2
    // and 05/1 to 05/2. The middle digits are not a counter although they differ by one.
    let run = |from: &str, to: &str, n| (from.to_owned(), to.to_owned(), n);
    assert_eq!(
        invoice_runs(&["S/04/1", "S/04/2", "S/05/1", "S/05/2"]),
        vec![run("S/04/1", "S/04/2", 2), run("S/05/1", "S/05/2", 2)]
    );
}
