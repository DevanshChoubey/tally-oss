//! Sprint 23: a purchase marked reverse charge gets its lines and the tax it owes from the engine.
//!
//! Source, read 2026-11-29: help.tallysolutions.com/gst-reverse-charge-mechanism/. "Applicable for
//! Reverse Charge" is set on the stock item or service ledger, or for one purchase through F12;
//! the supplier charges no tax, so the purchase posts no tax ledgers and the tax is the
//! recipient's, shown in the tax analysis and raised later. The tax and the class come from
//! `ledgerly_gst::rcm` (Notification 13/2017-CT(R) in the bundled RCM pack).
//!
//! Provenance: `derived`, the arithmetic in each test.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    dead_code,
    reason = "test code: rule B2 lets tests unwrap and panic; the shared fixture has helpers some files do not use"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{
    Clock, CompanyId, Decimal, DrCr, GodownId, GroupId, Gstin, LedgerId, Outcome, Paise, Period,
    Qty, Rate, SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId,
    gstin_check_character,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GodownAllocation, GstClassification,
    GstHistory, GstRegistration, InventoryLine, Ledger, LedgerLine, NegativeStockPolicy,
    PartyDetails, RegistrationType, ReservedGroup, StockItem, TaxDetails, TaxLedgerKind,
    Taxability, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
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
            address: Address::default(),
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
        hsn: None,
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
        other @ (Ok(Outcome::Unsupported(_)) | Err(_)) => panic!("expected a value, got {other:?}"),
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

fn dr(ledger: LedgerId, paise: i64) -> LedgerLine {
    line(ledger, DrCr::Dr, paise)
}

fn cr(ledger: LedgerId, paise: i64) -> LedgerLine {
    line(ledger, DrCr::Cr, paise)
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

/// An item invoice sold to `party` for `qty` Widgets worth `amount` paise, no ledger lines.
fn item_sale(party: LedgerId, pos: Option<u8>, qty: i64, amount: i64) -> Voucher {
    Voucher {
        inventory_lines: (items(qty, amount, SALES)).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            party,
            pos,
            Vec::new(),
        )
    }
}

const TRANSPORTER: LedgerId = LedgerId(40);
const GTA: LedgerId = LedgerId(41);
const STEEL: LedgerId = LedgerId(42);
const PLASTIC_PIPE: LedgerId = LedgerId(43);

/// A road transporter in Karnataka (state 29, as the company) with no GSTIN, a GTA freight ledger
/// (SAC 996791 at 5%), a steel purchase ledger (HSN 7306 at 18%) and a plastic pipe purchase
/// ledger (HSN 3917 at 18%), all marked reverse charge.
fn rcm_masters(api: &mut Api) {
    ok(api.execute(Command::CreateLedger(Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Unregistered,
            gstin: None,
            pan: None,
            state: Some(state(29)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(
            TRANSPORTER,
            "Road Transporter",
            ReservedGroup::SundryCreditors,
        )
    })));
    for (id, name, hsn, rate) in [
        (GTA, "GTA freight", "996791", 5),
        (STEEL, "Steel pipes", "7306", 18),
        (PLASTIC_PIPE, "Plastic pipes", "3917", 18),
    ] {
        ok(api.execute(Command::CreateLedger(Ledger {
            gst: Some(GstClassification {
                hsn: Some(ledgerly_core::Hsn::parse(hsn).unwrap()),
                taxability: Taxability::Taxable,
                rate_percent: Some(Rate(Decimal::from(rate))),
                nature: None,
                reverse_charge: true,
            }),
            ..plain(id, name, ReservedGroup::PurchaseAccounts)
        })));
    }
}

/// An accounting-invoice purchase from the transporter through `ledger` for `paise`, marked reverse
/// charge, supplied on 5 Oct 2026.
fn rcm_purchase(ledger: LedgerId, paise: i64) -> Voucher {
    {
        let mut v = Voucher {
            reverse_charge: true,
            ..invoice(
                BaseVoucherKind::Purchase,
                VoucherMode::AccountingInvoice,
                TRANSPORTER,
                Some(29),
                vec![dr(ledger, paise)],
            )
        };
        v.rare.supply_date = Some(date!(2026 - 10 - 05));
        v
    }
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other @ (Ok(Outcome::Value(_)) | Err(_)) => panic!("expected a refusal, got {other:?}"),
    }
}

/// Derivation: GTA by road, 13/2017-CT(R) sl.1 (any supplier, a registered recipient), SAC 996791 at
/// 5%. Supplier and place of supply are both Karnataka, so CGST 2.5% and SGST 2.5% of 10,000.00 =
/// 250.00 each, owed by the company. The supplier charges no tax: the purchase posts the party Cr
/// 10,000.00 and GTA freight Dr 10,000.00, no tax lines, and the invoice total is 10,000.00.
#[test]
fn a_marked_gta_purchase_posts_no_tax_and_shows_the_tax_the_company_owes() {
    let (_dir, mut api) = company_file();
    rcm_masters(&mut api);
    let gst = ok(api.invoice_gst(&rcm_purchase(GTA, 1_000_000)));
    assert_eq!(gst.invoice_total, Paise::new(1_000_000));
    assert_eq!(
        gst.ledger_lines,
        vec![cr(TRANSPORTER, 1_000_000), dr(GTA, 1_000_000)]
    );
    assert_eq!(gst.stored.lines, Vec::new());
    assert_eq!(gst.rate_rows, Vec::new());
    let rcm = gst
        .reverse_charge
        .expect("the tax owed under reverse charge");
    assert_eq!(rcm.class_id, "gta");
    assert_eq!(rcm.taxable_total, Paise::new(1_000_000));
    assert_eq!(rcm.totals.cgst, Paise::new(25_000));
    assert_eq!(rcm.totals.sgst, Paise::new(25_000));
    assert_eq!(rcm.totals.igst, Paise::ZERO);
    // Credit under reverse charge waits for the payment of the tax (Rule 36(1)(b)): never a
    // forward-charge figure.
    assert!(matches!(gst.eligible_itc, Some(Outcome::Unsupported(_))));
}

/// Derivation: under reverse charge the time of supply follows s.12(3)/13(3), which the voucher
/// date does not give, so without a supply date nothing is computed.
#[test]
fn a_marked_purchase_without_a_supply_date_is_refused() {
    let (_dir, mut api) = company_file();
    rcm_masters(&mut api);
    let mut v = rcm_purchase(GTA, 1_000_000);
    v.rare.supply_date = None;
    assert!(refusal(api.invoice_gst(&v)).contains("supply date"));
}

/// Derivation (s25): HSN 7306 is in chapter 73. Notification 4/2017-CT(R) sl.8, inserted by
/// 06/2024-CT(R) from 10.10.2024 (read 2026-11-29, cited in `packs/rcm.toml`), puts "metal scrap"
/// of chapters 72 to 81 from any unregistered person on the registered recipient. The chapter also
/// holds goods that are not scrap, so the class needs the user's mark, which here declares that
/// the goods are metal scrap. Until s24 this purchase was refused because the pack held no goods;
/// the assertion is now on the worked tax and the declaration, which is stricter than a refusal
/// string. Both in Karnataka, 18% on the ledger: CGST 9% and SGST 9% of 10,000.00 = 900.00 each;
/// the supplier charges nothing, so the invoice total is 10,000.00.
#[test]
fn a_marked_purchase_of_metal_of_chapters_72_to_81_is_charged_as_declared_metal_scrap() {
    let (_dir, mut api) = company_file();
    rcm_masters(&mut api);
    let gst = ok(api.invoice_gst(&rcm_purchase(STEEL, 1_000_000)));
    assert_eq!(gst.invoice_total, Paise::new(1_000_000));
    assert_eq!(
        gst.ledger_lines,
        vec![cr(TRANSPORTER, 1_000_000), dr(STEEL, 1_000_000)]
    );
    assert_eq!(gst.stored.lines, Vec::new());
    let rcm = gst
        .reverse_charge
        .expect("the tax owed under reverse charge");
    assert_eq!(rcm.class_id, "metal_scrap");
    assert_eq!(rcm.declared.as_deref(), Some("the goods are metal scrap"));
    assert!(rcm.legal_ref.contains("sl.8"), "{}", rcm.legal_ref);
    assert_eq!(rcm.taxable_total, Paise::new(1_000_000));
    assert_eq!(rcm.totals.cgst, Paise::new(90_000));
    assert_eq!(rcm.totals.sgst, Paise::new(90_000));
    assert_eq!(rcm.totals.igst, Paise::ZERO);
}

/// Derivation: plastic tubes and pipes (HSN 3917) are in no entry of 13/2017-CT(R) or of
/// 4/2017-CT(R) as amended up to 04/2026 (only 3915, plastic scrap, is), so the mark and the pack
/// disagree; the engine refuses rather than charge the purchase either way.
#[test]
fn a_marked_purchase_the_notification_does_not_cover_is_refused() {
    let (_dir, mut api) = company_file();
    rcm_masters(&mut api);
    let reason = refusal(api.invoice_gst(&rcm_purchase(PLASTIC_PIPE, 1_000_000)));
    // Since s24 the refusal gives NoRcmReason::NotNotified in words, not the variant name.
    assert!(
        reason.contains("no notified class of the rule pack matches the HSN/SAC of its lines"),
        "{reason}"
    );
}

/// Derivation: only the recipient of a supply pays under reverse charge; a sale marked reverse
/// charge is not a purchase and gets no lines.
#[test]
fn a_sale_marked_reverse_charge_is_refused() {
    let (_dir, mut api) = company_file();
    rcm_masters(&mut api);
    let v = Voucher {
        reverse_charge: true,
        ..item_sale(KA_BUYER, Some(29), 1, 100_000)
    };
    let reason = refusal(api.invoice_gst(&v));
    assert!(reason.contains("only purchase vouchers"), "{reason}");
}

/// Derivation: the posted purchase is in GSTR-3B 3.1(d) for October 2026 with value 10,000.00 and
/// tax CGST 250.00 + SGST 250.00 (as the first test), and in the list of reverse-charge purchases.
#[test]
fn the_posted_purchase_is_in_table_3_1_d() {
    let (_dir, mut api) = company_file();
    rcm_masters(&mut api);
    let mut v = rcm_purchase(GTA, 1_000_000);
    let gst = ok(api.invoice_gst(&v));
    v.ledger_lines = gst.ledger_lines.into();
    v.gst = Some(Box::new(gst.stored));
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id;
    let period = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    let w = ok(api.gstr3b(&gstin_of(COMPANY), period));
    let Outcome::Value(d) = w.inward_reverse_charge else {
        panic!("3.1(d) should be worked out: {:?}", w.inward_reverse_charge)
    };
    assert_eq!(d.taxable_value, Paise::new(1_000_000));
    assert_eq!(d.tax.central, Paise::new(25_000));
    assert_eq!(d.tax.state_ut, Paise::new(25_000));
    assert_eq!(d.vouchers, vec![posted]);
    assert_eq!(w.reverse_charge_purchases, vec![posted]);
}
