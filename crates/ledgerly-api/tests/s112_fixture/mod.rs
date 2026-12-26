//! A fictional registered company in Karnataka and its suppliers, shared by the s112 bill tests.
//! Every name and GSTIN is invented; the check characters are computed by `ledgerly-core`.

#![allow(
    dead_code,
    unreachable_pub,
    reason = "each test file uses part of the fixture"
)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::{Debug, Write as _};

use ledgerly_api::{
    AiTier, Api, ApiError, BillCheck, BillEdits, BillRead, Command, DraftCheck, DraftEdits,
    FixedAnswers, OcrLine, OcrOutput, Proposal, VoucherDraft,
};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, Decimal, EventSeq, GroupId, Gstin, Hsn, LedgerId, Outcome,
    Paise, Rate, SignedAmount, StateCode, StockItemId, UnitId, Unsupported, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, BillWiseConfig, Company, EntityKind, Features, GstClassification, GstHistory,
    GstRegistration, Ledger, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    ReservedLedger, StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit, UnitKind,
    ValuationMethod, Voucher,
};
use sha2::{Digest, Sha256};
use time::macros::{date, datetime};

pub const COMPANY: &str = "29ABCDE1234F1Z";
pub const COMPANY_MH: &str = "27ABCDE1234F1Z";
pub const LOCAL_GSTIN: &str = "29LMNOP9012Q1Z";
pub const DELHI_GSTIN: &str = "07RSTUV3456W1Z";
pub const COMPOSITION_GSTIN: &str = "29GHIJK5678L1Z";
pub const SEZ_GSTIN: &str = "29MNOPQ6789R1Z";

/// Karnataka, regular, kept bill by bill with 30 days.
pub const LOCAL: LedgerId = LedgerId(10);
/// Delhi, regular, kept bill by bill with 45 days.
pub const DELHI: LedgerId = LedgerId(11);
pub const COMPOSITION: LedgerId = LedgerId(12);
pub const UNREGISTERED: LedgerId = LedgerId(13);
pub const SEZ: LedgerId = LedgerId(14);
/// State Maharashtra with a Delhi GSTIN.
pub const DISAGREES: LedgerId = LedgerId(15);
/// A second ledger with the Karnataka supplier's GSTIN.
pub const LOCAL_AGAIN: LedgerId = LedgerId(16);
/// Purchases of goods at 18 per cent.
pub const PURCHASES: LedgerId = LedgerId(20);
/// Goods transport (SAC 996791) at 5 per cent, not marked for reverse charge.
pub const FREIGHT: LedgerId = LedgerId(21);
pub const CGST: LedgerId = LedgerId(30);
pub const SGST: LedgerId = LedgerId(31);
pub const IGST: LedgerId = LedgerId(32);
pub const ROUND_OFF: LedgerId = LedgerId(33);
pub const LAMP: StockItemId = StockItemId(1);
pub const CABLE: StockItemId = StockItemId(2);
pub const PCS: UnitId = UnitId(1);
pub const MTR: UnitId = UnitId(2);

pub fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

pub fn gstin_of(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

pub fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other @ (Ok(Outcome::Unsupported(_)) | Err(_)) => panic!("expected a value, got {other:?}"),
    }
}

pub fn plain(id: LedgerId, name: &str, kind: ReservedGroup) -> Ledger {
    let group: GroupId = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id;
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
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

pub fn supplier(
    id: LedgerId,
    name: &str,
    registration: RegistrationType,
    gstin: Option<&str>,
    code: u8,
    days: Option<u32>,
) -> Ledger {
    Ledger {
        bill_wise: days.map(|d| BillWiseConfig {
            default_credit_days: Some(d),
        }),
        party: Some(PartyDetails {
            registration,
            gstin: gstin.map(gstin_of),
            pan: None,
            state: Some(state(code)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(id, name, ReservedGroup::SundryCreditors)
    }
}

pub fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    Ledger {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        ..plain(id, name, ReservedGroup::DutiesAndTaxes)
    }
}

pub fn registration(first14: &str, code: u8) -> GstRegistration {
    GstRegistration {
        gstin: gstin_of(first14),
        state: state(code),
        effective_from: date!(2017 - 07 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    }
}

pub fn company(gst: bool) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Lights".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(29),
        pan: None,
        registrations: if gst {
            vec![registration(COMPANY, 29)]
        } else {
            Vec::new()
        },
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn rated(ledger: Ledger, hsn: &str, percent: i64) -> Ledger {
    Ledger {
        gst: Some(GstClassification {
            hsn: Some(Hsn::parse(hsn).unwrap()),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(percent))),
            nature: None,
            reverse_charge: false,
        }),
        ..ledger
    }
}

pub fn stock_item(id: StockItemId, name: &str, unit: UnitId, hsn: &str) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: None,
        unit,
        alt_unit: None,
        hsn: Some(Hsn::parse(hsn).unwrap()),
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

fn unit(id: UnitId, symbol: &str, formal: &str, decimals: u8, uqc: &str) -> Unit {
    Unit {
        id,
        symbol: symbol.to_owned(),
        formal_name: formal.to_owned(),
        decimals,
        kind: UnitKind::Simple,
        uqc: Some(uqc.to_owned()),
        tally: None,
    }
}

/// The company's file, dated 21 November 2026, with the assistant on the computer.
pub fn books(gst: bool) -> (tempfile::TempDir, Api) {
    books_of(&company(gst))
}

pub fn books_of(company: &Company) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = Api::create(
        &dir.path().join("company.ledgerly"),
        company,
        Clock::Fixed(datetime!(2026-11-21 10:00 UTC)),
    )
    .unwrap();
    let regular = RegistrationType::Regular;
    let mut rounding = plain(ROUND_OFF, "Round Off", ReservedGroup::IndirectExpenses);
    rounding.reserved = Some(ReservedLedger::InvoiceRounding);
    let purchases = plain(PURCHASES, "Purchases", ReservedGroup::PurchaseAccounts);
    let freight = plain(FREIGHT, "Freight Inward", ReservedGroup::DirectExpenses);
    for l in [
        supplier(
            LOCAL,
            "Tungabhadra Electricals",
            regular,
            Some(LOCAL_GSTIN),
            29,
            Some(30),
        ),
        supplier(
            DELHI,
            "Yamuna Lights",
            regular,
            Some(DELHI_GSTIN),
            7,
            Some(45),
        ),
        supplier(
            COMPOSITION,
            "Kabini Stores",
            RegistrationType::Composition,
            Some(COMPOSITION_GSTIN),
            29,
            None,
        ),
        supplier(
            UNREGISTERED,
            "Arkavathi Repairs",
            RegistrationType::Unregistered,
            None,
            29,
            None,
        ),
        supplier(
            SEZ,
            "Hemavathi Zone Exports",
            RegistrationType::Sez,
            Some(SEZ_GSTIN),
            29,
            None,
        ),
        rated(purchases, "940511", 18),
        rated(freight, "996791", 5),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
        tax(IGST, "IGST", TaxLedgerKind::Igst),
        rounding,
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    ok(api.execute(Command::CreateUnit(unit(PCS, "pcs", "Pieces", 0, "PCS"))));
    ok(api.execute(Command::CreateUnit(unit(MTR, "mtr", "Metres", 2, "MTR"))));
    ok(api.execute(Command::CreateStockItem(stock_item(
        LAMP,
        "LED Lamp 9W",
        PCS,
        "940511",
    ))));
    ok(api.execute(Command::CreateStockItem(stock_item(
        CABLE,
        "Copper Cable",
        MTR,
        "854449",
    ))));
    api.set_ai_tier(AiTier::Local).unwrap();
    (dir, api)
}

/// One bill as an image and the lines its reader returns.
pub fn image_of(lines: &[&str]) -> (Vec<u8>, OcrOutput) {
    let bytes = lines.join("\n").into_bytes();
    let doc_hash = Sha256::digest(&bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        });
    let lines = lines
        .iter()
        .zip(1_u32..)
        .map(|(text, n)| OcrLine {
            tilt_permille: None,
            page: 1,
            text: (*text).to_owned(),
            bbox: [40, n * 20, 400, 18],
            confidence_permille: 940,
        })
        .collect();
    (bytes, OcrOutput { doc_hash, lines })
}

/// Reads a bill printed with `lines` and gives the stored draft.
pub fn read_bill(api: &mut Api, lines: &[&str]) -> (EventSeq, VoucherDraft) {
    let (bytes, ocr) = image_of(lines);
    api.attach_assistant(Box::new(FixedAnswers::new().with_document(ocr)));
    let read = api
        .read_bill_photo(&bytes, "bill.png", &CancelToken::new())
        .unwrap();
    let BillRead::Drafted { id, proposal, .. } = read else {
        panic!("expected a draft, got {read:?}");
    };
    let Proposal::VoucherDraft(draft) = proposal else {
        panic!("expected a voucher draft");
    };
    (id, *draft)
}

/// The place of supply given and line 0 on `ledger`.
pub fn given(place: u8, ledger: LedgerId) -> DraftEdits {
    DraftEdits {
        place_of_supply: Some(state(place)),
        line_ledgers: vec![(0, ledger)],
        ..DraftEdits::default()
    }
}

/// `edits` with more of the bill's own answers.
pub fn also(edits: DraftEdits, bill: BillEdits) -> DraftEdits {
    DraftEdits { bill, ..edits }
}

pub fn voucher_of(check: &Outcome<DraftCheck>) -> &Voucher {
    match check {
        Outcome::Value(DraftCheck::Ok(v)) => v,
        other @ (Outcome::Value(_) | Outcome::Unsupported(_)) => {
            panic!("expected a voucher, got {other:?}")
        }
    }
}

pub fn blocked(check: &BillCheck) -> (&str, &str) {
    match &check.outcome {
        Outcome::Value(DraftCheck::Blocked { field, reason }) => (field, reason),
        other @ (Outcome::Value(_) | Outcome::Unsupported(_)) => {
            panic!("expected a block, got {other:?}")
        }
    }
}

pub fn unsupported(check: &BillCheck) -> &Unsupported {
    match &check.outcome {
        Outcome::Unsupported(u) => u,
        other @ Outcome::Value(_) => panic!("expected Unsupported, got {other:?}"),
    }
}

/// Ledger, side and amount of each line.
pub fn lines_of(v: &Voucher) -> Vec<(LedgerId, SignedAmount)> {
    v.ledger_lines
        .iter()
        .map(|l| (l.ledger, l.amount))
        .collect()
}

pub fn dr(paise: i64) -> SignedAmount {
    SignedAmount::dr(Paise::new(paise))
}

pub fn cr(paise: i64) -> SignedAmount {
    SignedAmount::cr(Paise::new(paise))
}
