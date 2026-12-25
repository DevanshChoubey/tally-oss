//! Round s110: a company with two GSTINs has a return for each, from its own vouchers only.
//!
//! provenance: derived. CGST Act s.25(4): each registration of one person is a distinct person
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-21), so each has its
//! own outward tax and its own input credit. A supply is intra-State, CGST and SGST, when the
//! registration's State is the place of supply, and inter-State, IGST, otherwise (IGST Act s.7 and
//! s.8). Every figure is hand arithmetic at 18% (9% + 9%), written next to the case. The GSTINs
//! are made up, with valid check characters.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::borrow::Cow;

use ledgerly_core::{
    CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Qty, Rate,
    SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId,
};
use ledgerly_gst::compute::{TaxHeads, compute_voucher_tax};
use ledgerly_gst::gstr1::build_gstr1;
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, Gstr3bWorking, build_gstr3b};
use ledgerly_gst::itc_conditions::ReturnCycle;
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::registration::registration_books;
use ledgerly_gst::rule42_report::{Rule42Marks, rule42_month};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, Books, Company, EntityKind, Features,
    Group, GstClassification, GstHistory, GstRegistration, InventoryLine, Ledger, LedgerLine,
    Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod, PartyDetails, RegistrationType,
    RestartPeriod, StockItem, Taxability, Unit, UnitKind, ValuationMethod, Voucher, VoucherMode,
    VoucherStatus, VoucherType,
};
use time::macros::date;

const KA: u8 = 29;
const MH: u8 = 27;
const OWN_KA: &str = "29ABCDE1234F1ZW";
const OWN_MH: &str = "27ABCDE1234F1Z0";
const BUYER: &str = "29PQRST5678K1ZY";
const SELLER: &str = "29LMNOP4321C1ZT";

const SALES_TYPE: VoucherTypeId = VoucherTypeId(1);
const PURCHASE_TYPE: VoucherTypeId = VoucherTypeId(2);
const PAYMENT_TYPE: VoucherTypeId = VoucherTypeId(3);

const ITEM: StockItemId = StockItemId(1);
const CUSTOMER: LedgerId = LedgerId(11);
const SUPPLIER: LedgerId = LedgerId(12);
/// A party ledger that holds the company's own Maharashtra GSTIN.
const OUR_BRANCH: LedgerId = LedgerId(13);
const SALES18: LedgerId = LedgerId(20);
const PURCHASE18: LedgerId = LedgerId(22);
const BANK: LedgerId = LedgerId(30);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn january() -> Period {
    Period::new(date!(2026 - 01 - 01), date!(2026 - 01 - 31)).unwrap()
}

fn pack() -> RulePack {
    let blocked = |id: &str, prefix: &str| {
        format!(
            "[[entry]]\nid = \"itc.blocked.{id}\"\neffective_from = \"2017-07-01\"\n\
             legal_ref = \"fixture\"\n[entry.params]\nsection = \"17(5)\"\n\
             hsn_prefixes = \"{prefix}\"\n"
        )
    };
    let text = format!(
        "version = \"fixture-s110\"\n\
         [[entry]]\nid = \"slab.eighteen\"\neffective_from = \"2025-09-22\"\n\
         legal_ref = \"fixture: GST 2.0 slab\"\n[entry.params]\nigst_percent = \"18\"\n\
         cgst_percent = \"9\"\nsgst_percent = \"9\"\n{}{}{}",
        blocked("motor_vehicles", "8703"),
        blocked("vessels_aircraft", "8802"),
        blocked("food_beverages", "9963"),
    );
    load_pack(&text).unwrap()
}

fn registration(text: &str) -> GstRegistration {
    GstRegistration {
        gstin: gstin(text),
        state: gstin(text).state().unwrap(),
        effective_from: date!(2017 - 07 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    }
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Two States Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(KA),
        pan: None,
        registrations: vec![registration(OWN_KA), registration(OWN_MH)],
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

fn ledger(
    id: LedgerId,
    party: Option<(RegistrationType, u8, &str)>,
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
        party: party.map(|(registration, code, text)| PartyDetails {
            registration,
            gstin: Some(gstin(text)),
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
        gst,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn class(hsn: Option<&str>, taxability: Taxability, percent: Option<i64>) -> GstClassification {
    GstClassification {
        hsn: hsn.map(|h| Hsn::parse(h).unwrap()),
        taxability,
        rate_percent: percent.map(|p| Rate(Decimal::new(p, 0))),
        nature: None,
        reverse_charge: false,
    }
}

fn voucher_type(id: VoucherTypeId, name: &str, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.chars().take(3).collect(),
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

fn group_one() -> Group {
    Group {
        id: GroupId(1),
        name: "Group 1".to_owned(),
        aliases: vec![],
        parent: None,
        reserved: None,
        nature: None,
        affects_gross_profit: false,
        ineligible_itc: None,
        tally: None,
    }
}

fn voucher(id: u64, type_id: VoucherTypeId, mode: VoucherMode, on: Date) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id,
        number: Some(id.to_string().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode,
        party: None,
        place_of_supply: Some(state(KA)),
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

fn line(ledger: LedgerId, paise: i64, credit: bool) -> LedgerLine {
    let amount = Paise::new(paise);
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: if credit {
            SignedAmount::cr(amount)
        } else {
            SignedAmount::dr(amount)
        },
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

fn inv_line(paise: i64, ledger: LedgerId) -> InventoryLine {
    InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: ITEM,
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::new(paise, 2)),
        discount_percent: None,
        amount: Paise::new(paise),
        ledger: Some(ledger),
        godowns: vec![],
    }
}

fn masters() -> Masters {
    let mut m = Masters::default();
    m.groups.insert(GroupId(1), group_one());
    for (id, name, base) in [
        (SALES_TYPE, "Sales", BaseVoucherKind::Sales),
        (PURCHASE_TYPE, "Purchase", BaseVoucherKind::Purchase),
        (PAYMENT_TYPE, "Payment", BaseVoucherKind::Payment),
    ] {
        m.voucher_types.insert(id, voucher_type(id, name, base));
    }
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
            hsn: Some(Hsn::parse("847130").unwrap()),
            gst_history: vec![GstHistory {
                effective_from: date!(2025 - 09 - 22),
                taxability: Taxability::Taxable,
                rate_percent: Some(Rate(Decimal::new(18, 0))),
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
    for (id, text, code) in [
        (CUSTOMER, BUYER, KA),
        (SUPPLIER, SELLER, KA),
        (OUR_BRANCH, OWN_MH, MH),
    ] {
        let party = (RegistrationType::Regular, code, text);
        m.ledgers.insert(id, ledger(id, Some(party), None));
    }
    m.ledgers.insert(BANK, ledger(BANK, None, None));
    for (id, hsn) in [(SALES18, None), (PURCHASE18, Some("482010"))] {
        let gst = class(hsn, Taxability::Taxable, Some(18));
        m.ledgers.insert(id, ledger(id, None, Some(gst)));
    }
    m
}

/// A sale of one item to the Karnataka customer, supplied there.
fn sale(id: u64, number: &str, own: Option<&str>, paise: i64) -> Voucher {
    let mut v = Voucher {
        number: Some(number.to_owned().into()),
        party: Some(CUSTOMER),
        inventory_lines: vec![inv_line(paise, SALES18)].into(),
        ..voucher(
            id,
            SALES_TYPE,
            VoucherMode::ItemInvoice,
            date!(2026 - 01 - 15),
        )
    };
    v.rare.gst_registration = own.map(gstin);
    v
}

/// A purchase from the Karnataka supplier, received in `place`.
fn purchase(id: u64, own: Option<&str>, place: u8, paise: i64) -> Voucher {
    let mut v = Voucher {
        party: Some(SUPPLIER),
        place_of_supply: Some(state(place)),
        ledger_lines: vec![line(PURCHASE18, paise, false)].into(),
        ..voucher(
            id,
            PURCHASE_TYPE,
            VoucherMode::AccountingInvoice,
            date!(2026 - 01 - 16),
        )
    };
    v.rare.gst_registration = own.map(gstin);
    v
}

fn books_with(vouchers: Vec<Voucher>) -> Books {
    Books {
        company: company(),
        masters: masters(),
        vouchers: vouchers.into_iter().map(|v| (v.id, v)).collect(),
        postings: vec![].into(),
        stock_moves: vec![].into(),
    }
}

/// Karnataka sells 10,000.00 and buys 5,000.00; Maharashtra sells 20,000.00 and buys 3,000.00.
fn both() -> Books {
    books_with(vec![
        sale(1, "1", Some(OWN_KA), 1_000_000),
        sale(2, "1", Some(OWN_MH), 2_000_000),
        purchase(3, Some(OWN_KA), KA, 500_000),
        purchase(4, Some(OWN_MH), MH, 300_000),
    ])
}

fn working(books: &Books, own: &str) -> Gstr3bWorking {
    match build_gstr3b(books, &gstin(own), january(), &pack(), None).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The reason both returns of both registrations give.
fn refusal(books: &Books) -> String {
    let mut reasons = Vec::new();
    for own in [OWN_KA, OWN_MH] {
        match build_gstr3b(books, &gstin(own), january(), &pack(), None).unwrap() {
            Outcome::Unsupported(u) => reasons.push(u.reason),
            Outcome::Value(w) => panic!("GSTR-3B of {own}: {w:?}"),
        }
        match build_gstr1(books, &gstin(own), january(), &pack()).unwrap() {
            Outcome::Unsupported(u) => reasons.push(u.reason),
            Outcome::Value(w) => panic!("GSTR-1 of {own}: {w:?}"),
        }
    }
    reasons.dedup();
    assert_eq!(reasons.len(), 1, "one reason for all four: {reasons:?}");
    reasons.remove(0)
}

fn heads(integrated: i64, central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(integrated),
        central: Paise::new(central),
        state_ut: Paise::new(state_ut),
        cess: Paise::ZERO,
    }
}

#[test]
fn the_registration_decides_whether_a_sale_is_inter_state() {
    // The same sale, supplied in Karnataka: intra-State from the Karnataka registration,
    // inter-State from the Maharashtra one. The company's own State (Karnataka) decides neither.
    let b = both();
    let pack = pack();
    let Outcome::Value(rules) = pack.for_time_of_supply(date!(2026 - 01 - 15)) else {
        panic!("rules");
    };
    for (own, expected) in [(OWN_KA, TaxHeads::CgstSgst), (OWN_MH, TaxHeads::Igst)] {
        let v = sale(1, "1", Some(own), 1_000_000);
        match compute_voucher_tax(&v, &b.masters, &rules, &b.company).unwrap() {
            Outcome::Value(tax) => assert_eq!(tax.heads, expected, "{own}"),
            Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
    let v = sale(1, "1", None, 1_000_000);
    match compute_voucher_tax(&v, &b.masters, &rules, &b.company).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher 1 of"), "{u:?}"),
        Outcome::Value(tax) => panic!("{tax:?}"),
    }
}

#[test]
fn each_registration_has_its_own_outward_tax_and_credit() {
    let b = both();
    // Karnataka: 10,000.00 at 9% + 9% = 900.00 each; credit 5,000.00 at 9% + 9% = 450.00 each.
    let ka = working(&b, OWN_KA);
    assert_eq!(ka.outward_taxable_value, Paise::new(1_000_000));
    assert_eq!(ka.outward_tax, heads(0, 90_000, 90_000));
    assert_eq!(ka.itc_all_other, heads(0, 45_000, 45_000));
    // Maharashtra, supplied in Karnataka: 20,000.00 at 18% = 3,600.00 IGST; credit from a
    // Karnataka supplier 3,000.00 at 18% = 540.00 IGST.
    let mh = working(&b, OWN_MH);
    assert_eq!(mh.outward_taxable_value, Paise::new(2_000_000));
    assert_eq!(mh.outward_tax, heads(360_000, 0, 0));
    assert_eq!(mh.itc_all_other, heads(54_000, 0, 0));
}

#[test]
fn both_registrations_report_their_own_invoice_1() {
    let b = both();
    for (own, id, taxable) in [(OWN_KA, 1, 1_000_000), (OWN_MH, 2, 2_000_000)] {
        let Outcome::Value((gstr1, buckets)) =
            build_gstr1(&b, &gstin(own), january(), &pack()).unwrap()
        else {
            panic!("a value");
        };
        assert_eq!(gstr1.gstin, gstin(own));
        assert_eq!(gstr1.b2b.len(), 1, "{own}: {buckets:?}");
        let invoices = &gstr1.b2b[0].invoices;
        assert_eq!(invoices.len(), 1);
        assert_eq!(invoices[0].num, "1");
        assert_eq!(invoices[0].items[0].taxable, Paise::new(taxable));
        assert!(buckets.iter().any(|b| b.voucher == VoucherId(id)));
        let sales = buckets
            .iter()
            .filter(|b| b.voucher.0 <= 2 && b.voucher != VoucherId(id));
        assert_eq!(sales.count(), 0, "the other's sale is not listed");
    }
}

#[test]
fn a_registration_alone_gives_the_same_figures_as_among_two() {
    // The Karnataka vouchers in a company that holds only that GSTIN, recorded or not.
    let expected = working(&both(), OWN_KA);
    for own in [Some(OWN_KA), None] {
        let mut b = books_with(vec![
            sale(1, "1", own, 1_000_000),
            purchase(3, own, KA, 500_000),
        ]);
        b.company.registrations = vec![registration(OWN_KA)];
        assert_eq!(working(&b, OWN_KA), expected);
        let view = registration_books(&b, &gstin(OWN_KA)).unwrap();
        assert!(
            matches!(view, Outcome::Value(Cow::Borrowed(_))),
            "one GSTIN: the books themselves"
        );
    }
}

#[test]
fn a_voucher_that_records_none_is_named_whatever_its_month() {
    for on in [date!(2026 - 01 - 20), date!(2025 - 06 - 20)] {
        let mut old = purchase(5, None, KA, 100_000);
        old.date = on;
        let mut b = both();
        b.vouchers.insert(old.id, old);
        let reason = refusal(&b);
        assert!(reason.contains("voucher 5 of"), "{reason}");
        assert!(reason.contains("several GSTINs"), "{reason}");
    }
}

#[test]
fn an_optional_voucher_and_an_ordinary_payment_need_none() {
    let mut b = both();
    let mut optional = sale(5, "9", None, 700_000);
    optional.status = VoucherStatus::Optional;
    let payment = Voucher {
        ledger_lines: vec![line(SUPPLIER, 590_000, false), line(BANK, 590_000, true)].into(),
        ..voucher(
            6,
            PAYMENT_TYPE,
            VoucherMode::AsVoucher,
            date!(2026 - 01 - 20),
        )
    };
    for v in [optional, payment] {
        b.vouchers.insert(v.id, v);
    }
    for own in [OWN_KA, OWN_MH] {
        assert_eq!(
            working(&b, own).outward_tax,
            working(&both(), own).outward_tax
        );
        let Outcome::Value(view) = registration_books(&b, &gstin(own)).unwrap() else {
            panic!("a value");
        };
        assert!(
            view.vouchers.get(&VoucherId(6)).is_some(),
            "the 180-day rule needs the payment in {own}"
        );
    }
}

#[test]
fn a_supply_between_the_companys_own_registrations_is_refused_by_name() {
    let mut transfer = sale(5, "2", Some(OWN_KA), 100_000);
    transfer.party = Some(OUR_BRANCH);
    let mut b = both();
    b.vouchers.insert(transfer.id, transfer);
    let reason = refusal(&b);
    assert!(reason.contains("voucher 2 of"), "{reason}");
    assert!(reason.contains("Schedule I para 2"), "{reason}");
}

#[test]
fn a_bill_used_by_two_registrations_is_refused_naming_both() {
    let with_bill = |mut v: Voucher, kind| {
        let mut party = line(SUPPLIER, 590_000, true);
        party.bills = vec![BillAllocation {
            kind,
            name: "B-7".to_owned(),
            amount: SignedAmount::cr(Paise::new(590_000)),
            due_date: None,
            credit_days: None,
        }]
        .into();
        v.ledger_lines = vec![line(PURCHASE18, 500_000, false), party].into();
        v
    };
    let b = books_with(vec![
        with_bill(purchase(3, Some(OWN_KA), KA, 500_000), BillRefKind::New),
        with_bill(purchase(4, Some(OWN_MH), MH, 500_000), BillRefKind::Against),
    ]);
    let reason = refusal(&b);
    for part in ["B-7", OWN_KA, OWN_MH] {
        assert!(reason.contains(part), "{part}: {reason}");
    }
}

// Changed in round s111: it asserted a refusal, as the working and the marks were kept for the
// company. Both are each GSTIN's now (CGST Act s.25(4)).
// provenance: derived. Rule 42(1) reads the input tax and the "total turnover in the State" of the
// registered person: Karnataka bought 5,000.00 at 9% + 9% (450.00 each) and sold 10,000.00;
// Maharashtra bought 3,000.00 at 18% IGST (540.00) and sold 20,000.00. Neither has exempt turnover,
// so D1 = (0 / F) x C2 = 0, D2 = 0 and nothing is reversed.
#[test]
fn the_rule_42_working_is_of_one_gstin() {
    for (own, credit, turnover) in [
        (OWN_KA, heads(0, 45_000, 45_000), 1_000_000),
        (OWN_MH, heads(54_000, 0, 0), 2_000_000),
    ] {
        let out = rule42_month(
            &both(),
            &gstin(own),
            january(),
            Some(ReturnCycle::Monthly),
            &pack(),
            Rule42Marks::default(),
        )
        .unwrap();
        match out {
            Outcome::Value(w) => {
                assert_eq!(w.total, credit, "{own}");
                assert_eq!(w.total_turnover, Paise::new(turnover), "{own}");
                assert_eq!(w.exempt_turnover, Paise::ZERO, "{own}");
                assert_eq!(w.to_reverse, Gstr3bTaxAmounts::default(), "{own}");
            }
            Outcome::Unsupported(u) => panic!("{own}: {u:?}"),
        }
    }
}
