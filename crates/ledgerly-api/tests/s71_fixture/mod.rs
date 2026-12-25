//! Shared round s71 test company: a Karnataka company (29) with an unregistered transporter, a
//! registered carrier, a GTA freight ledger under reverse charge and a bank, and helpers that post
//! the reverse-charge purchase and its payment; copied from `s68_rcm_documents.rs`.

#![allow(dead_code, reason = "each test file uses part of the shared company")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, PageItem, PrintedDocument};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, DrCr, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Company, EntityKind,
    Features, GstClassification, GstRegistration, Ledger, LedgerLine, NegativeStockPolicy,
    PartyDetails, RegistrationType, ReservedGroup, Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

pub(crate) const COMPANY: &str = "29ABCDE1234F1Z";
pub(crate) const SUPPLIER_GSTIN: &str = "29LMNOP9012Q1Z";
pub(crate) const TRANSPORTER: LedgerId = LedgerId(40);
pub(crate) const NO_ADDRESS: LedgerId = LedgerId(44);
pub(crate) const REGISTERED: LedgerId = LedgerId(45);
pub(crate) const GTA: LedgerId = LedgerId(41);
pub(crate) const BANK: LedgerId = LedgerId(50);
pub(crate) const RECEIPT: Date = date!(2026 - 10 - 05);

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

pub(crate) fn address() -> Address {
    Address {
        lines: vec!["12 Main Road".to_owned(), "Bengaluru".to_owned()],
        pincode: Some("560001".to_owned()),
        state: Some(state(29)),
        country: String::new(),
    }
}

pub(crate) fn supplier(
    id: LedgerId,
    name: &str,
    registration: RegistrationType,
    gstin: Option<&str>,
    address: Address,
) -> Ledger {
    Ledger {
        bill_wise: Some(BillWiseConfig {
            default_credit_days: None,
        }),
        party: Some(PartyDetails {
            registration,
            gstin: gstin.map(gstin_of),
            pan: None,
            state: Some(state(29)),
            address,
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(id, name, ReservedGroup::SundryCreditors)
    }
}

pub(crate) fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: address(),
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

pub(crate) fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other @ (Ok(Outcome::Unsupported(_)) | Err(_)) => panic!("expected a value, got {other:?}"),
    }
}

pub(crate) fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other @ (Ok(Outcome::Value(_)) | Err(_)) => panic!("expected a refusal, got {other:?}"),
    }
}

pub(crate) fn line(ledger: LedgerId, side: DrCr, paise: i64) -> LedgerLine {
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

pub(crate) fn bill(kind: BillRefKind, name: &str, side: DrCr, paise: i64) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount {
            amount: Paise::new(paise),
            side,
        },
    }
}

pub(crate) fn books() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let ledgers = vec![
        supplier(
            TRANSPORTER,
            "Road Transporter",
            RegistrationType::Unregistered,
            None,
            address(),
        ),
        supplier(
            NO_ADDRESS,
            "Nameless Carrier",
            RegistrationType::Unregistered,
            None,
            Address::default(),
        ),
        supplier(
            REGISTERED,
            "Registered Carrier",
            RegistrationType::Regular,
            Some(SUPPLIER_GSTIN),
            address(),
        ),
        Ledger {
            gst: Some(GstClassification {
                hsn: Some(Hsn::parse("996791").unwrap()),
                taxability: Taxability::Taxable,
                rate_percent: Some(Rate(Decimal::from(5))),
                nature: None,
                reverse_charge: true,
            }),
            ..plain(GTA, "GTA freight", ReservedGroup::PurchaseAccounts)
        },
        plain(BANK, "Bank", ReservedGroup::BankAccounts),
    ];
    for l in ledgers {
        ok(api.execute(Command::CreateLedger(l)));
    }
    (dir, api)
}

/// A reverse-charge GTA purchase of 10,000.00 from `party`, supplied 5 Oct 2026, opening bill
/// `bill_name`, posted as voucher `id` with `status`.
pub(crate) fn post_purchase(
    api: &mut Api,
    id: u64,
    party: LedgerId,
    bill_name: &str,
    status: VoucherStatus,
) -> VoucherId {
    post_purchase_of(api, id, party, bill_name, status, 1_000_000, false)
}

/// As [`post_purchase`] for `paise`, altering voucher `id` when `alter` is set.
pub(crate) fn post_purchase_of(
    api: &mut Api,
    id: u64,
    party: LedgerId,
    bill_name: &str,
    status: VoucherStatus,
    paise: i64,
    alter: bool,
) -> VoucherId {
    let mut v = Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Purchase),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: RECEIPT,
        status,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(29)),
        reverse_charge: true,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(GTA, DrCr::Dr, paise)].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    if alter {
        // A numbered voucher keeps its number when it is altered.
        let stored = ok(api.books());
        v.number
            .clone_from(&stored.vouchers.get(&v.id).unwrap().number);
    }
    v.rare.supply_date = Some(RECEIPT);
    let gst = ok(api.invoice_gst(&v));
    let mut lines = gst.ledger_lines;
    lines[0].bills = vec![bill(BillRefKind::New, bill_name, DrCr::Cr, paise)].into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(gst.stored));
    let command = if alter {
        Command::AlterVoucher(v)
    } else {
        Command::PostVoucher(v)
    };
    let _ = ok(api.execute(command));
    VoucherId(id)
}

/// A payment of `paise` to `party` on 25 Oct 2026 carrying `bills` on the party line.
pub(crate) fn post_payment(
    api: &mut Api,
    id: u64,
    party: LedgerId,
    paise: i64,
    bills: Vec<BillAllocation>,
) -> VoucherId {
    let v = payment_entry(id, party, paise, bills);
    let _ = ok(api.execute(Command::PostVoucher(v)));
    VoucherId(id)
}

/// The payment [`post_payment`] posts, not posted.
pub(crate) fn payment_entry(
    id: u64,
    party: LedgerId,
    paise: i64,
    bills: Vec<BillAllocation>,
) -> Voucher {
    let mut party_line = line(party, DrCr::Dr, paise);
    party_line.bills = bills.into();
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Payment),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 10 - 25),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![party_line, line(BANK, DrCr::Cr, paise)].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

pub(crate) fn text(doc: &PrintedDocument) -> String {
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.as_str()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

pub(crate) fn setup() -> ledgerly_api::PrintSetup {
    ledgerly_api::PrintSetup::default()
}
