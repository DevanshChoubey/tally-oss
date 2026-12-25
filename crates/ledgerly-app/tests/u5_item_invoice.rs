//! Card U5: item invoice entry. Every expected value is derived by hand and the derivation is
//! written next to it; nothing is copied from this crate's output. The books are a small
//! fictional fixture built here.
//!
//! The GST block is host-supplied (this crate cannot call the engine). The `GstBlock` built in
//! this file is a test double standing in for the engine's answer; its figures are derived by
//! hand from the 18% slab (CGST 9% + SGST 9%) and only check that the screen shows, checks and
//! passes on exactly what it is given. They say nothing about what the real engine returns.
//!
//! Amount-in-words wording ("Rupees ... Only") is card C1's convention, which C1 itself marks as
//! not sourced; these tests only check the number words, which are derived from the amount.
//!
//! Pending (no provenance, so the screen answers `Unsupported` and a test asserts that): bill
//! references on a bill-wise party, rounding of a quantity x rate product that has more than two
//! decimals of a rupee. Godown and batch allocation are built (round s25).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::assigning_clones,
    clippy::many_single_char_names,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_app::screens::item_invoice::{
    AllocColumn, AllocRow, BatchHit, Field, GstBlock, GstBlockLine, GstResult, GstStatus, GstTotal,
    InvoiceError, InvoiceKind, ItemInvoiceScreen, parse_place, place_label, search_items,
};
use ledgerly_app::screens::voucher_entry::{OpenError, format_entry_date};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{
    BatchId, Date, Decimal, FinancialYear, GodownId, GroupId, Gstin, LedgerId, Outcome, Paise,
    Rate, SignedAmount, StateCode, StockItemId, UnitId, Unsupported, VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Batch, BillWiseConfig, Books, Company, EntityKind, Features, Godown,
    GodownAllocation, GstLine, Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, StockItem, StoredGst,
    TaxLedgerKind, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
    VoucherType,
};
use time::macros::date;

// ---- fixture ---------------------------------------------------------------------------------

const SHARMA: LedgerId = LedgerId(1);
const SALES: LedgerId = LedgerId(2);
const CGST: LedgerId = LedgerId(3);
const SGST: LedgerId = LedgerId(4);
const KAVERI: LedgerId = LedgerId(5);

const T_SALES: VoucherTypeId = VoucherTypeId(1);
const T_PURCHASE: VoucherTypeId = VoucherTypeId(2);
const T_JOURNAL: VoucherTypeId = VoucherTypeId(3);
const T_STOCK: VoucherTypeId = VoucherTypeId(4);
const T_OFF: VoucherTypeId = VoucherTypeId(5);

const NOS: UnitId = UnitId(1);
const KG: UnitId = UnitId(2);
const WIDGET: StockItemId = StockItemId(1);
const BIG_WIDGET: StockItemId = StockItemId(2);
const TEA: StockItemId = StockItemId(3);
const BATCHED: StockItemId = StockItemId(4);

const TODAY: Date = date!(2026 - 11 - 21);

fn ledger(id: LedgerId, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GroupId(1)),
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

fn unit(id: UnitId, symbol: &str, decimals: u8) -> Unit {
    Unit {
        id,
        symbol: symbol.to_owned(),
        formal_name: symbol.to_owned(),
        decimals,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    }
}

fn item(id: StockItemId, name: &str, aliases: &[&str], unit: UnitId, batches: bool) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        group: None,
        unit,
        alt_unit: None,
        hsn: None,
        gst_history: Vec::new(),
        valuation: ValuationMethod::AverageCost,
        batches_enabled: batches,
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

fn voucher_type(
    id: VoucherTypeId,
    name: &str,
    base: BaseVoucherKind,
    method: NumberingMethod,
    active: bool,
) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.chars().take(3).collect(),
        numbering: NumberingConfig {
            method,
            prevent_renumbering: false,
            prefix: String::new(),
            suffix: String::new(),
            width: 4,
            restart: RestartPeriod::Yearly,
            series: Vec::new(),
            start: 1,
            prefill_zero: true,
        },
        active,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

fn add_ledgers(masters: &mut Masters) {
    let mut sharma = ledger(SHARMA, "Sharma Traders");
    sharma.party = Some(PartyDetails {
        registration: RegistrationType::Regular,
        // A valid GSTIN from ledgerly-core's own tested vectors (gstin.rs `VALID`).
        gstin: Some(Gstin::parse("29ABCDE1234F1ZW").unwrap()),
        pan: None,
        state: None,
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut kaveri = ledger(KAVERI, "Kaveri Packaging");
    kaveri.bill_wise = Some(BillWiseConfig {
        default_credit_days: Some(30),
    });
    for l in [
        sharma,
        ledger(SALES, "Sales - Local"),
        ledger(CGST, "Output CGST"),
        ledger(SGST, "Output SGST"),
        kaveri,
    ] {
        masters.ledgers.insert(l.id, l);
    }
}

fn add_stock(masters: &mut Masters) {
    for u in [unit(NOS, "Nos", 0), unit(KG, "Kg", 3)] {
        masters.units.insert(u.id, u);
    }
    for i in [
        item(WIDGET, "Widget Large", &["WL"], NOS, false),
        item(BIG_WIDGET, "Big Widget", &[], NOS, false),
        item(TEA, "Loose Tea", &["chai"], KG, false),
        item(BATCHED, "Syrup", &[], NOS, true),
    ] {
        masters.stock_items.insert(i.id, i);
    }
}

fn add_voucher_types(masters: &mut Masters) {
    for t in [
        voucher_type(
            T_SALES,
            "Sales",
            BaseVoucherKind::Sales,
            NumberingMethod::Automatic,
            true,
        ),
        voucher_type(
            T_PURCHASE,
            "Purchase",
            BaseVoucherKind::Purchase,
            NumberingMethod::Manual,
            true,
        ),
        voucher_type(
            T_JOURNAL,
            "Journal",
            BaseVoucherKind::Journal,
            NumberingMethod::Automatic,
            true,
        ),
        voucher_type(
            T_STOCK,
            "Stock Journal",
            BaseVoucherKind::StockJournal,
            NumberingMethod::Automatic,
            true,
        ),
        voucher_type(
            T_OFF,
            "Credit Note",
            BaseVoucherKind::CreditNote,
            NumberingMethod::Automatic,
            false,
        ),
    ] {
        masters.voucher_types.insert(t.id, t);
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: ledgerly_core::CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        // A GST company: these invoices ask the place of supply and the GST engine (round s27:
        // a company without GST is asked neither).
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn books() -> Books {
    let mut masters = Masters::default();
    add_ledgers(&mut masters);
    add_stock(&mut masters);
    add_voucher_types(&mut masters);
    Books {
        company: company(),
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn open(b: &Books, t: VoucherTypeId) -> ItemInvoiceScreen {
    match ItemInvoiceScreen::open(b, t, fy(), TODAY).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

/// Types a complete one-line sales invoice with the keyboard flow: 100 Nos of "Widget Large" at
/// 100.00 to Sharma Traders, place of supply 27, sales ledger "Sales - Local".
fn fill(s: &mut ItemInvoiceScreen, m: &Masters) {
    assert_eq!(s.focus(), Field::Party);
    s.set_party_text("sharma");
    s.submit(m);
    assert_eq!(s.focus(), Field::Place);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(m);
    assert_eq!(s.focus(), Field::Account);
    s.set_account_text("sales");
    s.submit(m);
    assert_eq!(s.focus(), Field::Reference);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, "widget");
    s.submit(m);
    assert_eq!(s.focus(), Field::Qty(0));
    s.draft_mut().rows[0].qty_text = "100".to_owned();
    s.submit(m);
    assert_eq!(s.focus(), Field::Rate(0));
    s.draft_mut().rows[0].rate_text = "100".to_owned();
    s.submit(m);
    // The discount and typed-amount columns are hidden by default (the mock's line table has
    // neither, design/mock-v2/index.html line 1295), so Enter on the rate opens the next line.
    assert_eq!(s.focus(), Field::Item(1));
}

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// Stand-in for the engine's answer for the filled invoice (100 x 100.00 = 10,000.00 taxable).
///
/// provenance: derived. The 18% slab is CGST 9% + SGST 9%. Taxable 10,000.00; CGST = 10,000 x 9%
/// = 900.00; SGST = 900.00; no round-off because the total is already a whole rupee; invoice
/// total = 10,000 + 900 + 900 = 11,800.00. Postings: party Dr 11,800, sales Cr 10,000, CGST Cr 900,
/// SGST Cr 900 (Dr total 11,800 = Cr total 11,800).
fn block_for_10000() -> GstBlock {
    let gst_line = |ledger, kind, tax| GstLine {
        ledger,
        kind,
        taxable: rupees(10_000),
        rate_percent: Rate(Decimal::from(9)),
        tax,
    };
    GstBlock {
        pack_version: "test-pack".to_owned(),
        lines: vec![GstBlockLine {
            taxable: rupees(10_000),
            rate_percent: Decimal::from(18),
        }],
        taxable_total: rupees(10_000),
        rate_rows: Vec::new(),
        heads: vec![
            GstTotal {
                head: "CGST".to_owned(),
                amount: rupees(900),
            },
            GstTotal {
                head: "SGST".to_owned(),
                amount: rupees(900),
            },
        ],
        round_off: Paise::ZERO,
        invoice_total: rupees(11_800),
        ledger_lines: vec![
            line(SHARMA, SignedAmount::dr(rupees(11_800))),
            line(SALES, SignedAmount::cr(rupees(10_000))),
            line(CGST, SignedAmount::cr(rupees(900))),
            line(SGST, SignedAmount::cr(rupees(900))),
        ],
        stored: Some(StoredGst {
            pack_version: "test-pack".to_owned(),
            lines: vec![
                gst_line(CGST, TaxLedgerKind::Cgst, rupees(900)),
                gst_line(SGST, TaxLedgerKind::Sgst, rupees(900)),
            ],
            round_off: Paise::ZERO,
        }),
        eligible_itc: None,
        reverse_charge: None,
        no_tax: None,
        forex: Vec::new(),
    }
}

/// A filled screen with the stand-in engine answer already handed in.
fn answered(b: &Books) -> (ItemInvoiceScreen, Voucher) {
    let m = &b.masters;
    let mut s = open(b, T_SALES);
    fill(&mut s, m);
    let v = s.take_compute_request(m).unwrap();
    s.set_gst(v.clone(), GstResult::Computed(block_for_10000()));
    (s, v)
}

// ---- opening ---------------------------------------------------------------------------------

#[test]
fn sales_purchase_and_notes_open_every_other_kind_is_unsupported() {
    let b = books();
    // provenance: design (plan card U5: item invoice entry for the four invoice kinds).
    assert!(
        ItemInvoiceScreen::open(&b, T_SALES, fy(), TODAY)
            .unwrap()
            .value()
            .is_some()
    );
    assert!(
        ItemInvoiceScreen::open(&b, T_PURCHASE, fy(), TODAY)
            .unwrap()
            .value()
            .is_some()
    );
    for t in [T_JOURNAL, T_STOCK] {
        let out = ItemInvoiceScreen::open(&b, t, fy(), TODAY).unwrap();
        assert!(out.is_unsupported(), "type {t:?} must be unsupported");
    }
    assert_eq!(
        ItemInvoiceScreen::open(&b, VoucherTypeId(99), fy(), TODAY).err(),
        Some(OpenError::UnknownVoucherType(VoucherTypeId(99)))
    );
    assert!(matches!(
        ItemInvoiceScreen::open(&b, T_OFF, fy(), TODAY),
        Err(OpenError::Inactive(_))
    ));
    assert!(matches!(
        InvoiceKind::from_base(BaseVoucherKind::DebitNote),
        Outcome::Value(InvoiceKind::DebitNote)
    ));
}

#[test]
fn title_names_the_voucher_type() {
    let b = books();
    assert_eq!(
        open(&b, T_SALES).title(&ledgerly_app::i18n::Tr::default()),
        "Sales invoice"
    );
}

// ---- line amounts (arithmetic on typed input only) --------------------------------------------

fn amount_of(
    b: &Books,
    qty: &str,
    rate: &str,
    discount: &str,
    typed: &str,
    item: StockItemId,
) -> Result<Paise, InvoiceError> {
    let m = &b.masters;
    let mut s = open(b, T_SALES);
    fill(&mut s, m);
    let row = &mut s.draft_mut().rows[0];
    row.item = Some(item);
    row.qty_text = qty.to_owned();
    row.rate_text = rate.to_owned();
    row.discount_text = discount.to_owned();
    row.amount_text = typed.to_owned();
    let v = s.draft().build_voucher(m, fy())?;
    Ok(v.inventory_lines[0].amount)
}

#[test]
fn line_amount_is_quantity_times_rate() {
    let b = books();
    // provenance: derived. 100 x 100.00 = 10,000.00 rupees = 1,000,000 paise.
    assert_eq!(
        amount_of(&b, "100", "100", "", "", WIDGET),
        Ok(Paise::new(1_000_000))
    );
    // provenance: derived. 2.5 kg x 120.00 = 300.00 rupees = 30,000 paise (Kg allows 3 decimals).
    assert_eq!(
        amount_of(&b, "2.5", "120", "", "", TEA),
        Ok(Paise::new(30_000))
    );
}

#[test]
fn discount_reduces_the_line() {
    let b = books();
    // provenance: derived. 100 x 100.00 = 10,000.00; 10% discount leaves 90% = 9,000.00 rupees =
    // 900,000 paise.
    assert_eq!(
        amount_of(&b, "100", "100", "10", "", WIDGET),
        Ok(Paise::new(900_000))
    );
    // provenance: derived. 100% discount leaves nothing.
    assert_eq!(
        amount_of(&b, "100", "100", "100", "", WIDGET),
        Ok(Paise::ZERO)
    );
}

#[test]
fn a_product_with_a_fraction_of_a_paisa_needs_a_typed_amount() {
    let b = books();
    // provenance: derived. 3 x 33.333 = 99.999 rupees: three decimals, so no paisa value exists
    // without choosing a rounding rule, and none has provenance for line amounts (pending). The
    // screen refuses to pick one.
    assert!(matches!(
        amount_of(&b, "3", "33.333", "", "", WIDGET),
        Err(InvoiceError::NeedsAmount { line: 1 })
    ));
    // With the amount typed, that is the amount: 100 rupees = 10,000 paise.
    assert_eq!(
        amount_of(&b, "3", "33.333", "", "100", WIDGET),
        Ok(Paise::new(10_000))
    );
}

/// S26: an item line takes no amount in a foreign currency yet. `$100 @ 80` is worth 8,000.00
/// rupees, but saving only the rupees would drop the dollars the party's foreign outstanding is
/// read from, so the screen refuses it instead of keeping it in rupees.
///
/// Seen failing (2026-11-30): `Ok(Paise(800000))`, the dollars dropped.
#[test]
fn a_foreign_amount_on_an_item_line_is_refused_not_kept_in_rupees() {
    let b = books();
    match amount_of(&b, "100", "100", "", "$100 @ 80", WIDGET) {
        Err(e) => assert!(e.to_string().contains("rupees"), "{e}"),
        Ok(p) => panic!("kept as {p:?}"),
    }
}

#[test]
fn bad_quantities_rates_and_discounts_are_errors_not_numbers() {
    let b = books();
    // provenance: design (rule A1). Nos allows 0 decimals (unit master), Kg allows 3.
    for (qty, rate, disc, item) in [
        ("2.5", "10", "", WIDGET),
        ("2.5555", "10", "", TEA),
        ("0", "10", "", WIDGET),
        ("-1", "10", "", WIDGET),
        ("abc", "10", "", WIDGET),
        ("", "10", "", WIDGET),
        ("1", "", "", WIDGET),
        ("1", "1,000", "", WIDGET),
        ("1", "10", "101", WIDGET),
        ("1", "10", "x", WIDGET),
    ] {
        assert!(
            matches!(
                amount_of(&b, qty, rate, disc, "", item),
                Err(InvoiceError::Line { line: 1, .. })
            ),
            "{qty:?} x {rate:?} less {disc:?} on {item:?} must be a line error"
        );
    }
}

// ---- place of supply -------------------------------------------------------------------------

#[test]
fn place_of_supply_is_read_from_a_code_a_name_or_a_unique_prefix() {
    // provenance: derived from ledgerly-core's table: 27 = Maharashtra, 29 = Karnataka.
    assert_eq!(parse_place("27").unwrap().get(), 27);
    assert_eq!(parse_place(" maharashtra ").unwrap().get(), 27);
    assert_eq!(parse_place("karn").unwrap().get(), 29);
    assert_eq!(parse_place("27 Maharashtra").unwrap().get(), 27);
    assert_eq!(place_label(StateCode::new(29).unwrap()), "29 Karnataka");
    // "ma" starts Maharashtra, Manipur and Madhya Pradesh: ambiguous, never guessed.
    assert!(matches!(parse_place("ma"), Err(InvoiceError::Place(_))));
    // Not a code in the table, empty, unknown name.
    for bad in ["98", "", "  ", "atlantis", "300"] {
        assert!(
            matches!(parse_place(bad), Err(InvoiceError::Place(_))),
            "{bad:?}"
        );
    }
    // Pre-merger code 25 is not reachable by name ("daman" would otherwise pick it).
    assert!(matches!(parse_place("daman"), Err(InvoiceError::Place(_))));
}

// ---- item type-ahead -------------------------------------------------------------------------

#[test]
fn item_search_ranks_prefix_before_word_before_substring_and_finds_aliases() {
    let b = books();
    let m = &b.masters;
    // provenance: design (same ranking rule as the ledger type-ahead): "widget" is a prefix of
    // "Widget Large" (rank 1) and starts the second word of "Big Widget" (rank 2).
    let names: Vec<String> = search_items(m, "widget")
        .into_iter()
        .map(|h| h.name)
        .collect();
    assert_eq!(names, ["Widget Large", "Big Widget"]);
    // Alias match is reported.
    let hits = search_items(m, "chai");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "Loose Tea");
    assert_eq!(hits[0].via_alias.as_deref(), Some("chai"));
    assert_eq!(hits[0].unit.as_deref(), Some("Kg"));
    // Empty query lists everything; no match lists nothing.
    assert_eq!(search_items(m, "").len(), 4);
    // An empty query lists items by name. Nothing was typed, so no alias can have matched: derived
    // from the doc contract "an empty query lists every item", not from engine output.
    assert!(search_items(m, "").iter().all(|h| h.via_alias.is_none()));
    assert_eq!(
        search_items(m, "zzz"),
        [] as [ledgerly_app::screens::item_invoice::ItemHit; 0]
    );
}

// ---- building the voucher --------------------------------------------------------------------

#[test]
fn the_filled_invoice_becomes_an_item_invoice_voucher_without_accounting_or_gst() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    // Enter after the last line's discount opens a new blank line.
    assert_eq!(s.focus(), Field::Item(1));
    assert_eq!(s.draft().rows.len(), 2);
    assert_eq!(s.draft().place_text, "27 Maharashtra");
    let v = s.draft().build_voucher(m, fy()).unwrap();
    assert_eq!(v.mode, VoucherMode::ItemInvoice);
    assert_eq!(v.status, VoucherStatus::Regular);
    assert_eq!(v.party, Some(SHARMA));
    assert_eq!(v.place_of_supply.map(StateCode::get), Some(27));
    assert_eq!(v.date, TODAY);
    assert_eq!(v.type_id, T_SALES);
    // Blank trailing line is skipped; the one line carries the item, qty, rate and sales ledger.
    assert_eq!(v.inventory_lines.len(), 1);
    let l = &v.inventory_lines[0];
    assert_eq!(l.item, WIDGET);
    assert_eq!(l.unit, NOS);
    assert_eq!(l.qty.0, Decimal::from(100));
    assert_eq!(l.rate.0, Decimal::from(100));
    assert_eq!(l.ledger, Some(SALES));
    assert_eq!(l.discount_percent, None);
    // The tax engine owns these.
    assert_eq!(*v.ledger_lines, [] as [ledgerly_model::LedgerLine; 0]);
    assert!(v.gst.is_none());
}

#[test]
fn missing_pieces_are_named_and_nothing_is_defaulted() {
    let b = books();
    let m = &b.masters;
    // Nothing entered: the party is the first thing missing.
    let s = open(&b, T_SALES);
    assert_eq!(
        s.draft().build_voucher(m, fy()),
        Err(InvoiceError::Missing { field: "Party" })
    );
    // Party and lines but no place of supply: never guessed from the party or the company.
    let mut s = open(&b, T_SALES);
    s.set_party_text("sharma");
    s.submit(m);
    let r = s.draft().build_voucher(m, fy());
    assert!(matches!(r, Err(InvoiceError::Place(_))), "{r:?}");
    // No sales ledger.
    s.draft_mut().place_text = "27".to_owned();
    assert_eq!(
        s.draft().build_voucher(m, fy()),
        Err(InvoiceError::Missing {
            field: "Sales ledger"
        })
    );
    // Manual numbering (the Purchase type) needs the number before anything else.
    let p = open(&b, T_PURCHASE);
    assert_eq!(
        p.draft().build_voucher(m, fy()),
        Err(InvoiceError::Missing {
            field: "voucher number"
        })
    );
    assert!(p.draft().number_required);
    assert!(!s.draft().number_required);
}

#[test]
fn no_items_is_an_error() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    s.set_item_text(0, "");
    s.draft_mut().rows[0].qty_text.clear();
    s.draft_mut().rows[0].rate_text.clear();
    assert_eq!(
        s.draft().build_voucher(m, fy()),
        Err(InvoiceError::Missing { field: "an item" })
    );
}

#[test]
fn a_half_filled_line_is_an_error_not_skipped() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    s.draft_mut().rows[1].qty_text = "5".to_owned();
    assert!(matches!(
        s.draft().build_voucher(m, fy()),
        Err(InvoiceError::Line { line: 2, .. })
    ));
}

#[test]
fn bill_wise_party_godowns_and_batches_are_unsupported_not_guessed() {
    let b = books();
    let m = &b.masters;
    // Bill references are entered in More details now (s9), so a bill-wise party's invoice
    // builds; the engine names and checks the bills (tests/s9_invoice_bills.rs in ledgerly-api).
    // This used to assert Unsupported under "pending: bill references are not entered here".
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    s.draft_mut().party = Some(KAVERI);
    assert!(s.draft().build_voucher(m, fy()).is_ok());
    // Updated on the owner's instruction (2026-11-21) that everything follows Tally. This used
    // to assert Unsupported for a company with one godown (then "pending: godown allocation").
    // The TallyPrime godowns FAQ
    // <https://help.tallysolutions.com/tally-prime/godowns-locations/godowns-locations-faq-tally/>
    // (accessed 2026-11-21) says stock goes to the default godown, Main Location, and voucher
    // entry offers no godown list. So with Main Location the only godown, the whole line goes
    // there without asking.
    let mut with_godown = books();
    with_godown.masters.godowns.insert(
        GodownId(1),
        Godown {
            id: GodownId(1),
            name: "Main".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        },
    );
    let mut s = open(&with_godown, T_SALES);
    fill(&mut s, &with_godown.masters);
    let voucher = s.draft().build_voucher(&with_godown.masters, fy()).unwrap();
    for line in &voucher.inventory_lines {
        assert_eq!(
            line.godowns,
            vec![GodownAllocation {
                godown: GodownId(1),
                batch: None,
                qty: line.qty,
                amount: line.amount,
            }]
        );
    }
    // Changed in round s25 on purpose (stricter than the old blanket Unsupported): with more than
    // one godown the screen asks for the godowns in Stock Item Allocations
    // (<https://help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/>,
    // read 2026-11-29), and a line with no godown chosen is refused on that line, naming the
    // godown, instead of being guessed into one.
    with_godown.masters.godowns.insert(
        GodownId(2),
        Godown {
            id: GodownId(2),
            name: "Store Room".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        },
    );
    let mut s = open(&with_godown, T_SALES);
    s.set_party_text("sharma");
    s.submit(&with_godown.masters);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(&with_godown.masters);
    s.set_account_text("sales");
    s.submit(&with_godown.masters);
    s.submit(&with_godown.masters);
    s.set_item_text(0, "widget");
    s.submit(&with_godown.masters);
    assert!(
        s.allocating().is_some(),
        "Enter on the item opens the allocations"
    );
    s.draft_mut().rows[0].qty_text = "100".to_owned();
    s.draft_mut().rows[0].rate_text = "100".to_owned();
    match s.draft().build_voucher(&with_godown.masters, fy()) {
        Err(InvoiceError::Line { line: 1, reason }) => assert!(
            reason.starts_with("choose a godown"),
            "unexpected reason: {reason}"
        ),
        other => panic!("expected the line to ask for a godown, got {other:?}"),
    }
    // Round s25: a line of an item kept in batches asks for its batch allocations (stricter than
    // the earlier `Unsupported`: the line is refused with the reason).
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    s.draft_mut().rows[0].item = Some(BATCHED);
    match s.draft().build_voucher(m, fy()) {
        Err(InvoiceError::Line { line: 1, reason }) => assert_eq!(
            reason,
            "choose a batch: press Enter on the item to open Stock Item Allocations"
        ),
        other => panic!("expected the line to ask for a batch, got {other:?}"),
    }
}

// ---- the GST block shows engine output -------------------------------------------------------

#[test]
fn the_block_is_incomplete_then_not_computed_then_shows_exactly_the_engine_answer() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    assert!(matches!(s.gst_status(m), GstStatus::Incomplete(_)));
    assert!(s.take_compute_request(m).is_none());
    fill(&mut s, m);
    assert_eq!(s.gst_status(m), GstStatus::NotComputedYet);
    assert!(s.invoice_total_in_words(m).is_none());
    // One request per exact voucher.
    let v = s.take_compute_request(m).unwrap();
    assert!(s.take_compute_request(m).is_none());
    s.set_gst(v, GstResult::Computed(block_for_10000()));
    let GstStatus::Computed(block) = s.gst_status(m) else {
        panic!("expected the engine's answer");
    };
    // provenance: derived, see `block_for_10000`: 10,000 + 900 + 900 = 11,800.
    assert_eq!(block.taxable_total, rupees(10_000));
    assert_eq!(block.invoice_total, rupees(11_800));
    assert_eq!(block.heads[0].amount, rupees(900));
    assert_eq!(block.heads[1].amount, rupees(900));
    assert_eq!(block.round_off, Paise::ZERO);
}

#[test]
fn amount_in_words_comes_from_the_engines_total() {
    let b = books();
    let (s, _) = answered(&b);
    let words = s.invoice_total_in_words(&b.masters).unwrap();
    // provenance: derived. 11,800 = eleven thousand eight hundred. The "Rupees ... Only" wrapper is
    // card C1's convention, which C1 marks as unsourced, so only the number words are asserted.
    assert!(words.contains("Eleven Thousand"), "{words}");
    assert!(words.contains("Eight Hundred"), "{words}");
    assert!(words.ends_with("Only"), "{words}");
}

#[test]
fn an_edit_makes_the_answer_stale_and_nothing_old_is_shown_or_saved() {
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    assert!(matches!(s.gst_status(m), GstStatus::Computed(_)));
    // Change the quantity: 100 -> 101. The held answer was for 100.
    s.draft_mut().rows[0].qty_text = "101".to_owned();
    assert_eq!(s.gst_status(m), GstStatus::NotComputedYet);
    assert!(s.invoice_total_in_words(m).is_none());
    s.save(m);
    assert!(s.error_text().unwrap().contains("not been computed"));
    assert!(s.take_save_request().is_none());
    // A new request is made for the new voucher.
    assert!(s.take_compute_request(m).is_some());
    // Changing the place of supply, party or date is stale too.
    let (mut s, _) = answered(&b);
    s.draft_mut().place_text = "29".to_owned();
    assert_eq!(s.gst_status(m), GstStatus::NotComputedYet);
    let (mut s, _) = answered(&b);
    s.draft_mut().date_text = format_entry_date(date!(2026 - 11 - 22));
    assert_eq!(s.gst_status(m), GstStatus::NotComputedYet);
    let (mut s, _) = answered(&b);
    s.draft_mut().narration = "x".to_owned();
    assert_eq!(s.gst_status(m), GstStatus::NotComputedYet);
}

#[test]
fn an_engine_unsupported_reason_is_shown_and_blocks_save() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    let v = s.take_compute_request(m).unwrap();
    let reason = Unsupported {
        what: "GST cess".to_owned(),
        reason: "no verified cess rate is available".to_owned(),
    };
    s.set_gst(v, GstResult::Unsupported(reason.clone()));
    assert_eq!(s.gst_status(m), GstStatus::Unsupported(&reason));
    s.save(m);
    let e = s.error_text().unwrap();
    assert!(
        e.contains("GST cess") && e.contains("no verified cess rate"),
        "{e}"
    );
    assert!(s.take_save_request().is_none());
}

#[test]
fn an_engine_failure_is_shown_and_blocks_save() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    let v = s.take_compute_request(m).unwrap();
    s.set_gst(v, GstResult::Failed("rule pack missing".to_owned()));
    assert_eq!(s.gst_status(m), GstStatus::Failed("rule pack missing"));
    s.save(m);
    assert!(s.error_text().unwrap().contains("rule pack missing"));
}

#[test]
fn an_answer_that_does_not_describe_the_invoice_is_refused() {
    let b = books();
    let m = &b.masters;
    // Taxable value of the line differs from the invoice line (10,000.00): 9,999.00.
    let mut wrong_lines = block_for_10000();
    wrong_lines.lines[0].taxable = rupees(9_999);
    // The party line is not the invoice total: 11,799.00 against 11,800.00.
    let mut wrong_party = block_for_10000();
    wrong_party.ledger_lines[0] = line(SHARMA, SignedAmount::dr(rupees(11_799)));
    // Two lines for a one-line invoice.
    let mut extra_line = block_for_10000();
    extra_line.lines.push(extra_line.lines[0].clone());
    for block in [wrong_lines, wrong_party, extra_line] {
        let mut s = open(&b, T_SALES);
        fill(&mut s, m);
        let v = s.take_compute_request(m).unwrap();
        s.set_gst(v, GstResult::Computed(block));
        assert!(matches!(s.gst_status(m), GstStatus::Failed(_)));
        assert!(s.invoice_total_in_words(m).is_none());
    }
}

// ---- save ------------------------------------------------------------------------------------

#[test]
fn save_hands_the_host_the_voucher_with_the_engines_lines_and_gst() {
    let b = books();
    let m = &b.masters;
    let (mut s, requested) = answered(&b);
    s.save(m);
    let v = s.take_save_request().unwrap();
    assert!(s.take_save_request().is_none());
    // The accounting lines and stored GST are exactly the engine's; the rest is the request.
    let block = block_for_10000();
    assert_eq!(v.ledger_lines, block.ledger_lines.into());
    assert_eq!(v.gst, (block.stored).map(Box::new));
    assert_eq!(v.inventory_lines, requested.inventory_lines);
    assert_eq!(v.party, requested.party);
    assert_eq!(v.place_of_supply, requested.place_of_supply);
    // provenance: derived. Dr 11,800 = Cr 10,000 + 900 + 900.
    let dr: i64 = v
        .ledger_lines
        .iter()
        .filter(|l| l.amount.side == ledgerly_core::DrCr::Dr)
        .map(|l| l.amount.amount.get())
        .sum();
    let cr: i64 = v
        .ledger_lines
        .iter()
        .filter(|l| l.amount.side == ledgerly_core::DrCr::Cr)
        .map(|l| l.amount.amount.get())
        .sum();
    assert_eq!((dr, cr), (1_180_000, 1_180_000));
}

#[test]
fn confirmed_save_starts_a_fresh_invoice_and_a_failed_save_keeps_the_screen() {
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    s.save(m);
    let _ = s.take_save_request().unwrap();
    s.save_failed("period is locked");
    assert!(s.error_text().unwrap().contains("period is locked"));
    assert!(!s.draft().is_blank());
    s.confirm_saved();
    // The mock's saved state keeps the party and the date and has no lines (design/mock-v2/
    // index.html line 1269), so the lines are what must be empty.
    assert!(s.draft().rows.iter().all(|r| r.item.is_none()));
    assert_eq!(s.draft().narration, "");
    assert_eq!(s.focus(), Field::Party);
    assert!(matches!(s.gst_status(m), GstStatus::Incomplete(_)));
    assert_eq!(s.info_text(), Some("Saved."));
}

#[test]
fn enter_on_narration_saves_when_the_answer_is_current() {
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    // Item(1) is blank: Enter goes to the narration and the empty entry row stays at the end of
    // the line list. provenance: derived from design/mock-v2/index.html (`SCREENS['sales-invoice']`
    // render: a list of fewer than four lines always ends in one empty row, in every state, e.g.
    // `period-locked` draws two lines and a third empty row). Only the first line is typed, so
    // `build_voucher` below still carries one line: the empty row is not saved.
    assert_eq!(s.focus(), Field::Item(1));
    s.submit(m);
    assert_eq!(s.focus(), Field::Narration);
    assert_eq!(s.draft().rows.len(), 2);
    assert!(s.draft().rows[1].item_text.is_empty() && s.draft().rows[1].item.is_none());
    assert_eq!(
        s.draft()
            .build_voucher(m, fy())
            .unwrap()
            .inventory_lines
            .len(),
        1
    );
    // Two-step save (mock design/mock-v2/index.html sales-invoice save-confirm): the first Enter on
    // the narration asks for confirmation and does not save.
    s.submit(m);
    assert!(s.take_save_request().is_none());
    // The confirming Enter (KeyCmd::ConfirmSave) calls save(), with the answer still current.
    s.save(m);
    assert!(s.take_save_request().is_some());
}

// ---- keys ------------------------------------------------------------------------------------

#[test]
fn shift_enter_goes_back_one_field() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    s.set_party_text("sharma");
    s.submit(m);
    assert_eq!(s.focus(), Field::Place);
    s.step_back();
    assert_eq!(s.focus(), Field::Party);
}

#[test]
fn enter_refuses_a_bad_field_and_stays() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    s.set_party_text("zzz");
    s.submit(m);
    assert_eq!(s.focus(), Field::Party);
    assert!(s.error_text().unwrap().contains("No ledger matches"));
}

// ---- egui ------------------------------------------------------------------------------------

fn frame(
    ctx: &egui::Context,
    screen: &mut ItemInvoiceScreen,
    app: &mut AppCtx,
    input: RawInput,
) -> ScreenAction {
    let mut action = ScreenAction::Stay;
    let out = ctx.run_ui(input, |ui| {
        // egui may run the frame twice: what the first run asked for stands.
        let said = screen.ui(ui, app);
        if matches!(action, ScreenAction::Stay) {
            action = said;
        }
    });
    out.drop_without_applying_deltas();
    action
}

fn key(key: Key, modifiers: Modifiers) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..RawInput::default()
    }
}

#[test]
fn the_screen_draws_with_and_without_a_company() {
    let b = books();
    let ctx = egui::Context::default();
    let mut s = open(&b, T_SALES);
    let mut closed = AppCtx::default();
    assert!(matches!(
        frame(&ctx, &mut s, &mut closed, RawInput::default()),
        ScreenAction::Stay
    ));
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    assert!(matches!(
        frame(&ctx, &mut s, &mut app, RawInput::default()),
        ScreenAction::Stay
    ));
}

#[test]
fn the_screen_draws_every_gst_state() {
    let b = books();
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    // not computed yet
    frame(&ctx, &mut s, &mut app, RawInput::default());
    let v = s.take_compute_request(m).unwrap();
    s.set_gst(v.clone(), GstResult::Computed(block_for_10000()));
    frame(&ctx, &mut s, &mut app, RawInput::default());
    s.set_gst(v.clone(), GstResult::Failed("boom".to_owned()));
    frame(&ctx, &mut s, &mut app, RawInput::default());
    s.set_gst(
        v,
        GstResult::Unsupported(Unsupported {
            what: "x".to_owned(),
            reason: "y".to_owned(),
        }),
    );
    frame(&ctx, &mut s, &mut app, RawInput::default());
}

#[test]
fn ctrl_a_saves_and_ctrl_enter_does_not() {
    // provenance: spec 7 and plan card U2: save is Ctrl+A (and Ctrl+S); Ctrl+Enter alters the
    // master under the cursor, so it must not save.
    let b = books();
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    let (mut s, _) = answered(&b);
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::Enter, Modifiers::COMMAND));
    assert!(s.take_save_request().is_none());
    frame(&ctx, &mut s, &mut app, key(Key::A, Modifiers::COMMAND));
    assert!(s.take_save_request().is_some());
    // Ctrl+S too.
    let (mut s, _) = answered(&b);
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::S, Modifiers::COMMAND));
    assert!(s.take_save_request().is_some());
}

#[test]
fn ctrl_a_on_an_incomplete_invoice_says_what_is_missing() {
    let b = books();
    let ctx = egui::Context::default();
    let mut s = open(&b, T_SALES);
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::A, Modifiers::COMMAND));
    assert!(s.error_text().unwrap().contains("Party is required"));
}

#[test]
fn escape_on_a_started_invoice_asks_then_y_closes_and_a_blank_one_is_left_to_the_shell() {
    let b = books();
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    // Blank: Esc is not consumed and no question is asked.
    let mut blank = open(&b, T_SALES);
    frame(&ctx, &mut blank, &mut app, RawInput::default());
    let action = frame(
        &ctx,
        &mut blank,
        &mut app,
        key(Key::Escape, Modifiers::NONE),
    );
    assert!(matches!(action, ScreenAction::Stay));
    assert!(!blank.is_confirming_discard());
    // Started: Esc asks, N keeps, Esc asks again, Y closes.
    let mut s = open(&b, T_SALES);
    s.draft_mut().narration = "x".to_owned();
    frame(&ctx, &mut s, &mut app, RawInput::default());
    let action = frame(&ctx, &mut s, &mut app, key(Key::Escape, Modifiers::NONE));
    assert!(matches!(action, ScreenAction::Stay));
    assert!(s.is_confirming_discard());
    frame(&ctx, &mut s, &mut app, key(Key::N, Modifiers::NONE));
    assert!(!s.is_confirming_discard());
    frame(&ctx, &mut s, &mut app, key(Key::Escape, Modifiers::NONE));
    let action = frame(&ctx, &mut s, &mut app, key(Key::Y, Modifiers::NONE));
    assert!(matches!(action, ScreenAction::Pop));
}

#[test]
fn recent_ledgers_and_balances_reach_the_party_list() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    s.set_recents(vec![SALES]);
    s.set_balances(BTreeMap::from([(SHARMA, SignedAmount::dr(rupees(500)))]));
    let hits = s.ledger_choices(m, "");
    // provenance: design. Recents first on an empty query; a ledger with no supplied balance
    // shows none, and one with a balance shows it.
    assert!(hits.iter().find(|h| h.id == SALES).unwrap().recent);
    let sharma = hits.iter().find(|h| h.id == SHARMA).unwrap();
    assert_eq!(sharma.balance, Some(SignedAmount::dr(rupees(500))));
    assert_eq!(hits.iter().find(|h| h.id == CGST).unwrap().balance, None);
}

#[test]
fn a_typed_amount_with_a_fraction_of_a_paisa_is_refused_not_rounded() {
    let b = books();
    // provenance: derived. 100.005 rupees is 10_000.5 paise, so no whole-paisa value is exact.
    // Rounding it would store 100.01 with no notice, and no rounding rule for a typed line amount
    // has provenance (item_invoice/mod.rs), so the line is refused and says why.
    assert!(matches!(
        amount_of(&b, "100", "100", "", "100.005", WIDGET),
        Err(InvoiceError::Line { line: 1, .. })
    ));
    // provenance: derived. 100.50 rupees = 10_050 paise, exact, so it is still accepted.
    assert_eq!(
        amount_of(&b, "100", "100", "", "100.50", WIDGET),
        Ok(Paise::new(10_050))
    );
}

#[test]
fn shift_y_does_not_discard_a_started_invoice() {
    let b = books();
    let ctx = egui::Context::default();
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    let mut s = open(&b, T_SALES);
    s.draft_mut().narration = "x".to_owned();
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::Escape, Modifiers::NONE));
    assert!(s.is_confirming_discard());
    // provenance: derived. The discard question is answered by a plain Y. Shift+Y is not that key,
    // so the question stays open and the invoice is not closed.
    let action = frame(&ctx, &mut s, &mut app, key(Key::Y, Modifiers::SHIFT));
    assert!(matches!(action, ScreenAction::Stay));
    assert!(s.is_confirming_discard());
}

// ---- s9: the mock's columns, bill references, toast, Alt+R ------------------------------------

#[test]
fn the_discount_and_typed_amount_columns_are_hidden_until_asked_for() {
    // provenance: the mock's line table has # Item HSN Qty Unit Rate GST Amount and nothing for a
    // discount or a typed amount (design/mock-v2/index.html line 1295). Alt+D shows them (ours).
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    assert!(!s.discount_columns());
    s.toggle_discount();
    assert!(s.discount_columns());
    s.toggle_discount();
    assert!(!s.discount_columns());
    // A value typed in a hidden column keeps the columns up: hiding a figure that changes the
    // amount would be a wrong number on screen.
    s.draft_mut().rows[0].discount_text = "10".to_owned();
    s.toggle_discount();
    assert!(s.discount_columns());
}

#[test]
fn enter_on_the_rate_goes_to_the_discount_only_when_its_column_shows() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    s.toggle_discount();
    s.set_party_text("sharma");
    s.submit(m);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    s.set_item_text(0, "widget");
    s.submit(m);
    s.draft_mut().rows[0].qty_text = "1".to_owned();
    s.submit(m);
    s.draft_mut().rows[0].rate_text = "100".to_owned();
    s.submit(m);
    assert_eq!(s.focus(), Field::Discount(0));
}

#[test]
fn bill_references_open_with_ctrl_i_for_a_bill_wise_party_and_read_as_typed() {
    // provenance: our own design (the mock's More details is only a toast); the types are the
    // product's four (New Ref, Agst Ref, Advance, On Account), https://help.tallysolutions.com/
    // advances-received/ and https://help.tallysolutions.com/sales-of-goods-services/ (read
    // 2026-11-25).
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    s.draft_mut().party = Some(KAVERI);
    s.toggle_more(m);
    assert_eq!(s.focus(), Field::BillKind(0));
    assert_eq!(s.draft().bills.len(), 1);
    s.draft_mut().bills[0].kind_text = "agst".to_owned();
    s.draft_mut().bills[0].name = "INV-1".to_owned();
    s.draft_mut().bills[0].amount_text = "500".to_owned();
    let bills = s.draft().party_bills(m).unwrap();
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].kind, ledgerly_model::BillRefKind::Against);
    assert_eq!(bills[0].name, "INV-1");
    assert_eq!(bills[0].amount, Some(rupees(500)));
    // Enter through the row; on the last typed amount a blank row opens.
    s.submit(m);
    assert_eq!(s.focus(), Field::BillName(0));
    s.submit(m);
    assert_eq!(s.focus(), Field::BillAmount(0));
    s.submit(m);
    assert_eq!(s.draft().bills.len(), 2);
}

#[test]
fn a_bill_type_that_is_none_of_the_four_is_refused() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    fill(&mut s, m);
    s.draft_mut().party = Some(KAVERI);
    s.toggle_more(m);
    s.draft_mut().bills[0].kind_text = "zzz".to_owned();
    assert!(matches!(
        s.draft().party_bills(m),
        Err(InvoiceError::Bill { line: 1, .. })
    ));
    s.submit(m);
    assert_eq!(s.focus(), Field::BillKind(0));
}

#[test]
fn a_save_leaves_the_notice_to_the_shell() {
    // Since s30 every voucher type gives the shell's one notice (UX review F-08), with the number,
    // the party and the total this test used to read from the invoice's own toast:
    // `s30_saved_notice::a_sale_saves_with_the_notice_the_mock_shows` reads them there.
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    s.save(m);
    let _ = s.take_save_request().unwrap();
    s.confirm_saved();
    assert_eq!(s.info_text(), Some("Saved."));
}

#[test]
fn alt_r_recalls_the_narration_of_the_partys_last_voucher() {
    // provenance: the mock's Narration caption "Alt+R recalls the last one for this party"
    // (design/mock-v2/index.html line 1297).
    let mut b = books();
    let (_, mut earlier) = answered(&b);
    earlier.id = ledgerly_core::VoucherId(9);
    earlier.number = Some("SI/0001".to_owned().into());
    earlier.narration = "Against PO 77".to_owned().into();
    b.vouchers.insert(earlier.id, earlier);
    let m = b.masters.clone();
    let mut s = open(&b, T_SALES);
    fill(&mut s, &m);
    assert_eq!(s.focus(), Field::Item(1));
    s.submit(&m);
    assert_eq!(s.focus(), Field::Narration);
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    let ctx = egui::Context::default();
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, key(Key::R, Modifiers::ALT));
    assert_eq!(s.draft().narration, "Against PO 77");
}

#[test]
fn no_type_ahead_list_hangs_over_the_narration_after_the_lines_end() {
    // The ghost list over Narration: with the keyboard on the narration no list is drawn.
    let b = books();
    let m = b.masters.clone();
    let mut s = open(&b, T_SALES);
    fill(&mut s, &m);
    s.submit(&m);
    assert_eq!(s.focus(), Field::Narration);
    let mut app = AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut s, &mut app, RawInput::default());
    }
    assert!(s.picker_rect().is_none());
}

#[test]
fn a_save_carries_the_party_and_place_and_opens_no_party_list() {
    // provenance: the mock's saved state `{party:'sgt', date, lines:[]}` (design/mock-v2/index.html
    // line 1269): the next invoice keeps the buyer and the date, with no lines, and the keyboard
    // stays on the party field, which holds a party, so no type-ahead list opens over the form.
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    s.draft_mut().place_text = "27".to_owned();
    s.save(m);
    let _ = s.take_save_request().unwrap();
    s.confirm_saved();
    assert_eq!(s.draft().party, Some(SHARMA));
    assert_eq!(s.draft().party_text, "Sharma Traders");
    assert_eq!(s.draft().place_text, "27");
    assert!(s.draft().rows.iter().all(|r| r.item.is_none()));
    assert_eq!(s.focus(), Field::Party);
    assert_eq!(s.pick_labels(m), Vec::<String>::new());
}

#[test]
fn a_credit_or_debit_note_does_not_keep_an_empty_last_row() {
    // provenance: derived from design/mock-v2/index.html `credit.default` and `debit.default`
    // (line 2077): the note's states draw exactly the lines of the note (one line), with no empty
    // row after them, unlike the sales invoice and purchase bill.
    use ledgerly_app::screens::item_invoice::InvoiceKind;
    for kind in [InvoiceKind::CreditNote, InvoiceKind::DebitNote] {
        let b = books();
        let m = &b.masters;
        let mut s = open(&b, T_SALES);
        fill(&mut s, m);
        s.draft_mut().kind = kind;
        assert_eq!(s.focus(), Field::Item(1));
        s.submit(m);
        assert_eq!(s.focus(), Field::Narration);
        assert_eq!(s.draft().rows.len(), 1, "{kind:?}");
    }
}

// ---- godown allocation (round s25) -----------------------------------------------------------

/// The test books with a second godown, "Store Room", next to Main Location.
fn two_godowns() -> Books {
    let mut b = books();
    for (id, name) in [(1, "Main Location"), (2, "Store Room")] {
        b.masters.godowns.insert(
            GodownId(id),
            Godown {
                id: GodownId(id),
                name: name.to_owned(),
                parent: None,
                tally: None,
                gst_place: None,
            },
        );
    }
    b
}

/// Party, place and ledger of the filled sale, then the item: the panel opens on the item.
fn head_and_item(s: &mut ItemInvoiceScreen, m: &Masters) {
    s.set_party_text("sharma");
    s.submit(m);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, "widget");
    s.submit(m);
}

#[test]
fn a_line_is_split_across_two_godowns_in_stock_item_allocations() {
    let b = two_godowns();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_item(&mut s, m);
    let panel = s.allocating().expect("the allocations open on the item");
    assert_eq!(
        (panel.line, panel.row, panel.column),
        (0, 0, AllocColumn::Godown)
    );
    // Godown "store" picks Store Room; then its quantity.
    s.draft_mut().rows[0].allocations[0].godown_text = "store".to_owned();
    s.submit(m);
    assert_eq!(s.allocating().unwrap().column, AllocColumn::Qty);
    assert_eq!(s.draft().rows[0].allocations[0].godown, Some(GodownId(2)));
    s.draft_mut().rows[0].allocations[0].qty_text = "60".to_owned();
    s.submit(m);
    assert_eq!(s.allocating().unwrap().row, 1);
    s.draft_mut().rows[0].allocations[1].godown_text = "main".to_owned();
    s.submit(m);
    s.draft_mut().rows[0].allocations[1].qty_text = "40".to_owned();
    s.submit(m);
    // Enter on the blank third godown is End of List: the line takes the total and the keyboard
    // goes on to the rate.
    s.submit(m);
    assert!(s.allocating().is_none());
    assert_eq!(s.focus(), Field::Rate(0));
    // provenance: derived, 60 + 40 = 100.
    assert_eq!(s.draft().rows[0].qty_text, "100");
    s.draft_mut().rows[0].rate_text = "100".to_owned();
    let voucher = s.draft().build_voucher(m, fy()).unwrap();
    let line = &voucher.inventory_lines[0];
    // provenance: derived. 100 x 100.00 = 10,000.00 for the line; Store Room 60 x 100.00 =
    // 6,000.00 and Main Location 40 x 100.00 = 4,000.00, which add up to the line.
    assert_eq!(line.amount, rupees(10_000));
    assert_eq!(
        line.godowns,
        vec![
            GodownAllocation {
                godown: GodownId(2),
                batch: None,
                qty: ledgerly_core::Qty(Decimal::from(60)),
                amount: rupees(6_000),
            },
            GodownAllocation {
                godown: GodownId(1),
                batch: None,
                qty: ledgerly_core::Qty(Decimal::from(40)),
                amount: rupees(4_000),
            },
        ]
    );
}

#[test]
fn allocations_that_do_not_fit_the_line_are_refused() {
    let b = two_godowns();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_item(&mut s, m);
    let row = &mut s.draft_mut().rows[0];
    row.allocations = vec![
        AllocRow {
            godown: Some(GodownId(2)),
            godown_text: "Store Room".to_owned(),
            qty_text: "60".to_owned(),
            ..AllocRow::default()
        },
        AllocRow {
            godown: Some(GodownId(1)),
            godown_text: "Main Location".to_owned(),
            qty_text: "40".to_owned(),
            ..AllocRow::default()
        },
    ];
    row.qty_text = "90".to_owned();
    row.rate_text = "100".to_owned();
    match s.draft().build_voucher(m, fy()) {
        Err(InvoiceError::Line { line: 1, reason }) => assert_eq!(
            reason,
            "the godown quantities add up to 100 but the line quantity is 90"
        ),
        other => panic!("expected a refusal, got {other:?}"),
    }
    // A typed line amount is not split across godowns: no source gives the rule.
    let row = &mut s.draft_mut().rows[0];
    row.qty_text = "100".to_owned();
    row.amount_text = "9500".to_owned();
    match s.draft().build_voucher(m, fy()) {
        Err(InvoiceError::Line { line: 1, reason }) => {
            assert!(
                reason.starts_with("a typed line amount cannot be split"),
                "{reason}"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

// ---- batch allocation (round s25) ------------------------------------------------------------
//
// The product's batch help (https://help.tallysolutions.com/batches-setup/ and
// https://help.tallysolutions.com/batches/, read 2026-11-29): an item set to "Maintain in batches"
// asks, on each invoice line, for its batch: "Select an active Batch or create a New Number",
// with the Mfg Dt. and Expiry Date when the item tracks them, and the quantity.

/// The test books with one godown, Main Location, and Syrup tracking mfg and expiry dates, with
/// one batch SY-01 (mfg 1-10-2026, expiry 30-9-2027).
fn syrup_books() -> Books {
    let mut b = books();
    b.masters.godowns.insert(
        GodownId(1),
        Godown {
            id: GodownId(1),
            name: "Main Location".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        },
    );
    let syrup = b.masters.stock_items.get_mut(&BATCHED).unwrap();
    syrup.track_mfg_date = true;
    syrup.use_expiry_dates = true;
    b.masters.batches.insert(
        BatchId(1),
        Batch {
            id: BatchId(1),
            item: BATCHED,
            name: "SY-01".to_owned(),
            mfg: Some(date!(2026 - 10 - 01)),
            expiry: Some(date!(2027 - 09 - 30)),
        },
    );
    b
}

/// Party, place and ledger of the sale, then the item `item`.
fn head_and(s: &mut ItemInvoiceScreen, m: &Masters, item: &str) {
    s.set_party_text("sharma");
    s.submit(m);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, item);
    s.submit(m);
}

#[test]
fn a_batched_line_takes_an_existing_batch_and_a_new_number() {
    let b = syrup_books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and(&mut s, m, "syrup");
    let panel = s
        .allocating()
        .expect("the allocations open on a batched item");
    // One godown: no godown column; the batch, its two dates and the quantity.
    assert_eq!(
        (panel.row, panel.column),
        (0, AllocColumn::Batch),
        "the panel starts on the batch"
    );
    let syrup = &m.stock_items[&BATCHED];
    assert_eq!(
        ledgerly_app::screens::item_invoice::alloc_columns(m, syrup),
        vec![
            AllocColumn::Batch,
            AllocColumn::Mfg,
            AllocColumn::Expiry,
            AllocColumn::Qty
        ]
    );
    // The list offers the item's batches, then New Number.
    assert_eq!(
        ledgerly_app::screens::item_invoice::search_batches(m, syrup, "sy"),
        vec![
            BatchHit::Existing(BatchId(1), "SY-01".to_owned()),
            BatchHit::NewNumber
        ]
    );
    // An existing batch: its dates are its own, so the keyboard goes straight to the quantity.
    s.draft_mut().rows[0].allocations[0].batch_text = "sy".to_owned();
    s.submit(m);
    assert_eq!(s.draft().rows[0].allocations[0].batch, Some(BatchId(1)));
    assert_eq!(s.allocating().unwrap().column, AllocColumn::Qty);
    s.draft_mut().rows[0].allocations[0].qty_text = "30".to_owned();
    s.submit(m);
    // A new number: typed, then New Number (the only entry, as nothing matches); then its dates.
    let panel = s.allocating().unwrap();
    assert_eq!((panel.row, panel.column), (1, AllocColumn::Batch));
    s.draft_mut().rows[0].allocations[1].batch_text = "SY-02".to_owned();
    s.submit(m);
    assert_eq!(s.draft().rows[0].allocations[1].batch, None);
    assert_eq!(s.allocating().unwrap().column, AllocColumn::Mfg);
    s.draft_mut().rows[0].allocations[1].mfg_text = "01-11-2026".to_owned();
    s.submit(m);
    assert_eq!(s.allocating().unwrap().column, AllocColumn::Expiry);
    s.draft_mut().rows[0].allocations[1].expiry_text = "31-10-2027".to_owned();
    s.submit(m);
    assert_eq!(s.allocating().unwrap().column, AllocColumn::Qty);
    s.draft_mut().rows[0].allocations[1].qty_text = "20".to_owned();
    s.submit(m);
    // End of List on the blank third row.
    s.submit(m);
    assert!(s.allocating().is_none());
    assert_eq!(s.focus(), Field::Rate(0));
    // provenance: derived, 30 + 20 = 50.
    assert_eq!(s.draft().rows[0].qty_text, "50");
    s.draft_mut().rows[0].rate_text = "100".to_owned();
    syrup_voucher_is_split_by_batch(&s, m);
}

/// The voucher and the new batch of the syrup line of [`a_batched_line_takes_an_existing_batch_and_a_new_number`].
fn syrup_voucher_is_split_by_batch(s: &ItemInvoiceScreen, m: &Masters) {
    // The new batch the save creates first: the next id after SY-01, with the typed dates.
    assert_eq!(
        s.draft().planned_batches(m).unwrap(),
        vec![Batch {
            id: BatchId(2),
            item: BATCHED,
            name: "SY-02".to_owned(),
            mfg: Some(date!(2026 - 11 - 01)),
            expiry: Some(date!(2027 - 10 - 31)),
        }]
    );
    let voucher = s.draft().build_voucher(m, fy()).unwrap();
    // provenance: derived. 50 x 100.00 = 5,000.00 for the line; SY-01 30 x 100.00 = 3,000.00 and
    // SY-02 20 x 100.00 = 2,000.00, both in the only godown.
    assert_eq!(voucher.inventory_lines[0].amount, rupees(5_000));
    assert_eq!(
        voucher.inventory_lines[0].godowns,
        vec![
            GodownAllocation {
                godown: GodownId(1),
                batch: Some(BatchId(1)),
                qty: ledgerly_core::Qty(Decimal::from(30)),
                amount: rupees(3_000),
            },
            GodownAllocation {
                godown: GodownId(1),
                batch: Some(BatchId(2)),
                qty: ledgerly_core::Qty(Decimal::from(20)),
                amount: rupees(2_000),
            },
        ]
    );
}

#[test]
fn a_new_batch_needs_sensible_dates() {
    let b = syrup_books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and(&mut s, m, "syrup");
    // Enter in an empty batch box (on a row that is not blank: an empty row ends the list) takes
    // the highlighted entry of the list, the item's first batch; the keyboard goes to the
    // quantity.
    s.draft_mut().rows[0].allocations[0].qty_text = "5".to_owned();
    s.submit(m);
    assert_eq!(s.draft().rows[0].allocations[0].batch, Some(BatchId(1)));
    assert_eq!(s.allocating().unwrap().column, AllocColumn::Qty);
    // An expiry before the manufacturing date is refused when the invoice is built.
    let row = &mut s.draft_mut().rows[0];
    row.allocations = vec![AllocRow {
        batch_text: "SY-03".to_owned(),
        mfg_text: "01-11-2026".to_owned(),
        expiry_text: "01-10-2026".to_owned(),
        qty_text: "5".to_owned(),
        ..AllocRow::default()
    }];
    row.qty_text = "5".to_owned();
    row.rate_text = "100".to_owned();
    match s.draft().build_voucher(m, fy()) {
        Err(InvoiceError::Line { line: 1, reason }) => assert_eq!(
            reason,
            "batch SY-03: the expiry date is before the manufacturing date"
        ),
        other => panic!("expected a refusal, got {other:?}"),
    }
    // A date that is not DD-MM-YYYY is refused too.
    s.draft_mut().rows[0].allocations[0].expiry_text = "next year".to_owned();
    assert!(matches!(
        s.draft().build_voucher(m, fy()),
        Err(InvoiceError::Line { line: 1, .. })
    ));
}

// ---- round s29: one Esc ladder on an invoice (UX review F-07, repros A and B) -----------------
// provenance: derived from design/mock-v2/DESIGN.md section 4 ("the first Esc leaves the field")
// and the review's recommendation: close an open list, then leave the line, and ask "discard?"
// only for an invoice changed since it opened or was last saved.

fn app_with(b: &Books) -> AppCtx {
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(b.clone()),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    }
}

#[test]
fn esc_on_an_empty_second_line_leaves_the_line_for_the_narration() {
    // Repro A: one line filled, the keyboard on the empty line 2 with its item list open.
    let b = books();
    let ctx = egui::Context::default();
    let mut app = app_with(&b);
    let (mut s, _) = answered(&b);
    assert_eq!(s.focus(), Field::Item(1));
    frame(&ctx, &mut s, &mut app, RawInput::default());
    frame(&ctx, &mut s, &mut app, RawInput::default());
    let action = frame(&ctx, &mut s, &mut app, key(Key::Escape, Modifiers::NONE));
    assert!(matches!(action, ScreenAction::Stay));
    assert!(
        !s.is_confirming_discard(),
        "Esc on an empty line asked to discard"
    );
    assert_eq!(s.focus(), Field::Narration);
    frame(&ctx, &mut s, &mut app, RawInput::default());
    assert_eq!(s.picker_rect(), None, "the item list stayed on screen");
}

#[test]
fn esc_on_the_fresh_invoice_after_a_save_closes_without_asking() {
    // Repro B: Ctrl+A saves; the next invoice keeps the party and the place of supply (the
    // mock's saved state), and Esc on it closes with no "discard?".
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    s.save(m);
    let _ = s.take_save_request().unwrap();
    s.confirm_saved();
    assert!(s.draft().party.is_some(), "the party carries over");
    assert!(s.request_leave(), "the untouched invoice asked to discard");
    assert!(!s.is_confirming_discard());
    // A change after the save is worth asking about again.
    s.draft_mut().narration = "x".to_owned();
    assert!(!s.request_leave());
    assert!(s.is_confirming_discard());
}

// ---- round s29: no error outline on the field the user is about to fill (UX review F-11) -----
// provenance: derived from the review's recommendation: "show validation on blur, on Enter, or on
// save, never on focus". The outline colour is the theme's `bad` token (`input.invalid`,
// voucher_sheet.rs).

/// How many rectangles one frame outlines in the theme's error colour.
fn error_outlines(ctx: &egui::Context, s: &mut ItemInvoiceScreen, app: &mut AppCtx) -> usize {
    fn walk(shape: &egui::Shape, bad: egui::Color32, n: &mut usize) {
        match shape {
            egui::Shape::Rect(r) if r.stroke.color == bad && r.stroke.width > 0.0 => *n += 1,
            egui::Shape::Vec(v) => v.iter().for_each(|x| walk(x, bad, n)),
            egui::Shape::Rect(_)
            | egui::Shape::Text(_)
            | egui::Shape::Noop
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::LineSegment { .. }
            | egui::Shape::Path(_)
            | egui::Shape::Band(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_) => {}
        }
    }
    let bad = ledgerly_app::theme::tokens(ledgerly_app::theme::ThemeKind::Light).bad;
    let out = ctx.run_ui(RawInput::default(), |ui| {
        let _ = s.ui(ui, app);
    });
    let mut n = 0;
    for c in &out.shapes {
        walk(&c.shape, bad, &mut n);
    }
    out.drop_without_applying_deltas();
    n
}

#[test]
fn the_empty_qty_is_not_outlined_while_the_keyboard_is_on_its_line() {
    let b = books();
    let m = &b.masters;
    let ctx = egui::Context::default();
    ledgerly_app::theme::apply(&ctx, ledgerly_app::theme::ThemeKind::Light);
    let mut app = app_with(&b);
    let mut s = open(&b, T_SALES);
    s.set_party_text("sharma");
    s.submit(m);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    s.set_item_text(0, "widget");
    s.submit(m);
    assert_eq!(s.focus(), Field::Qty(0));
    error_outlines(&ctx, &mut s, &mut app);
    assert_eq!(
        error_outlines(&ctx, &mut s, &mut app),
        0,
        "the Qty the keyboard just reached is outlined as an error"
    );
}

#[test]
fn the_key_bar_asks_confirm_save_with_yes_and_no() {
    // provenance: derived from design/mock-v2/index.html, `SCREENS['sales-invoice'].keys`: in
    // `save-confirm` the key bar reads "Confirm save", then Enter "Yes" and Esc "No".
    let b = books();
    let m = &b.masters;
    let (mut s, _) = answered(&b);
    s.submit(m);
    assert_eq!(s.focus(), Field::Narration);
    s.submit(m);
    assert!(s.take_save_request().is_none(), "the first Enter only asks");
    let tr = ledgerly_app::i18n::Tr::default();
    assert_eq!(s.key_bar_name(&tr), "Confirm save");
    let keys: Vec<(String, String)> = s
        .keys(&tr)
        .into_iter()
        .map(|k| (k.keys.clone(), k.label.clone()))
        .collect();
    assert_eq!(
        keys,
        vec![
            ("Enter".to_owned(), "Yes".to_owned()),
            ("Esc".to_owned(), "No".to_owned())
        ]
    );
}

// ---- round s47: cost centres of an item line ------------------------------------------------
// Source: help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/
// (read 2026-12-07): in an item invoice the sales ledger with cost centres applicable takes Cost
// Centre Allocations for the item's value. Mock `sales-invoice.cost-centres`.

const PUNE: ledgerly_core::CostCentreId = ledgerly_core::CostCentreId(31);
const NASHIK: ledgerly_core::CostCentreId = ledgerly_core::CostCentreId(32);
const PRIMARY: ledgerly_core::CostCategoryId = ledgerly_core::CostCategoryId(1);

/// The test books with the sales ledger taking cost centres, in Primary Cost Category with Pune
/// and Nashik.
fn with_cost_centres() -> Books {
    let mut b = books();
    b.masters
        .ledgers
        .get_mut(&SALES)
        .unwrap()
        .cost_centres_applicable = true;
    b.masters.cost_categories.insert(
        PRIMARY,
        ledgerly_model::CostCategory {
            id: PRIMARY,
            name: "Primary Cost Category".to_owned(),
        },
    );
    for (id, name) in [(PUNE, "Pune"), (NASHIK, "Nashik")] {
        b.masters.cost_centres.insert(
            id,
            ledgerly_model::CostCentre {
                id,
                name: name.to_owned(),
                category: PRIMARY,
                parent: None,
            },
        );
    }
    b
}

/// The head of the filled sale, then 10 of the item at 100.00, with Enter up to the rate.
fn head_and_line(s: &mut ItemInvoiceScreen, m: &Masters) {
    s.set_party_text("sharma");
    s.submit(m);
    s.draft_mut().place_text = "27".to_owned();
    s.submit(m);
    s.set_account_text("sales");
    s.submit(m);
    s.submit(m);
    assert_eq!(s.focus(), Field::Item(0));
    s.set_item_text(0, "widget");
    s.submit(m);
    assert_eq!(s.focus(), Field::Qty(0));
    s.draft_mut().rows[0].qty_text = "10".to_owned();
    s.submit(m);
    assert_eq!(s.focus(), Field::Rate(0));
    s.draft_mut().rows[0].rate_text = "100".to_owned();
}

#[test]
fn enter_at_the_end_of_a_line_opens_its_cost_centres_and_the_parts_go_with_the_line() {
    let b = with_cost_centres();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    let panel = s
        .cost_panel()
        .expect("the cost centres open at the end of the line");
    assert_eq!(
        (panel.line, panel.at),
        (0, ledgerly_app::screens::item_invoice::CostBox::Centre(0))
    );
    s.set_cost_centre_text(0, "pune");
    s.submit(m);
    // provenance: derived. The line is 10 x 100.00 = 1,000.00; with no part yet, the first part
    // is offered the whole line.
    assert_eq!(s.draft().rows[0].cost[0].amount_text, "1000.00");
    s.set_cost_amount_text(0, "600");
    s.submit(m);
    s.set_cost_centre_text(1, "nashik");
    s.submit(m);
    // provenance: derived, 1,000.00 - 600.00 = 400.00 left for the second part.
    assert_eq!(s.draft().rows[0].cost[1].amount_text, "400.00");
    s.submit(m);
    // Enter on the empty third centre accepts: the popup closes and the next line is typed.
    s.submit(m);
    assert!(s.cost_panel().is_none());
    assert_eq!(s.focus(), Field::Item(1));
    let voucher = s.draft().build_voucher(m, fy()).unwrap();
    assert_eq!(
        voucher.inventory_lines[0].refs.cost.to_vec(),
        vec![
            ledgerly_model::CostAllocation {
                category: PRIMARY,
                centre: PUNE,
                amount: rupees(600),
            },
            ledgerly_model::CostAllocation {
                category: PRIMARY,
                centre: NASHIK,
                amount: rupees(400),
            },
        ]
    );
}

#[test]
fn the_cost_centres_take_at_least_one_part_and_known_names() {
    let b = with_cost_centres();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    // Enter on the empty first centre: the line must go to at least one centre.
    s.submit(m);
    assert!(s.cost_panel().is_some());
    assert!(
        s.error_text()
            .unwrap_or_default()
            .contains("at least one cost centre"),
        "{:?}",
        s.error_text()
    );
    s.set_cost_centre_text(0, "mumbai");
    s.submit(m);
    assert!(
        s.error_text()
            .unwrap_or_default()
            .contains("No cost centre 'mumbai'"),
        "{:?}",
        s.error_text()
    );
    // The name is cleared and Esc goes back to the line; the line was not given its centres, so
    // it is not built.
    s.set_cost_centre_text(0, "");
    s.close_cost();
    assert!(s.cost_panel().is_none());
    let err = s.draft().build_voucher(m, fy()).unwrap_err();
    assert!(err.to_string().contains("cost centres"), "{err}");
}

#[test]
fn a_ledger_without_cost_centres_goes_on_to_the_next_line() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    assert!(s.cost_panel().is_none());
    assert_eq!(s.focus(), Field::Item(1));
}

// ---- round s49: the Cost category box of an item line's cost centres --------------------------
// The allocation selects the Cost Category, then its centres and the amount of each
// (help.tallysolutions.com/allocate-payments-to-cost-centre/, "Record Transactions Using Cost
// Category for Parallel Allocation", read 2026-12-06), as the voucher entry screen's popup does
// since round s34. Mock `sales-invoice.cost-category-pick`.

const PROJECTS: ledgerly_core::CostCategoryId = ledgerly_core::CostCategoryId(2);
const OZAR: ledgerly_core::CostCentreId = ledgerly_core::CostCentreId(33);

/// [`with_cost_centres`] with a second category, Projects, and its centre Ozar pump house.
fn with_two_cost_categories() -> Books {
    let mut b = with_cost_centres();
    b.masters.cost_categories.insert(
        PROJECTS,
        ledgerly_model::CostCategory {
            id: PROJECTS,
            name: "Projects".to_owned(),
        },
    );
    b.masters.cost_centres.insert(
        OZAR,
        ledgerly_model::CostCentre {
            id: OZAR,
            name: "Ozar pump house".to_owned(),
            category: PROJECTS,
            parent: None,
        },
    );
    b
}

#[test]
fn with_two_categories_the_item_line_s_cost_centres_open_on_the_cost_category_box() {
    use ledgerly_app::screens::item_invoice::CostBox;
    let b = with_two_cost_categories();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    let panel = s.cost_panel().expect("the cost centres open");
    assert_eq!(panel.at, CostBox::Category(0));
    s.set_cost_category_text("proj");
    assert_eq!(s.cost_category_labels(m), vec!["Projects".to_owned()]);
    s.submit(m);
    assert_eq!(s.cost_panel().unwrap().at, CostBox::Centre(0));
    s.set_cost_centre_text(0, "ozar pump house");
    s.submit(m);
    // provenance: derived. The line is 10 x 100.00 = 1,000.00, all offered to the first part.
    assert_eq!(s.draft().rows[0].cost[0].amount_text, "1000.00");
    s.submit(m);
    s.submit(m);
    assert!(s.cost_panel().is_none());
    let voucher = s.draft().build_voucher(m, fy()).unwrap();
    assert_eq!(
        voucher.inventory_lines[0].refs.cost.to_vec(),
        vec![ledgerly_model::CostAllocation {
            category: PROJECTS,
            centre: OZAR,
            amount: rupees(1000),
        }]
    );
}

#[test]
fn a_centre_of_another_category_is_not_taken_in_the_category_chosen() {
    let b = with_two_cost_categories();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    s.set_cost_category_text("proj");
    s.submit(m);
    s.set_cost_centre_text(0, "pune");
    s.submit(m);
    assert!(
        s.error_text()
            .unwrap_or_default()
            .contains("No cost centre 'pune' in Projects"),
        "{:?}",
        s.error_text()
    );
}

#[test]
fn an_item_line_is_allocated_in_parallel_and_shift_enter_goes_back_to_the_category() {
    use ledgerly_app::screens::item_invoice::CostBox;
    let b = with_two_cost_categories();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    // Untouched, the box keeps the company's first category.
    s.submit(m);
    s.set_cost_centre_text(0, "pune");
    s.submit(m);
    s.submit(m);
    // The second part's centre; Shift+Enter goes back to the Cost category box for it.
    assert_eq!(s.cost_panel().unwrap().at, CostBox::Centre(1));
    s.cost_back(m);
    assert_eq!(s.cost_panel().unwrap().at, CostBox::Category(1));
    s.set_cost_category_text("Projects");
    s.submit(m);
    s.set_cost_centre_text(1, "Ozar pump house");
    s.submit(m);
    // provenance: derived. Projects has no part yet, so its first part is offered the whole line,
    // 1,000.00 (each category's parts add up to the line).
    assert_eq!(s.draft().rows[0].cost[1].amount_text, "1000.00");
    s.submit(m);
    s.submit(m);
    assert!(s.cost_panel().is_none());
    let voucher = s.draft().build_voucher(m, fy()).unwrap();
    assert_eq!(
        voucher.inventory_lines[0].refs.cost.to_vec(),
        vec![
            ledgerly_model::CostAllocation {
                category: PRIMARY,
                centre: PUNE,
                amount: rupees(1000),
            },
            ledgerly_model::CostAllocation {
                category: PROJECTS,
                centre: OZAR,
                amount: rupees(1000),
            },
        ]
    );
}

#[test]
fn a_saved_item_line_in_two_categories_opens_for_alteration_with_each_part_s_category() {
    let b = with_two_cost_categories();
    let m = &b.masters;
    let mut s = open(&b, T_SALES);
    head_and_line(&mut s, m);
    s.submit(m);
    s.set_cost_category_text("proj");
    s.submit(m);
    s.set_cost_centre_text(0, "ozar pump house");
    s.submit(m);
    s.submit(m);
    s.submit(m);
    let mut saved = s.draft().build_voucher(m, fy()).unwrap();
    saved.id = ledgerly_core::VoucherId(900);
    // The postings the engine makes for it stand in here (no tax in this test): the party Dr
    // 1,000.00, Sales Cr 1,000.00 with the line's part (provenance: derived, 10 x 100.00).
    let mut sales = line(SALES, SignedAmount::cr(rupees(1000)));
    sales.cost = saved.inventory_lines[0].refs.cost.clone();
    saved.ledger_lines = vec![line(SHARMA, SignedAmount::dr(rupees(1000))), sales].into();
    let mut books = b.clone();
    books.vouchers.insert(saved.id, saved.clone());
    let altered = match ItemInvoiceScreen::alter(&books, saved.id, fy()).unwrap() {
        Outcome::Value(screen) => screen,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let built = altered.draft().build_voucher(&books.masters, fy()).unwrap();
    assert_eq!(
        built.inventory_lines[0].refs.cost.to_vec(),
        saved.inventory_lines[0].refs.cost.to_vec()
    );
}
