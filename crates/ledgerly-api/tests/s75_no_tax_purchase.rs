//! S75: purchases from a composition supplier and from an unregistered shop are entered, posted and
//! worked into GSTR-3B table 5 by the engine.
//!
//! Provenance: `derived`. CGST Act s.10(4): a composition taxpayer "shall not collect any tax from
//! the recipient on supplies made by him" (cbic-gst.gov.in, read 2026-12-20); GSTR-3B table 5 row (a)
//! "From suppliers under composition scheme, Supplies exempt from tax and Nil rated supplies"
//! (tutorial.gst.gov.in, read 2026-12-20). The company and both suppliers are in Maharashtra (27),
//! so the purchases are intra-State.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command, NoTaxSupplier};
use ledgerly_core::{
    Clock, CompanyId, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, GstClassification, GstRegistration,
    Ledger, LedgerLine, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    Taxability, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

/// A fictional Maharashtra GSTIN with a valid check character.
const GSTIN: &str = "27ABCDE1234F1Z0";
const COMPOSITION: LedgerId = LedgerId(10);
const UNREGISTERED: LedgerId = LedgerId(11);
const PURCHASES: LedgerId = LedgerId(20);

fn state() -> StateCode {
    StateCode::new(27).unwrap()
}

fn gstin() -> Gstin {
    Gstin::parse(GSTIN).unwrap()
}

fn group_id(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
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

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group_id(group)),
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

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin(),
            state: state(),
            effective_from: date!(2026 - 04 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Proprietorship,
        features: Features {
            gst: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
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

fn purchase(id: u64, party: LedgerId, paise: i64) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: vtype(BaseVoucherKind::Purchase),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 11 - 10),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state()),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![line(PURCHASES, SignedAmount::dr(Paise::new(paise)))].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn company_file() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&path, &company(), clock).unwrap();
    let mut ledgers = Vec::new();
    for (id, name, registration) in [
        (
            COMPOSITION,
            "Composition Stores",
            RegistrationType::Composition,
        ),
        (UNREGISTERED, "Local Shop", RegistrationType::Unregistered),
    ] {
        let mut l = ledger(id, name, ReservedGroup::SundryCreditors);
        l.party = Some(PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: Some(state()),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        });
        ledgers.push(l);
    }
    let mut purchases = ledger(PURCHASES, "Purchases", ReservedGroup::PurchaseAccounts);
    purchases.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("482010").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: None,
        reverse_charge: false,
    });
    ledgers.push(purchases);
    for l in ledgers {
        assert!(matches!(
            api.execute(Command::CreateLedger(l)),
            Ok(Outcome::Value(_))
        ));
    }
    (dir, api)
}

#[test]
fn a_purchase_from_each_kind_of_supplier_is_entered_posted_and_balances() {
    // provenance: derived — 10,000.00 of paper (HSN 482010, in no reverse-charge class) bought
    // with no tax: the invoice total is the taxable value, 10,000.00; the engine's lines are
    // Dr Purchases 10,000.00 and Cr supplier 10,000.00, so Dr = Cr; no tax line is posted and the
    // credit is nil. GSTR-3B for November 2026 has table 5 row (a) intra-State 10,000.00 from the
    // composition supplier alone (the unregistered shop's taxable purchase is in no row), and no
    // 4(A)(5) credit.
    let (_dir, mut api) = company_file();
    for (id, party, kind) in [
        (1, COMPOSITION, NoTaxSupplier::Composition),
        (2, UNREGISTERED, NoTaxSupplier::Unregistered),
    ] {
        let mut v = purchase(id, party, 1_000_000);
        let gst = match api.invoice_gst(&v).unwrap() {
            Outcome::Value(gst) => gst,
            Outcome::Unsupported(u) => panic!("the purchase from {kind:?} was not computed: {u:?}"),
        };
        assert_eq!(gst.no_tax, Some(kind));
        assert_eq!(gst.invoice_total, Paise::new(1_000_000));
        assert_eq!(gst.stored.lines.len(), 0);
        let dr: i64 = gst
            .ledger_lines
            .iter()
            .filter(|l| l.amount.side == ledgerly_core::DrCr::Dr)
            .map(|l| l.amount.amount.get())
            .sum();
        let cr: i64 = gst
            .ledger_lines
            .iter()
            .filter(|l| l.amount.side == ledgerly_core::DrCr::Cr)
            .map(|l| l.amount.amount.get())
            .sum();
        assert_eq!((dr, cr), (1_000_000, 1_000_000));
        v.ledger_lines = gst.ledger_lines.into();
        v.gst = Some(Box::new(gst.stored));
        let posted = api.execute(Command::PostVoucher(v));
        assert!(matches!(posted, Ok(Outcome::Value(_))), "{posted:?}");
    }
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let Outcome::Value(w) = api.gstr3b(&gstin(), november).unwrap() else {
        panic!("GSTR-3B was not worked out")
    };
    assert_eq!(
        w.inward_exempt.exempt_nil_composition.intra_state,
        Paise::new(1_000_000)
    );
    assert_eq!(
        w.inward_exempt.exempt_nil_composition.inter_state,
        Paise::ZERO
    );
    assert_eq!(w.itc_all_other.central, Paise::ZERO);
}
