//! Card G6 tests: supply classification (IGST Act 2017 s.2(5), s.16; CGST Act 2017 s.9, s.11,
//! s.147).
//!
//! Every expected value is `derived`: the statutory rule is written next to it. The supply option
//! (`gst_supply_option` in `Voucher::extra`) is our own convention for the s.16(3) choice, which
//! the model has no field for; the tests check that the choice is never defaulted.
//! Nothing here is copied from the engine's output. Cases whose law is not confirmed
//! (services to overseas recipients) expect `Unsupported`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fs;
use std::path::PathBuf;

use ledgerly_core::{
    Date, Decimal, GroupId, Hsn, LedgerId, Outcome, Paise, Qty, Rate, SignedAmount, StateCode,
    StockItemId, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_gst::GstError;
use ledgerly_gst::classify::{
    EXPORT_SERVICE_PLACE_KEY, SUPPLY_OPTION_KEY, SupplyKind, classify_line,
};
use ledgerly_gst::pack::{RuleSet, load_pack};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, GstClassification, GstHistory,
    InventoryLine, Ledger, LedgerLine, Masters, NatureOfTransaction, NumberingConfig,
    NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, StockItem, TaxDetails,
    TaxLedgerKind, Taxability, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode,
    VoucherStatus, VoucherType,
};
use time::macros::date;

const ITEM: StockItemId = StockItemId(1);
const SALES_LEDGER: LedgerId = LedgerId(10);
const PARTY: LedgerId = LedgerId(11);
const SEZ_PARTY: LedgerId = LedgerId(13);
const OVERSEAS_PARTY: LedgerId = LedgerId(14);
const UIN_PARTY: LedgerId = LedgerId(15);
const COMPOSITION_PARTY: LedgerId = LedgerId(16);
const IGST_LEDGER: LedgerId = LedgerId(17);
const NON_GST_LEDGER: LedgerId = LedgerId(18);
const UNCLASSIFIED_LEDGER: LedgerId = LedgerId(19);
const SERVICE_LEDGER: LedgerId = LedgerId(20);
const BANK: LedgerId = LedgerId(21);
const NO_DETAILS_PARTY: LedgerId = LedgerId(22);

fn rules_on(d: Date) -> RuleSet {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("packs")
        .join("rates-slabs.toml");
    let pack = load_pack(&fs::read_to_string(path).unwrap()).unwrap();
    match pack.for_time_of_supply(d) {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("no rules on {d}: {u:?}"),
    }
}

fn history(from: Date, taxability: Taxability, percent: Option<i64>) -> GstHistory {
    GstHistory {
        effective_from: from,
        taxability,
        rate_percent: percent.map(|p| Rate(Decimal::new(p, 0))),
    }
}

fn item_with(gst_history: Vec<GstHistory>, hsn: Option<&str>) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: ITEM,
        name: "Widget".to_owned(),
        aliases: vec![],
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: hsn.map(|h| Hsn::parse(h).unwrap()),
        gst_history,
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
    }
}

fn ledger(
    id: LedgerId,
    registration: Option<RegistrationType>,
    tax: Option<TaxDetails>,
    gst: Option<GstClassification>,
) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Ledger {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: registration.map(|registration| PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: None,
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        bank: None,
        tax,
        gst,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn class(taxability: Taxability, percent: Option<i64>, hsn: Option<&str>) -> GstClassification {
    GstClassification {
        hsn: hsn.map(|h| Hsn::parse(h).unwrap()),
        taxability,
        rate_percent: percent.map(|p| Rate(Decimal::new(p, 0))),
        nature: None,
        reverse_charge: false,
    }
}

/// The numbering every test voucher type uses.
fn automatic_numbering() -> NumberingConfig {
    NumberingConfig {
        method: NumberingMethod::Automatic,
        prevent_renumbering: true,
        prefix: String::new(),
        suffix: String::new(),
        width: 0,
        restart: RestartPeriod::Yearly,
        series: vec![],
        start: 1,
        prefill_zero: true,
    }
}

fn masters(base: BaseVoucherKind, gst_history: Vec<GstHistory>, hsn: Option<&str>) -> Masters {
    let mut m = Masters::default();
    m.voucher_types.insert(
        VoucherTypeId(1),
        VoucherType {
            id: VoucherTypeId(1),
            name: "Type".to_owned(),
            base,
            abbreviation: "Ty".to_owned(),
            numbering: automatic_numbering(),
            active: true,
            tally: None,
            print_after_save: false,
            renumber: ledgerly_model::Renumbering::Retain,
        },
    );
    m.units.insert(
        UnitId(1),
        Unit {
            id: UnitId(1),
            symbol: "pcs".to_owned(),
            formal_name: "Pieces".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: None,
            tally: None,
        },
    );
    m.stock_items.insert(ITEM, item_with(gst_history, hsn));
    let ledgers = [
        ledger(
            SALES_LEDGER,
            None,
            None,
            Some(class(Taxability::Taxable, Some(18), Some("8501"))),
        ),
        ledger(
            SERVICE_LEDGER,
            None,
            None,
            Some(class(Taxability::Taxable, Some(18), Some("9983"))),
        ),
        ledger(
            NON_GST_LEDGER,
            None,
            None,
            Some(class(Taxability::NonGst, None, None)),
        ),
        ledger(UNCLASSIFIED_LEDGER, None, None, None),
        ledger(PARTY, Some(RegistrationType::Regular), None, None),
        ledger(SEZ_PARTY, Some(RegistrationType::Sez), None, None),
        ledger(OVERSEAS_PARTY, Some(RegistrationType::Overseas), None, None),
        ledger(UIN_PARTY, Some(RegistrationType::Uin), None, None),
        ledger(
            COMPOSITION_PARTY,
            Some(RegistrationType::Composition),
            None,
            None,
        ),
        ledger(NO_DETAILS_PARTY, None, None, None),
        ledger(BANK, None, None, None),
        ledger(
            IGST_LEDGER,
            None,
            Some(TaxDetails {
                kind: TaxLedgerKind::Igst,
                rate_percent: None,
            }),
            None,
        ),
    ];
    for l in ledgers {
        m.ledgers.insert(l.id, l);
    }
    m
}

fn taxable18() -> Vec<GstHistory> {
    vec![history(
        date!(2025 - 09 - 22),
        Taxability::Taxable,
        Some(18),
    )]
}

fn base_voucher(mode: VoucherMode, party: LedgerId) -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(1),
        number: Some("1".to_owned().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 01 - 15),
        status: VoucherStatus::Regular,
        mode,
        party: Some(party),
        place_of_supply: None,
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

fn inv_line() -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::new(1_000_000, 2)),
        discount_percent: None,
        amount: Paise::new(1_000_000),
        ledger: Some(SALES_LEDGER),
        godowns: vec![],
    }
}

fn item_voucher(party: LedgerId) -> Voucher {
    Voucher {
        inventory_lines: vec![inv_line()].into(),
        ..base_voucher(VoucherMode::ItemInvoice, party)
    }
}

fn with_option(mut v: Voucher, option: &str) -> Voucher {
    v.rare
        .extra
        .insert(SUPPLY_OPTION_KEY.to_owned(), option.to_owned());
    v
}

fn ledger_line(ledger: LedgerId, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount::cr(Paise::new(paise)),
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

fn accounting_voucher(party: LedgerId, ledger: LedgerId) -> Voucher {
    Voucher {
        ledger_lines: vec![ledger_line(ledger, 1_000_000)].into(),
        ..base_voucher(VoucherMode::AccountingInvoice, party)
    }
}

fn run(v: &Voucher, line: usize, m: &Masters) -> Result<Outcome<SupplyKind>, GstError> {
    let tos = v.rare.supply_date.unwrap_or(v.date);
    classify_line(v, line, m, &rules_on(tos))
}

fn kind(v: &Voucher, line: usize, m: &Masters) -> SupplyKind {
    match run(v, line, m).unwrap() {
        Outcome::Value(k) => k,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn assert_unsupported(v: &Voucher, line: usize, m: &Masters) {
    match run(v, line, m).unwrap() {
        Outcome::Unsupported(_) => {}
        Outcome::Value(k) => panic!("expected Unsupported, got {k:?}"),
    }
}

fn sales(history: Vec<GstHistory>, hsn: Option<&str>) -> Masters {
    masters(BaseVoucherKind::Sales, history, hsn)
}

// ---- every SupplyKind is reachable ---------------------------------------------------------

#[test]
fn taxable_domestic_supply_is_taxable() {
    // provenance: derived — CGST Act s.9(1): tax is levied on intra-State supplies; the item is
    // taxable at 18% on the supply date, the recipient is a registered domestic party.
    let m = sales(taxable18(), Some("8501"));
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::Taxable);
}

#[test]
fn exempt_item_is_exempt() {
    // provenance: derived — CGST Act s.11 (exemption by notification): the item master says
    // exempt on the supply date, the recipient is domestic.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::Exempt, None)],
        Some("8501"),
    );
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::Exempt);
}

#[test]
fn nil_rated_item_is_nil_rated() {
    // provenance: derived — a nil-rated supply is a supply on which the rate of tax is nil; the
    // item master says nil-rated.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::NilRated, None)],
        Some("8501"),
    );
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::NilRated);
}

#[test]
fn non_gst_item_is_non_gst() {
    // provenance: derived — goods outside the GST base (for example alcohol for human
    // consumption, Constitution Art. 366(12A) read with CGST Act s.2(52)); the item master
    // says non-GST.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::NonGst, None)],
        None,
    );
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::NonGst);
}

#[test]
fn export_of_goods_with_payment() {
    // provenance: derived — IGST Act s.2(5) (export of goods) and s.16(1)(a) (zero-rated);
    // s.16(3)(b): the exporter may supply on payment of IGST and claim a refund. The voucher
    // states `with_payment`.
    let m = sales(taxable18(), Some("8501"));
    let v = with_option(item_voucher(OVERSEAS_PARTY), "with_payment");
    assert_eq!(kind(&v, 0, &m), SupplyKind::ExportWithPayment);
}

#[test]
fn export_of_goods_under_lut() {
    // provenance: derived — IGST Act s.16(1)(a) and s.16(3)(a): zero-rated, supplied under bond
    // or letter of undertaking without payment of IGST. The voucher states `under_lut`.
    let m = sales(taxable18(), Some("8501"));
    let v = with_option(item_voucher(OVERSEAS_PARTY), "under_lut");
    assert_eq!(kind(&v, 0, &m), SupplyKind::ExportUnderLut);
}

#[test]
fn supply_to_sez_with_payment() {
    // provenance: derived — IGST Act s.16(1)(b) (supply to an SEZ unit or developer is zero-rated)
    // and s.16(3)(b) (with payment of IGST).
    let m = sales(taxable18(), Some("8501"));
    let v = with_option(item_voucher(SEZ_PARTY), "with_payment");
    assert_eq!(kind(&v, 0, &m), SupplyKind::SezWithPayment);
}

#[test]
fn supply_to_sez_under_lut() {
    // provenance: derived — IGST Act s.16(1)(b) and s.16(3)(a) (under bond or LUT).
    let m = sales(taxable18(), Some("8501"));
    let v = with_option(item_voucher(SEZ_PARTY), "under_lut");
    assert_eq!(kind(&v, 0, &m), SupplyKind::SezUnderLut);
}

#[test]
fn service_to_sez_is_also_zero_rated() {
    // provenance: derived — IGST Act s.16(1)(b): "supply of goods or services or both to a
    // Special Economic Zone developer or a Special Economic Zone unit". The line is a service
    // (SAC 9983), accounting invoice, under LUT.
    let m = sales(taxable18(), None);
    let v = with_option(accounting_voucher(SEZ_PARTY, SERVICE_LEDGER), "under_lut");
    assert_eq!(kind(&v, 0, &m), SupplyKind::SezUnderLut);
}

#[test]
fn deemed_export_to_regular_recipient() {
    // provenance: derived — CGST Act s.147: supplies of notified goods to a registered person
    // (EOU, EPCG holder and similar) are deemed exports. The voucher declares `deemed_export`;
    // the line is taxable, the recipient a regular taxpayer.
    let m = sales(taxable18(), Some("8501"));
    let v = with_option(item_voucher(PARTY), "deemed_export");
    assert_eq!(kind(&v, 0, &m), SupplyKind::DeemedExport);
}

fn receipt_voucher(bills: Vec<BillAllocation>, party_line_side_cr: bool) -> Voucher {
    let amount = if party_line_side_cr {
        SignedAmount::cr(Paise::new(500_000))
    } else {
        SignedAmount::dr(Paise::new(500_000))
    };
    Voucher {
        ledger_lines: vec![
            LedgerLine {
                rare: ledgerly_model::LineRare::new(),
                ledger: BANK,
                amount: SignedAmount::dr(Paise::new(500_000)),
                bills: vec![].into(),
                cost: vec![].into(),
            },
            LedgerLine {
                rare: ledgerly_model::LineRare::new(),
                ledger: PARTY,
                amount,
                bills: bills.into(),
                cost: vec![].into(),
            },
        ]
        .into(),
        ..base_voucher(VoucherMode::AsVoucher, PARTY)
    }
}

fn bill(kind: BillRefKind) -> BillAllocation {
    BillAllocation {
        kind,
        name: "ADV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(500_000)),
    }
}

#[test]
fn receipt_with_advance_allocation_is_advance() {
    // provenance: derived — CGST Act s.13(2) / s.12(2): an advance is money received before the
    // supply; the receipt voucher's party line carries an `Advance` bill allocation and credits
    // the party. The kind records only that it is an advance (not whether tax is due).
    let m = masters(BaseVoucherKind::Receipt, vec![], None);
    let v = receipt_voucher(vec![bill(BillRefKind::Advance)], true);
    assert_eq!(kind(&v, 1, &m), SupplyKind::Advance);
}

// ---- unknown combinations are Unsupported --------------------------------------------------

#[test]
fn zero_rated_supply_without_the_choice_is_unsupported() {
    // provenance: derived — IGST Act s.16(3): the supplier chooses between payment of IGST and
    // bond or LUT; a voucher that does not say which must not be defaulted.
    let m = sales(taxable18(), Some("8501"));
    assert_unsupported(&item_voucher(OVERSEAS_PARTY), 0, &m);
    assert_unsupported(&item_voucher(SEZ_PARTY), 0, &m);
}

#[test]
fn service_to_overseas_recipient_is_unsupported() {
    // provenance: derived — export of services needs the five conditions of IGST Act s.2(6)
    // (place of supply outside India under s.13, payment in convertible foreign exchange, ...);
    // a SAC line to an overseas party whose voucher does not state the s.13 place of supply is
    // not classified.
    let m = sales(taxable18(), None);
    let v = with_option(
        accounting_voucher(OVERSEAS_PARTY, SERVICE_LEDGER),
        "with_payment",
    );
    assert_unsupported(&v, 0, &m);
}

fn with_service_place(mut v: Voucher, place: &str) -> Voucher {
    v.rare
        .extra
        .insert(EXPORT_SERVICE_PLACE_KEY.to_owned(), place.to_owned());
    v
}

#[test]
fn service_to_overseas_recipient_with_place_outside_india_is_an_export() {
    // provenance: derived — IGST Act s.2(6) (CBIC tax information portal, read 2026-12-09): an
    // export of services needs (i) the supplier in India, (ii) the recipient outside India,
    // (iii) the place of supply outside India, (iv) payment in convertible foreign exchange (or
    // rupees where the RBI permits) and (v) not merely establishments of a distinct person.
    // (i) is the company's registration, (ii) the overseas party, (iii) the voucher's own
    // statement of the s.13 place of supply, and the Exports nature or option is the supplier's
    // declaration of the rest, as for goods. s.16(1)(a): an export of services is zero-rated;
    // s.16(3): with payment of IGST or under LUT, as stated.
    let m = sales(taxable18(), None);
    let lut = with_service_place(
        with_option(
            accounting_voucher(OVERSEAS_PARTY, SERVICE_LEDGER),
            "under_lut",
        ),
        "outside_india",
    );
    assert_eq!(kind(&lut, 0, &m), SupplyKind::ExportUnderLut);
    let paid = with_service_place(
        with_option(
            accounting_voucher(OVERSEAS_PARTY, SERVICE_LEDGER),
            "with_payment",
        ),
        "outside_india",
    );
    assert_eq!(kind(&paid, 0, &m), SupplyKind::ExportWithPayment);
}

#[test]
fn service_to_overseas_recipient_with_place_in_india_is_unsupported() {
    // provenance: derived — IGST Act s.13(3), (4), (5) and (8) put the place of supply of some
    // services at a place in India (where performed, the property, the event, the supplier's
    // location); then s.2(6)(iii) fails and the supply is not an export, and which tax applies
    // to it is not modelled. A voucher that says so, or that names an Indian State as its place
    // of supply while saying "outside India", is refused, never zero-rated or taxed by default.
    let m = sales(taxable18(), None);
    let base = || {
        with_option(
            accounting_voucher(OVERSEAS_PARTY, SERVICE_LEDGER),
            "under_lut",
        )
    };
    assert_unsupported(&with_service_place(base(), "in_india"), 0, &m);
    let mut both = with_service_place(base(), "outside_india");
    both.place_of_supply = Some(StateCode::new(29).unwrap());
    assert_unsupported(&both, 0, &m);
    assert_unsupported(&with_service_place(base(), "abroad"), 0, &m);
}

#[test]
fn service_place_outside_india_needs_an_overseas_recipient() {
    // provenance: derived — IGST Act s.13(1): s.13 decides the place of supply only where the
    // supplier or the recipient is outside India; for a domestic or SEZ recipient the statement
    // has no meaning and is refused rather than ignored.
    let m = sales(taxable18(), None);
    let sez = with_service_place(
        with_option(accounting_voucher(SEZ_PARTY, SERVICE_LEDGER), "under_lut"),
        "outside_india",
    );
    assert_unsupported(&sez, 0, &m);
    let domestic = with_service_place(accounting_voucher(PARTY, SERVICE_LEDGER), "outside_india");
    assert_unsupported(&domestic, 0, &m);
}

#[test]
fn overseas_supply_of_unknown_nature_is_unsupported() {
    // provenance: derived — goods and services to an overseas recipient follow different rules
    // (s.2(5) against s.2(6)); an item with no HSN or SAC cannot be told apart.
    let m = sales(taxable18(), None);
    let v = with_option(item_voucher(OVERSEAS_PARTY), "with_payment");
    assert_unsupported(&v, 0, &m);
}

#[test]
fn exempt_supply_to_overseas_or_sez_is_zero_rated_without_payment() {
    // provenance: derived (round s111 replaced the refusal) — IGST Act s.16(1) zero-rates every
    // export and SEZ supply, s.16(2) "notwithstanding that such supply is an exempt supply", and
    // CBIC Circular 125/44/2019-GST para 49 (https://cbic-gst.gov.in/pdf/circular-cgst-125.pdf,
    // read 2026-12-25): exempted goods are exported "without payment of Integrated tax; LUT/bond
    // is not required". So the supply is without payment, whatever is stated, or nothing is.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::Exempt, None)],
        Some("8501"),
    );
    let to_sez = item_voucher(SEZ_PARTY);
    assert_eq!(kind(&to_sez, 0, &m), SupplyKind::SezUnderLut);
    assert_eq!(
        kind(&with_option(to_sez, "under_lut"), 0, &m),
        SupplyKind::SezUnderLut
    );
    let abroad = item_voucher(OVERSEAS_PARTY);
    assert_eq!(kind(&abroad, 0, &m), SupplyKind::ExportUnderLut);
    assert_eq!(
        kind(&with_option(abroad, "with_payment"), 0, &m),
        SupplyKind::ExportUnderLut
    );
}

#[test]
fn non_gst_line_to_overseas_recipient_stays_non_gst() {
    // provenance: derived — a supply outside the GST base is outside GST whoever the recipient
    // is, so there is no s.16(3) choice to make.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::NonGst, None)],
        Some("8501"),
    );
    assert_eq!(
        kind(&item_voucher(OVERSEAS_PARTY), 0, &m),
        SupplyKind::NonGst
    );
}

#[test]
fn under_lut_with_igst_posted_is_unsupported() {
    // provenance: derived — IGST Act s.16(3)(a): a supply under bond or LUT is made without
    // payment of IGST, so a voucher marked `under_lut` that posts IGST contradicts itself.
    let m = sales(taxable18(), None);
    let mut v = with_option(accounting_voucher(SEZ_PARTY, SALES_LEDGER), "under_lut");
    v.push_ledger_line(ledger_line(IGST_LEDGER, 180_000));
    assert_unsupported(&v, 0, &m);
    // the same voucher marked with_payment is consistent: IGST was paid (s.16(3)(b))
    let v = with_option(
        {
            let mut v = accounting_voucher(SEZ_PARTY, SALES_LEDGER);
            v.push_ledger_line(ledger_line(IGST_LEDGER, 180_000));
            v
        },
        "with_payment",
    );
    assert_eq!(kind(&v, 0, &m), SupplyKind::SezWithPayment);
}

#[test]
fn option_that_does_not_fit_the_supply_is_unsupported() {
    // provenance: derived — s.16(3) applies only to zero-rated supplies (exports, SEZ), and
    // s.147 deemed exports go to registered persons; anywhere else the option is meaningless.
    let m = sales(taxable18(), Some("8501"));
    assert_unsupported(&with_option(item_voucher(PARTY), "with_payment"), 0, &m);
    assert_unsupported(&with_option(item_voucher(PARTY), "under_lut"), 0, &m);
    assert_unsupported(
        &with_option(item_voucher(COMPOSITION_PARTY), "deemed_export"),
        0,
        &m,
    );
    assert_unsupported(
        &with_option(item_voucher(OVERSEAS_PARTY), "deemed_export"),
        0,
        &m,
    );
    assert_unsupported(&with_option(item_voucher(PARTY), "lut"), 0, &m);
}

#[test]
fn deemed_export_of_an_exempt_line_is_unsupported() {
    // provenance: derived — only taxable supplies are classified as deemed exports here.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::Exempt, None)],
        Some("8501"),
    );
    assert_unsupported(&with_option(item_voucher(PARTY), "deemed_export"), 0, &m);
}

#[test]
fn taxable_line_with_zero_rate_is_unsupported() {
    // provenance: derived — a 0% rate is a nil-rated supply; a master that says taxable at 0%
    // is ambiguous and the user must pick nil-rated or give the rate.
    let m = sales(
        vec![history(date!(2025 - 04 - 01), Taxability::Taxable, Some(0))],
        Some("8501"),
    );
    assert_unsupported(&item_voucher(PARTY), 0, &m);
}

#[test]
fn uin_recipient_is_unsupported() {
    // provenance: derived — supplies to UIN holders (embassies, UN bodies) have their own
    // refund rules and are not modelled.
    let m = sales(taxable18(), Some("8501"));
    assert_unsupported(&item_voucher(UIN_PARTY), 0, &m);
}

#[test]
fn a_supply_to_a_uin_holder_with_a_uin_is_taxable_and_one_without_is_refused() {
    // provenance: derived — a UIN holder is not a registered person (CGST Act s.2(94)) but is
    // supplied taxable goods like any domestic recipient (GSTR-1 Table 4 "registered persons
    // (including UIN-holders)", the form read 2026-12-20). The ledger must hold the UIN (made up
    // to the `22YYAAA99999UN*` (see `ledgerly_core::Uin`) layout, registration FAQ MF-15, read 2026-12-20); a ledger with a
    // GSTIN as well is refused.
    let mut m = sales(taxable18(), Some("8501"));
    let mut with_number = ledger(LedgerId(60), Some(RegistrationType::Uin), None, None);
    if let Some(p) = with_number.party.as_mut() {
        p.uin = Some(ledgerly_core::Uin::parse("0724XYZ00124UN2").unwrap());
    }
    let mut both = with_number.clone();
    both.id = LedgerId(61);
    if let Some(p) = both.party.as_mut() {
        p.gstin = Some(ledgerly_core::Gstin::parse("29ABCDE1234F1ZW").unwrap());
    }
    m.ledgers.insert(with_number.id, with_number);
    m.ledgers.insert(both.id, both);
    assert_eq!(
        kind(&item_voucher(LedgerId(60)), 0, &m),
        SupplyKind::Taxable
    );
    assert_unsupported(&item_voucher(LedgerId(61)), 0, &m);
    assert_unsupported(&item_voucher(UIN_PARTY), 0, &m);
}

#[test]
fn cancelled_reverse_charge_and_unclassified_vouchers_are_unsupported() {
    // provenance: derived — a cancelled voucher has no supply; reverse charge (CGST Act s.9(3))
    // changes who pays and is not classified here; a plain Dr/Cr voucher has no supply lines.
    let m = sales(taxable18(), Some("8501"));
    let mut v = item_voucher(PARTY);
    v.status = VoucherStatus::Cancelled;
    assert_unsupported(&v, 0, &m);
    let mut v = item_voucher(PARTY);
    v.reverse_charge = true;
    assert_unsupported(&v, 0, &m);
    let mut v = item_voucher(PARTY);
    v.mode = VoucherMode::AsVoucher;
    assert_unsupported(&v, 0, &m);
}

#[test]
fn non_supply_voucher_kinds_are_unsupported() {
    // provenance: derived — a sales order, payment or journal is not a supply.
    for base in [
        BaseVoucherKind::SalesOrder,
        BaseVoucherKind::Payment,
        BaseVoucherKind::Journal,
        BaseVoucherKind::DeliveryNote,
    ] {
        let m = masters(base, taxable18(), Some("8501"));
        assert_unsupported(&item_voucher(PARTY), 0, &m);
    }
}

#[test]
fn payment_before_invoice_without_supply_date_is_unsupported() {
    // provenance: derived — CGST Act s.12/s.13 time of supply can be the payment date when it
    // precedes the invoice; this card does not decide it (card G12 does).
    let m = sales(taxable18(), Some("8501"));
    let mut v = item_voucher(PARTY);
    v.rare.payment_date = Some(date!(2026 - 01 - 10));
    assert_unsupported(&v, 0, &m);
    // with an explicit supply date the classification proceeds
    v.rare.supply_date = Some(date!(2026 - 01 - 15));
    assert_eq!(kind(&v, 0, &m), SupplyKind::Taxable);
}

#[test]
fn item_without_gst_details_on_the_supply_date_is_unsupported() {
    // provenance: derived — rule A1: no GST details effective on the time of supply means the
    // taxability is unknown, never a default. History starts after the voucher date.
    let m = sales(
        vec![history(
            date!(2026 - 02 - 01),
            Taxability::Taxable,
            Some(18),
        )],
        Some("8501"),
    );
    assert_unsupported(&item_voucher(PARTY), 0, &m);
}

#[test]
fn item_history_is_selected_by_time_of_supply() {
    // provenance: derived — rule A8: effective-dated by time of supply. Taxable from 22 Sep 2025,
    // exempt from 1 Jan 2026; a supply dated 15 Jan 2026 takes the later entry, a supply dated
    // 15 Dec 2025 the earlier one.
    let hist = vec![
        history(date!(2025 - 09 - 22), Taxability::Taxable, Some(18)),
        history(date!(2026 - 01 - 01), Taxability::Exempt, None),
    ];
    let m = sales(hist, Some("8501"));
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::Exempt);
    let mut v = item_voucher(PARTY);
    v.date = date!(2025 - 12 - 15);
    assert_eq!(kind(&v, 0, &m), SupplyKind::Taxable);
}

#[test]
fn accounting_invoice_uses_the_ledger_classification() {
    // provenance: derived — an accounting invoice line takes its taxability from the ledger.
    let m = sales(taxable18(), None);
    assert_eq!(
        kind(&accounting_voucher(PARTY, SALES_LEDGER), 0, &m),
        SupplyKind::Taxable
    );
    assert_eq!(
        kind(&accounting_voucher(PARTY, NON_GST_LEDGER), 0, &m),
        SupplyKind::NonGst
    );
    assert_unsupported(&accounting_voucher(PARTY, UNCLASSIFIED_LEDGER), 0, &m);
}

#[test]
fn credit_note_is_classified_like_a_sale() {
    // provenance: derived — a credit note reverses a supply of the same kind (CGST Act s.34), so
    // an exempt line stays exempt.
    let m = masters(
        BaseVoucherKind::CreditNote,
        vec![history(date!(2025 - 04 - 01), Taxability::Exempt, None)],
        Some("8501"),
    );
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::Exempt);
}

#[test]
fn purchase_from_regular_supplier_is_classified_by_taxability() {
    // provenance: derived — an inward supply from a regular taxpayer carries the taxability of
    // the item: taxable 18% is taxable, exempt is exempt.
    let m = masters(BaseVoucherKind::Purchase, taxable18(), Some("8501"));
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::Taxable);
    let m = masters(
        BaseVoucherKind::Purchase,
        vec![history(date!(2025 - 04 - 01), Taxability::Exempt, None)],
        Some("8501"),
    );
    assert_eq!(kind(&item_voucher(PARTY), 0, &m), SupplyKind::Exempt);
}

#[test]
fn purchase_from_other_suppliers_is_unsupported() {
    // provenance: derived — a composition supplier issues a bill of supply (CGST Act s.10(4)),
    // an unregistered supplier may trigger reverse charge (s.9(4)), an overseas supplier is an
    // import and an SEZ supplier is inter-State (IGST Act s.7(5)(b)); none is classified here.
    let m = masters(BaseVoucherKind::Purchase, taxable18(), Some("8501"));
    for party in [
        COMPOSITION_PARTY,
        OVERSEAS_PARTY,
        SEZ_PARTY,
        UIN_PARTY,
        NO_DETAILS_PARTY,
    ] {
        assert_unsupported(&item_voucher(party), 0, &m);
    }
    let mut v = item_voucher(PARTY);
    v.party = None;
    assert_unsupported(&v, 0, &m);
    assert_unsupported(&with_option(item_voucher(PARTY), "with_payment"), 0, &m);
}

#[test]
fn sales_to_a_party_without_details_is_unsupported_not_domestic() {
    // provenance: rule A1 — a customer ledger with no party details does not say whether the
    // customer is domestic, overseas or in an SEZ, so the supply is not classified. On the old
    // code this sale was read as a domestic other-party sale and came out Taxable (18% item).
    let m = sales(taxable18(), Some("8501"));
    assert_unsupported(&item_voucher(NO_DETAILS_PARTY), 0, &m);
    let accounting = accounting_voucher(NO_DETAILS_PARTY, SALES_LEDGER);
    assert_unsupported(&accounting, 0, &m);
}

#[test]
fn credit_note_to_a_party_without_details_is_unsupported_not_domestic() {
    // provenance: rule A1 — as the sales case: a credit note reverses a supply to a customer whose
    // registration is not on the ledger, so the reversal cannot be placed either.
    let m = masters(BaseVoucherKind::CreditNote, taxable18(), Some("8501"));
    assert_unsupported(&item_voucher(NO_DETAILS_PARTY), 0, &m);
}

#[test]
fn receipt_advance_from_a_party_without_details_is_unsupported() {
    // provenance: rule A1 — an advance from a payer whose registration is not on the ledger
    // cannot be classified, because the payer's registration decides the advance's treatment.
    let m = masters(BaseVoucherKind::Receipt, vec![], None);
    let mut v = receipt_voucher(vec![bill(BillRefKind::Advance)], true);
    v.ledger_lines.get_mut(1).unwrap().ledger = NO_DETAILS_PARTY;
    assert_unsupported(&v, 1, &m);
}

#[test]
fn receipt_lines_that_are_not_clean_advances_are_unsupported() {
    // provenance: derived — only a credit to the party with only advance allocations is an
    // advance; a line settling bills, mixing both, or on the debit side is not classified.
    let m = masters(BaseVoucherKind::Receipt, vec![], None);
    assert_unsupported(
        &receipt_voucher(vec![bill(BillRefKind::Against)], true),
        1,
        &m,
    );
    assert_unsupported(&receipt_voucher(vec![], true), 1, &m);
    assert_unsupported(
        &receipt_voucher(
            vec![bill(BillRefKind::Advance), bill(BillRefKind::Against)],
            true,
        ),
        1,
        &m,
    );
    assert_unsupported(
        &receipt_voucher(vec![bill(BillRefKind::Advance)], false),
        1,
        &m,
    );
    // the bank line has no advance allocation
    assert_unsupported(
        &receipt_voucher(vec![bill(BillRefKind::Advance)], true),
        0,
        &m,
    );
    // an option makes no sense on a receipt
    assert_unsupported(
        &with_option(
            receipt_voucher(vec![bill(BillRefKind::Advance)], true),
            "with_payment",
        ),
        1,
        &m,
    );
}

#[test]
fn advance_from_overseas_party_is_unsupported() {
    // provenance: derived — advances on zero-rated supplies follow the export rules, which are
    // not modelled.
    let m = masters(BaseVoucherKind::Receipt, vec![], None);
    let mut v = receipt_voucher(vec![bill(BillRefKind::Advance)], true);
    v.ledger_lines.get_mut(1).unwrap().ledger = OVERSEAS_PARTY;
    assert_unsupported(&v, 1, &m);
}

// ---- errors, not Unsupported ---------------------------------------------------------------

#[test]
fn line_past_the_end_is_an_error() {
    // provenance: derived — a caller bug, rule A1 "typed error": the voucher has one line.
    let m = sales(taxable18(), Some("8501"));
    assert!(matches!(
        run(&item_voucher(PARTY), 1, &m),
        Err(GstError::Invalid { .. })
    ));
    assert!(matches!(
        run(&accounting_voucher(PARTY, SALES_LEDGER), 5, &m),
        Err(GstError::Invalid { .. })
    ));
}

#[test]
fn missing_masters_are_errors() {
    // provenance: derived — a voucher that refers to a master that does not exist is corrupt
    // data, not an unsupported case.
    let m = sales(taxable18(), Some("8501"));
    let mut v = item_voucher(PARTY);
    v.type_id = VoucherTypeId(99);
    assert!(matches!(run(&v, 0, &m), Err(GstError::NotFound { .. })));
    let mut v = item_voucher(PARTY);
    v.party = Some(LedgerId(999));
    assert!(matches!(run(&v, 0, &m), Err(GstError::NotFound { .. })));
    let mut v = item_voucher(PARTY);
    v.inventory_lines.get_mut(0).unwrap().item = StockItemId(999);
    assert!(matches!(run(&v, 0, &m), Err(GstError::NotFound { .. })));
}

#[test]
fn rules_for_another_date_are_an_error() {
    // provenance: derived — rule A8: the rule set must be the one in force on the time of supply;
    // the voucher is dated 15 Jan 2026, the rules are selected for 10 Dec 2025.
    let m = sales(taxable18(), Some("8501"));
    let r = classify_line(
        &item_voucher(PARTY),
        0,
        &m,
        &rules_on(date!(2025 - 12 - 10)),
    );
    assert!(matches!(r, Err(GstError::Invalid { .. })));
}

#[test]
fn two_item_history_entries_from_one_date_are_an_error() {
    // provenance: derived — ambiguous master data (two entries effective the same day) is an
    // error, as in voucher tax computation.
    let m = sales(
        vec![
            history(date!(2025 - 09 - 22), Taxability::Taxable, Some(18)),
            history(date!(2025 - 09 - 22), Taxability::Exempt, None),
        ],
        Some("8501"),
    );
    assert!(matches!(
        run(&item_voucher(PARTY), 0, &m),
        Err(GstError::Invalid { .. })
    ));
}

// ---- S23: the s.16(3) choice from the sales ledger's nature of transaction -----------------
//
// Source: the accounting product records an export or a supply to an SEZ through the sales
// ledger's nature of transaction: "Exports Taxable" is 6A WPAY, "Exports – LUT/Bond" is WOPAY,
// "Sales to SEZ – Taxable" is an SEZ supply with payment and "Sales to SEZ – LUT/Bond" one without
// (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
// read 2026-11-29); a taxable supply to an SEZ uses "System Inferred"
// (help.tallysolutions.com/supplies-to-sez-gst/, read 2026-11-29).

fn sales_with_nature(nature: NatureOfTransaction) -> Masters {
    let mut m = sales(taxable18(), Some("8501"));
    let ledger = m.ledgers.get_mut(&SALES_LEDGER).unwrap();
    let mut gst = ledger
        .gst
        .clone()
        .unwrap_or(class(Taxability::Taxable, None, None));
    gst.nature = Some(nature);
    ledger.gst = Some(gst);
    m
}

#[test]
fn an_export_through_an_exports_lut_bond_ledger_is_under_lut() {
    // provenance: derived (source above): "Exports – LUT/Bond" is an export without payment.
    let m = sales_with_nature(NatureOfTransaction::ExportsLutBond);
    assert_eq!(
        kind(&item_voucher(OVERSEAS_PARTY), 0, &m),
        SupplyKind::ExportUnderLut
    );
}

#[test]
fn an_export_through_an_exports_taxable_ledger_is_with_payment() {
    // provenance: derived (source above): "Exports Taxable" is an export with payment.
    let m = sales_with_nature(NatureOfTransaction::ExportsTaxable);
    assert_eq!(
        kind(&item_voucher(OVERSEAS_PARTY), 0, &m),
        SupplyKind::ExportWithPayment
    );
}

#[test]
fn sez_natures_give_the_sez_kinds() {
    // provenance: derived (source above): "Sales to SEZ – Taxable" and "System Inferred" are with
    // payment, "Sales to SEZ – LUT/Bond" without.
    for (nature, want) in [
        (
            NatureOfTransaction::SalesToSezTaxable,
            SupplyKind::SezWithPayment,
        ),
        (
            NatureOfTransaction::SystemInferred,
            SupplyKind::SezWithPayment,
        ),
        (
            NatureOfTransaction::SalesToSezLutBond,
            SupplyKind::SezUnderLut,
        ),
    ] {
        let m = sales_with_nature(nature);
        assert_eq!(kind(&item_voucher(SEZ_PARTY), 0, &m), want, "{nature:?}");
    }
}

#[test]
fn an_export_through_a_system_inferred_ledger_still_needs_the_choice() {
    // provenance: derived. The product's export pages name "Exports Taxable" and "Exports –
    // LUT/Bond" for exports and say nothing of "System Inferred" for one; s.16(3) is not defaulted.
    let m = sales_with_nature(NatureOfTransaction::SystemInferred);
    assert_unsupported(&item_voucher(OVERSEAS_PARTY), 0, &m);
}

#[test]
fn a_nature_that_does_not_fit_the_party_is_refused() {
    // provenance: derived. An export nature names a supply outside India and an SEZ nature one to
    // an SEZ; on any other party the ledger and the party contradict, so nothing is picked.
    let export = sales_with_nature(NatureOfTransaction::ExportsLutBond);
    assert_unsupported(&item_voucher(SEZ_PARTY), 0, &export);
    assert_unsupported(&item_voucher(PARTY), 0, &export);
    let sez = sales_with_nature(NatureOfTransaction::SalesToSezLutBond);
    assert_unsupported(&item_voucher(OVERSEAS_PARTY), 0, &sez);
    assert_unsupported(&item_voucher(PARTY), 0, &sez);
}

#[test]
fn a_voucher_choice_that_disagrees_with_the_ledger_is_refused() {
    // provenance: derived. Imported data can carry the choice on the voucher; when the ledger says
    // the other, neither is picked. When they agree the supply is classified.
    let m = sales_with_nature(NatureOfTransaction::ExportsLutBond);
    assert_unsupported(
        &with_option(item_voucher(OVERSEAS_PARTY), "with_payment"),
        0,
        &m,
    );
    assert_eq!(
        kind(
            &with_option(item_voucher(OVERSEAS_PARTY), "under_lut"),
            0,
            &m
        ),
        SupplyKind::ExportUnderLut
    );
}

#[test]
fn two_sales_ledgers_with_different_natures_are_refused() {
    // provenance: derived. One invoice cannot be both with and without payment of IGST.
    let mut m = sales_with_nature(NatureOfTransaction::ExportsLutBond);
    let mut other = m.ledgers.get(&SALES_LEDGER).unwrap().clone();
    other.id = SERVICE_LEDGER;
    other.name = "Export sales taxable".to_owned();
    other.gst.as_mut().unwrap().nature = Some(NatureOfTransaction::ExportsTaxable);
    m.ledgers.insert(SERVICE_LEDGER, other);
    let mut v = item_voucher(OVERSEAS_PARTY);
    let mut second = inv_line();
    second.ledger = Some(SERVICE_LEDGER);
    v.inventory_lines.push(second);
    assert_unsupported(&v, 0, &m);
}

// ---- round s67: deemed exports through the sales ledger's nature of transaction -----------
//
// Source: the product's GSTR-1 page lists the natures "Deemed Exports Taxable" and "Intrastate
// Deemed Exports Taxable" (with Exempt and Nil Rated forms) and shows their vouchers as B2B
// invoices of type "Deemed Exp"
// (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
// read 2026-12-09). In law a deemed export is a notified supply to a registered person (CGST Act
// s.147) on which tax is paid as on any supply; which taxes follows the place of supply (IGST Act
// ss.7 and 8), whichever of the two natures names it.

#[test]
fn a_sale_through_a_deemed_exports_ledger_is_a_deemed_export() {
    // provenance: derived (source above): a taxable line to a regular registered party through
    // either deemed-exports nature is a deemed export.
    for nature in [
        NatureOfTransaction::DeemedExportsTaxable,
        NatureOfTransaction::IntrastateDeemedExportsTaxable,
    ] {
        let m = sales_with_nature(nature);
        assert_eq!(
            kind(&item_voucher(PARTY), 0, &m),
            SupplyKind::DeemedExport,
            "{nature:?}"
        );
    }
}

#[test]
fn a_deemed_exports_ledger_on_a_party_that_is_not_regular_is_refused() {
    // provenance: derived (CGST Act s.147: a supply to a registered person): an SEZ, an overseas
    // party or a composition dealer contradicts the ledger, so nothing is picked.
    let m = sales_with_nature(NatureOfTransaction::DeemedExportsTaxable);
    assert_unsupported(&item_voucher(SEZ_PARTY), 0, &m);
    assert_unsupported(&item_voucher(OVERSEAS_PARTY), 0, &m);
    assert_unsupported(&item_voucher(COMPOSITION_PARTY), 0, &m);
}

#[test]
fn a_voucher_option_that_disagrees_with_a_deemed_exports_ledger_is_refused() {
    // provenance: derived: the voucher (imported data) says with payment for an export while the
    // ledger names a deemed export; neither is picked. The same declaration on both is classified.
    let m = sales_with_nature(NatureOfTransaction::DeemedExportsTaxable);
    assert_unsupported(&with_option(item_voucher(PARTY), "under_lut"), 0, &m);
    assert_eq!(
        kind(&with_option(item_voucher(PARTY), "deemed_export"), 0, &m),
        SupplyKind::DeemedExport
    );
}
