//! Shared S23 test company: a Karnataka company (29) with a Karnataka and a Maharashtra buyer, a
//! supplier, a ledger per tax head and a Widget item at 18 per cent; copied from
//! `s23_einvoice_notes.rs` so the IRN and e-way bill tests use the same books.

#![allow(dead_code, reason = "each test file uses part of the shared company")]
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

pub(crate) const COMPANY: &str = "29ABCDE1234F1Z";
pub(crate) const BUYER_GSTIN: &str = "27RSTUV3456W1Z";
pub(crate) const SUPPLIER_GSTIN: &str = "29LMNOP9012Q1Z";

pub(crate) const KA_BUYER: LedgerId = LedgerId(10);
pub(crate) const MH_BUYER: LedgerId = LedgerId(11);
pub(crate) const SUPPLIER: LedgerId = LedgerId(12);
pub(crate) const SALES: LedgerId = LedgerId(20);
pub(crate) const PURCHASE: LedgerId = LedgerId(21);
pub(crate) const CGST: LedgerId = LedgerId(30);
pub(crate) const SGST: LedgerId = LedgerId(31);
pub(crate) const IGST: LedgerId = LedgerId(32);
pub(crate) const ITEM: StockItemId = StockItemId(1);
pub(crate) const UNIT: UnitId = UnitId(1);
pub(crate) const MAIN: GodownId = GodownId(1);

pub(crate) fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

pub(crate) fn gstin_of(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

pub(crate) fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

pub(crate) fn vtype(base: BaseVoucherKind) -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

pub(crate) fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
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

pub(crate) fn party(
    id: LedgerId,
    name: &str,
    kind: ReservedGroup,
    gstin: &str,
    code: u8,
) -> Ledger {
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

pub(crate) fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

pub(crate) fn company() -> Company {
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
pub(crate) fn company_file() -> (tempfile::TempDir, Api) {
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

pub(crate) fn widget() -> StockItem {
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

pub(crate) fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// An accounting-invoice voucher dated 5 Oct 2026 (the sale and purchase ledgers carry no GST
/// classification here, so the taxable base of an accounting invoice is the classified ledger; the
/// helper classifies them through [`classify`] before use).
pub(crate) fn invoice(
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

/// Gives the Purchases ledger the Widget's GST classification (HSN 8501, taxable at 18 per cent),
/// as a purchase needs for its input credit to be worked out.
pub(crate) fn classify_purchases(api: &mut Api) {
    let mut purchases = plain(PURCHASE, "Purchases", ReservedGroup::PurchaseAccounts);
    purchases.gst = Some(ledgerly_model::GstClassification {
        hsn: Some(ledgerly_core::Hsn::parse("8501").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: None,
        reverse_charge: false,
    });
    ok(api.execute(Command::AlterLedger(purchases)));
}

/// Item invoice lines: `qty` Widgets, `amount` in paise, posted to `ledger`.
pub(crate) fn items(qty: i64, amount: i64, ledger: LedgerId) -> Vec<InventoryLine> {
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

pub(crate) fn note_of(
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
pub(crate) fn save_note(api: &mut Api, number: &str, draft: Voucher) -> VoucherId {
    let built = ok(api.invoice_gst(&draft));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(number.to_owned().into());
    let posted = ok(api.execute(Command::PostVoucher(v))).posted.unwrap();
    posted.id
}

/// The IRN the S23 tests record.
pub(crate) const IRN: &str = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";
/// The Karnataka buyer's GSTIN, first 14 characters.
pub(crate) const KA_BUYER_GSTIN: &str = "29FGHIJ5678K1Z";

/// base64url without padding, as a JWT segment is written (RFC 7515 section 2).
pub(crate) fn b64url(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let digits = chunk.len() + 1;
        for i in 0..digits {
            let idx = (n >> (18 - 6 * i)) & 63;
            out.push(char::from(A[idx as usize]));
        }
    }
    out
}

/// A signed QR code JWT in the IRP's shape, the signature a stand-in (it is not verified).
pub(crate) fn qr(doc_no: &str, total: &str) -> String {
    let data = format!(
        "{{\"SellerGstin\":\"{}\",\"BuyerGstin\":\"{}\",\"DocNo\":\"{doc_no}\",\"DocTyp\":\"INV\",\
         \"DocDt\":\"05/10/2026\",\"TotInvVal\":{total},\"ItemCnt\":1,\"MainHsnCode\":\"8501\",\
         \"Irn\":\"{IRN}\"}}",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let payload = serde_json::json!({ "data": data, "iss": "NIC" }).to_string();
    format!(
        "{}.{}.c2lnbmF0dXJl",
        b64url(br#"{"alg":"RS256","typ":"JWT"}"#),
        b64url(payload.as_bytes())
    )
}
