//! S23: export and SEZ e-invoices (`TranDtls.SupTyp` EXPWP, EXPWOP, SEZWP, SEZWOP) and
//! `ExpDtls`.
//!
//! Provenance: derived by hand. 10 Widgets (HSN 8501, goods) for Rs 10,000.00 taxable at 18%
//! (bundled slab entry `slab.eighteen`, as in `s23_einvoice_notes.rs`).
//! * The supply type follows the supplier's IGST Act s.16(3) choice, read from
//!   `Voucher::extra["gst_supply_option"]` (`ledgerly_gst::classify::SUPPLY_OPTION_KEY`): with
//!   payment of IGST it is EXPWP (export) or SEZWP (SEZ), IGST 18% = 1,800.00 and the value
//!   11,800.00; under bond or LUT it is EXPWOP or SEZWOP, IGST 0.00 with `GstRt` still 18 and the
//!   value 10,000.00 (the schema's calculation note on EXPWOP and SEZWOP: the rate is given, the
//!   tax is zero). Exports and SEZ supplies are always inter-state (IGST Act s.16(1) read with
//!   s.7(5); the schema's validation "In case of Exports and SEZ, the supply is always
//!   Interstate").
//! * A direct export names the buyer as `URP` with `Stcd` 96, `Pin` 999999 and `Pos` 96
//!   (validation 21 of the NIC schema page,
//!   <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, raw HTML read 2026-11-27;
//!   the accounting product's export page also has 999999 for a foreign PIN and POS 96,
//!   <https://help.tallysolutions.com/how-to-generate-e-invoices-for-export-transactions-tallyhelp/>,
//!   read 2026-11-28). An SEZ unit is a registered person and keeps its GSTIN and state.
//! * `ExpDtls.ShipBNo`, `ShipBDt` and `Port` go together: the accounting product sends the
//!   shipping bill details only when all three are given (same page). `CntCode` is the two-letter
//!   country code: the voucher's key when imported data set one, else the code of the party's
//!   Country (the product takes it from the party details, same page) in the e-invoice system's
//!   Country Codes master (einvoice1.gst.gov.in/Others/MasterCodes, read 2026-11-29).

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

const SEZ_GSTIN: &str = "27SEZUN1234A1Z";
const OVERSEAS: LedgerId = LedgerId(13);
const SEZ_UNIT: LedgerId = LedgerId(14);

fn foreign_buyer() -> Ledger {
    Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Overseas,
            gstin: None,
            pan: None,
            state: None,
            address: Address {
                lines: vec!["200 Market Street".to_owned(), "San Francisco".to_owned()],
                pincode: None,
                state: None,
                country: "United States".to_owned(),
            },
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(OVERSEAS, "Pacific Imports", ReservedGroup::SundryDebtors)
    }
}

fn sez_unit() -> Ledger {
    let mut l = party(
        SEZ_UNIT,
        "Sez Unit",
        ReservedGroup::SundryDebtors,
        SEZ_GSTIN,
        27,
    );
    if let Some(p) = l.party.as_mut() {
        p.registration = RegistrationType::Sez;
    }
    l
}

fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateLedger(foreign_buyer())));
    ok(api.execute(Command::CreateLedger(sez_unit())));
    (dir, api)
}

/// A sale of 10 Widgets for Rs 10,000.00 to `party` with the s.16(3) `option`.
fn sale(party: LedgerId, pos: Option<u8>, option: &str) -> Voucher {
    let mut v = note_of(BaseVoucherKind::Sales, party, pos, 10, 1_000_000);
    v.rare
        .extra
        .insert("gst_supply_option".to_owned(), option.to_owned());
    v
}

fn json_of(api: &Api, id: VoucherId) -> serde_json::Value {
    serde_json::from_str(&ok(api.einvoice_json(id))).unwrap()
}

fn refused(api: &Api, id: VoucherId) -> String {
    match api.einvoice_json(id) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected unsupported, got {other:?}"),
    }
}

// provenance: derived (module docs): under LUT, EXPWOP, IGST 0.00 at GstRt 18, value 10,000.00;
// the foreign buyer is URP, Stcd 96, Pin 999999, Pos 96.
#[test]
fn an_export_under_lut_is_expwop_with_no_igst_and_the_buyer_outside_india() {
    let (_dir, mut api) = books();
    let id = save_note(&mut api, "EX/0001", sale(OVERSEAS, None, "under_lut"));
    let v = json_of(&api, id);
    assert_eq!(v["TranDtls"]["SupTyp"], "EXPWOP");
    assert_eq!(v["BuyerDtls"]["Gstin"], "URP");
    assert_eq!(v["BuyerDtls"]["Stcd"], "96");
    assert_eq!(v["BuyerDtls"]["Pos"], "96");
    assert_eq!(v["BuyerDtls"]["Pin"], 999_999);
    assert_eq!(v["BuyerDtls"]["LglNm"], "Pacific Imports");
    assert_eq!(v["BuyerDtls"]["Loc"], "San Francisco");
    assert_eq!(v["ItemList"][0]["GstRt"], 18.0);
    assert_eq!(v["ItemList"][0]["IgstAmt"], 0.0);
    assert_eq!(v["ValDtls"]["IgstVal"], 0.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 10_000.0);
    assert!(v.get("ExpDtls").is_none(), "no export details were given");
}

// provenance: derived (module docs): with payment, EXPWP, IGST 18% of 10,000.00 = 1,800.00,
// value 11,800.00.
#[test]
fn an_export_with_payment_is_expwp_with_igst() {
    let (_dir, mut api) = books();
    let id = save_note(&mut api, "EX/0002", sale(OVERSEAS, None, "with_payment"));
    let v = json_of(&api, id);
    assert_eq!(v["TranDtls"]["SupTyp"], "EXPWP");
    assert_eq!(v["ItemList"][0]["IgstAmt"], 1_800.0);
    assert_eq!(v["ItemList"][0]["CgstAmt"], 0.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 11_800.0);
    assert_eq!(v["BuyerDtls"]["Gstin"], "URP");
}

// provenance: derived. IGST Act s.2(6) and s.16(1)(a) (CBIC tax information portal, read
// 2026-12-09): a service whose voucher states its s.13 place of supply outside India is an export
// of services, so the supply type is EXPWOP under LUT; the e-invoice schema (EINVOICE_SCHEMA.xlsx
// on the IRP's page, read 2026-11-27) marks a service line IsServc "Y" (SAC 9983), keeps the
// export buyer URP with state and place of supply 96, and leaves every ExpDtls field optional, so
// a service with no shipping bill sends none (as the goods export above). IGST 0.00 at 18%, value
// 10,000.00. Without the statement the e-invoice is refused, as voucher tax refuses it.
#[test]
fn an_export_of_services_under_lut_is_expwop_with_a_service_line() {
    let (_dir, mut api) = books();
    let mut service = widget();
    service.hsn = Some(ledgerly_core::Hsn::parse("9983").unwrap());
    ok(api.execute(Command::AlterStockItem(service)));
    let mut draft = sale(OVERSEAS, None, "under_lut");
    draft.rare.extra.insert(
        ledgerly_api::EXPORT_SERVICE_PLACE_KEY.to_owned(),
        "outside_india".to_owned(),
    );
    let id = save_note(&mut api, "EX/0101", draft);
    let v = json_of(&api, id);
    assert_eq!(v["TranDtls"]["SupTyp"], "EXPWOP");
    assert_eq!(v["BuyerDtls"]["Gstin"], "URP");
    assert_eq!(v["BuyerDtls"]["Pos"], "96");
    assert_eq!(v["ItemList"][0]["IsServc"], "Y");
    assert_eq!(v["ItemList"][0]["HsnCd"], "9983");
    assert_eq!(v["ItemList"][0]["IgstAmt"], 0.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 10_000.0);
    assert!(
        v.get("ExpDtls").is_none(),
        "no shipping bill or port was given"
    );
    match api.invoice_gst(&sale(OVERSEAS, None, "under_lut")) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("s.13"), "{}", u.reason),
        other => panic!("expected unsupported, got {other:?}"),
    }
}

// provenance: derived (module docs): an SEZ unit with payment is SEZWP, IGST 1,800.00; the unit
// keeps its GSTIN and state 27, the place of supply 27.
#[test]
fn a_supply_to_an_sez_with_payment_is_sezwp_with_the_units_gstin() {
    let (_dir, mut api) = books();
    let id = save_note(
        &mut api,
        "SZ/0001",
        sale(SEZ_UNIT, Some(27), "with_payment"),
    );
    let v = json_of(&api, id);
    assert_eq!(v["TranDtls"]["SupTyp"], "SEZWP");
    assert_eq!(v["BuyerDtls"]["Gstin"], gstin_of(SEZ_GSTIN).as_str());
    assert_eq!(v["BuyerDtls"]["Stcd"], "27");
    assert_eq!(v["BuyerDtls"]["Pos"], "27");
    assert_eq!(v["ItemList"][0]["IgstAmt"], 1_800.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 11_800.0);
}

// provenance: derived (module docs): an SEZ unit under LUT is SEZWOP, IGST 0.00 at GstRt 18.
#[test]
fn a_supply_to_an_sez_under_lut_is_sezwop_with_no_igst() {
    let (_dir, mut api) = books();
    let id = save_note(&mut api, "SZ/0002", sale(SEZ_UNIT, Some(27), "under_lut"));
    let v = json_of(&api, id);
    assert_eq!(v["TranDtls"]["SupTyp"], "SEZWOP");
    assert_eq!(v["ItemList"][0]["GstRt"], 18.0);
    assert_eq!(v["ItemList"][0]["IgstAmt"], 0.0);
    assert_eq!(v["ValDtls"]["TotInvVal"], 10_000.0);
}

// provenance: derived (module docs): the shipping bill, its date, the port and the country code
// written to ExpDtls as given (ShipBDt as dd/mm/yyyy, the schema's date format).
#[test]
fn the_shipping_bill_port_and_country_go_in_exp_dtls() {
    let (_dir, mut api) = books();
    let mut v = sale(OVERSEAS, None, "under_lut");
    for (k, val) in [
        ("export_shipping_bill_no", "1234567"),
        ("export_shipping_bill_date", "2026-10-07"),
        ("export_port_code", "INMAA1"),
        ("export_country_code", "US"),
    ] {
        v.rare.extra.insert(k.to_owned(), val.to_owned());
    }
    let id = save_note(&mut api, "EX/0003", v);
    let v = json_of(&api, id);
    assert_eq!(v["ExpDtls"]["ShipBNo"], "1234567");
    assert_eq!(v["ExpDtls"]["ShipBDt"], "07/10/2026");
    assert_eq!(v["ExpDtls"]["Port"], "INMAA1");
    assert_eq!(v["ExpDtls"]["CntCode"], "US");
}

// provenance: observed. The product takes an export's country from the party details
// (help.tallysolutions.com/generate-e-invoices-for-export-transactions/, read 2026-11-29), and the
// e-invoice system's Country Codes master lists "United Arab Emirates" as AE
// (einvoice1.gst.gov.in/Others/MasterCodes, read 2026-11-29); the sale carries no export key.
#[test]
fn the_country_comes_from_the_party() {
    let (_dir, mut api) = company_file();
    let mut buyer = foreign_buyer();
    if let Some(p) = buyer.party.as_mut() {
        p.address.country = "United Arab Emirates".to_owned();
    }
    ok(api.execute(Command::CreateLedger(buyer)));
    let id = save_note(&mut api, "EX/0009", sale(OVERSEAS, None, "under_lut"));
    let v = json_of(&api, id);
    assert_eq!(v["ExpDtls"]["CntCode"], "AE");
}

// provenance: observed. "United States" is not a name of the Country Codes master (it lists
// "United States of America"; einvoice1.gst.gov.in/Others/MasterCodes, read 2026-11-29), so it has
// no code and no CntCode is sent (optional in the schema); a code typed as the Country ("AE") is
// not a listed name either.
#[test]
fn a_country_named_in_words_sends_no_country_code() {
    let (_dir, mut api) = books();
    let id = save_note(&mut api, "EX/0010", sale(OVERSEAS, None, "under_lut"));
    let v = json_of(&api, id);
    assert!(v.get("ExpDtls").is_none(), "{v}");

    let (_dir, mut api) = company_file();
    let mut buyer = foreign_buyer();
    if let Some(p) = buyer.party.as_mut() {
        p.address.country = "AE".to_owned();
    }
    ok(api.execute(Command::CreateLedger(buyer)));
    let id = save_note(&mut api, "EX/0011", sale(OVERSEAS, None, "under_lut"));
    let v = json_of(&api, id);
    assert!(v.get("ExpDtls").is_none(), "{v}");
}

// provenance: derived (module docs): the shipping bill details go together, so a number with no
// date and port is refused, naming what is missing.
#[test]
fn a_shipping_bill_without_its_date_and_port_is_refused() {
    let (_dir, mut api) = books();
    let mut v = sale(OVERSEAS, None, "under_lut");
    v.rare
        .extra
        .insert("export_shipping_bill_no".to_owned(), "1234567".to_owned());
    let id = save_note(&mut api, "EX/0004", v);
    let why = refused(&api, id);
    assert!(why.contains("shipping bill"), "{why}");
    assert!(why.contains("port"), "{why}");
}

// provenance: derived: a shipping bill date that is not a date (yyyy-mm-dd) is refused, never
// dropped.
#[test]
fn an_unreadable_shipping_bill_date_is_refused() {
    let (_dir, mut api) = books();
    let mut v = sale(OVERSEAS, None, "under_lut");
    for (k, val) in [
        ("export_shipping_bill_no", "1234567"),
        ("export_shipping_bill_date", "7 Oct"),
        ("export_port_code", "INMAA1"),
    ] {
        v.rare.extra.insert(k.to_owned(), val.to_owned());
    }
    let id = save_note(&mut api, "EX/0005", v);
    let why = refused(&api, id);
    assert!(why.contains("7 Oct"), "{why}");
}

// provenance: derived: export details belong to an export only; on an SEZ supply they are
// refused rather than written.
#[test]
fn export_details_on_a_supply_to_an_sez_are_refused() {
    let (_dir, mut api) = books();
    let mut v = sale(SEZ_UNIT, Some(27), "under_lut");
    v.rare
        .extra
        .insert("export_country_code".to_owned(), "US".to_owned());
    let id = save_note(&mut api, "SZ/0003", v);
    let why = refused(&api, id);
    assert!(why.contains("export"), "{why}");
}

// provenance: derived: e-invoicing covers a supply for export (Notification 13/2020-Central Tax
// as amended, see `einvoice_scope.rs`), so once the IRN-less export maps, the report lists it as
// pending, not as missing information.
#[test]
fn the_report_lists_an_export_as_pending() {
    let (_dir, mut api) = books();
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 04 - 01))));
    save_note(&mut api, "EX/0006", sale(OVERSEAS, None, "under_lut"));
    let report = ok(api.einvoice_report(date!(2026 - 10 - 01), date!(2026 - 10 - 31)));
    let row = report.rows.iter().find(|r| r.number == "EX/0006").unwrap();
    assert_eq!(
        row.section,
        ledgerly_api::EInvoiceSection::Pending,
        "{}",
        row.detail
    );
}
