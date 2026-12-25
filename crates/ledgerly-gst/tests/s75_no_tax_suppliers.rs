//! S75 tests: purchases from suppliers that charge no GST (a composition dealer's bill of supply,
//! an unregistered shop), in GSTR-3B and in voucher tax.
//!
//! Provenance: `derived`. CGST Act s.10(4): a composition taxpayer "shall not collect any tax from
//! the recipient on supplies made by him" (cbic-gst.gov.in, read 2026-12-20), so the purchase has
//! no tax and no input credit. GSTR-3B table 5 row (a) is "From suppliers under composition
//! scheme, Supplies exempt from tax and Nil rated supplies" and row (b) "Supplies which are not
//! covered under GST Act", each inter-State and intra-State (tutorial.gst.gov.in "Create and
//! Submit GSTR-3B", read 2026-12-20). The recipient is in Karnataka (29); a supply is intra-State
//! when the supplier's State is the place of supply, inter-State otherwise (IGST Act s.7, s.8).
//! Reverse charge: the classes of `packs/rcm.toml` (13/2017-CT(R)); HSN 482010 (paper) is in none.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Rate,
    SignedAmount, StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_gst::compute::{GstBreakup, TaxHeads, compute_voucher_tax};
use ledgerly_gst::gstr3b::{
    Gstr3bTaxAmounts, InterIntra, InwardExemptSupplies, InwardReverseCharge, build_gstr3b,
};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, Group, GstClassification,
    GstRegistration, Ledger, LedgerLine, Masters, NegativeStockPolicy, NumberingConfig,
    NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, TaxDetails, TaxLedgerKind,
    Taxability, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const SLABS: &str = include_str!("../packs/rates-slabs.toml");
const RULES: &str = include_str!("../packs/gstr-rules.toml");
const RCM: &str = include_str!("../packs/rcm.toml");

const KARNATAKA: u8 = 29;

const GTA: LedgerId = LedgerId(20);
const LEGAL: LedgerId = LedgerId(21);
const CAB: LedgerId = LedgerId(23);
const PAPER: LedgerId = LedgerId(27);
const EXEMPT: LedgerId = LedgerId(28);
const COMP_KA: LedgerId = LedgerId(32);
const COMP_MH: LedgerId = LedgerId(33);
const MAHARASHTRA: u8 = 27;
const UNREG: LedgerId = LedgerId(30);
const UNREG_MH: LedgerId = LedgerId(34);
const REG: LedgerId = LedgerId(31);
const CGST_IN: LedgerId = LedgerId(40);
const SGST_IN: LedgerId = LedgerId(41);

fn pack() -> RulePack {
    load_pack(SLABS)
        .unwrap()
        .merge(&load_pack(RULES).unwrap())
        .unwrap()
        .merge(&load_pack(RCM).unwrap())
        .unwrap()
}

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin() -> Gstin {
    // Fictional GSTIN from ledgerly-core's test vectors.
    Gstin::parse("29ABCDE1234F1ZW").unwrap()
}

fn january() -> Period {
    Period::new(date!(2026 - 01 - 01), date!(2026 - 01 - 31)).unwrap()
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
            gstin: gstin(),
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
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn ledger(id: LedgerId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Ledger {}", id.0),
        aliases: vec![],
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

fn classified(id: LedgerId, code: &str, percent: i64) -> Ledger {
    let mut l = ledger(id);
    l.gst = Some(GstClassification {
        hsn: Some(Hsn::parse(code).unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::new(percent, 0))),
        nature: None,
        reverse_charge: false,
    });
    l
}

fn exempt(id: LedgerId) -> Ledger {
    let mut l = ledger(id);
    l.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("0101").unwrap()),
        taxability: Taxability::Exempt,
        rate_percent: None,
        nature: None,
        reverse_charge: false,
    });
    l
}

fn group() -> Group {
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

fn masters() -> Masters {
    let mut m = Masters::default();
    m.groups.insert(GroupId(1), group());
    m.voucher_types.insert(
        VoucherTypeId(1),
        VoucherType {
            id: VoucherTypeId(1),
            name: "Purchase".to_owned(),
            base: BaseVoucherKind::Purchase,
            abbreviation: "Pur".to_owned(),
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
        },
    );
    for l in [
        classified(GTA, "996791", 5),
        classified(LEGAL, "998212", 18),
        classified(CAB, "996601", 5),
        classified(PAPER, "482010", 18),
        exempt(EXEMPT),
    ] {
        m.ledgers.insert(l.id, l);
    }
    for (id, registration, at) in [
        (UNREG, RegistrationType::Unregistered, KARNATAKA),
        (UNREG_MH, RegistrationType::Unregistered, MAHARASHTRA),
        (REG, RegistrationType::Regular, KARNATAKA),
        (COMP_KA, RegistrationType::Composition, KARNATAKA),
        (COMP_MH, RegistrationType::Composition, MAHARASHTRA),
    ] {
        let mut l = ledger(id);
        l.party = Some(PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: Some(state(at)),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        });
        m.ledgers.insert(id, l);
    }
    for (id, kind) in [
        (CGST_IN, TaxLedgerKind::Cgst),
        (SGST_IN, TaxLedgerKind::Sgst),
    ] {
        let mut l = ledger(id);
        l.tax = Some(TaxDetails {
            kind,
            rate_percent: None,
        });
        m.ledgers.insert(id, l);
    }
    m
}

fn line(ledger: LedgerId, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount::dr(Paise::new(paise)),
        bills: vec![].into(),
        cost: vec![].into(),
    }
}

/// An accounting-invoice purchase dated `on`, supplied (time of supply) on `supplied`.
fn purchase(
    id: u64,
    on: Date,
    supplied: Option<Date>,
    party: LedgerId,
    lines: Vec<LedgerLine>,
    marked: bool,
) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: VoucherTypeId(1),
        number: Some(id.to_string().into()),
        rare: ledgerly_model::RareFields {
            supply_date: supplied,
            ..ledgerly_model::RareFields::EMPTY
        }
        .into(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: Some(state(KARNATAKA)),
        reverse_charge: marked,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: vec![].into(),
        gst: None,
        tally: None,
    }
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

fn amounts(central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::ZERO,
        central: Paise::new(central),
        state_ut: Paise::new(state_ut),
        cess: Paise::ZERO,
    }
}

/// An unmarked purchase dated 15 January 2026, place of supply Karnataka, no supply date.
fn plain(id: u64, party: LedgerId, lines: Vec<LedgerLine>) -> Voucher {
    purchase(id, date!(2026 - 01 - 15), None, party, lines, false)
}

/// Paper 20,000.00 from a registered supplier who charged 9% + 9%: credit 1,800.00 + 1,800.00.
fn taxed_paper(id: u64) -> Voucher {
    plain(
        id,
        REG,
        vec![
            line(PAPER, 2_000_000),
            line(CGST_IN, 180_000),
            line(SGST_IN, 180_000),
        ],
    )
}

fn refusal(vouchers: Vec<Voucher>) -> ledgerly_core::Unsupported {
    match build_gstr3b(&books(vouchers), &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Unsupported(u) => u,
        Outcome::Value(_) => panic!("expected Unsupported"),
    }
}

fn breakup(v: &Voucher) -> Outcome<GstBreakup> {
    let b = books(vec![]);
    let rules = match pack().for_time_of_supply(v.rare.supply_date.unwrap_or(v.date)) {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    compute_voucher_tax(v, &masters(), &rules, &b.company).unwrap()
}

#[test]
fn purchases_from_no_tax_suppliers_give_credit_only_for_the_normal_purchase_and_fill_table_5() {
    // provenance: derived (module docs). January 2026, recipient and place of supply Karnataka.
    //  1 taxed paper from a regular supplier: 20,000.00 x 9% = 1,800.00 CGST + 1,800.00 SGST
    //    -> 4(A)(5) 180,000 + 180,000 paise, the only credit.
    //  2 paper 10,000.00 from a composition supplier in Karnataka: intra-State, row (a)
    //    1,000,000 paise.
    //  3 exempt goods 5,000.00 from an unregistered supplier in Maharashtra: inter-State, row (a)
    //    500,000 paise.
    //  4 paper 2,000.00 from an unregistered shop: no tax, no reverse charge (no class), and a
    //    taxable line from it is in no table 5 row: nothing.
    //  5 exempt goods 3,000.00 from the unregistered shop in Karnataka: row (a) intra-State,
    //    300,000 paise (the heading names exempt supplies of any supplier).
    // Row (a): inter-State 500,000; intra-State 1,000,000 + 300,000 = 1,300,000.
    let w = match build_gstr3b(
        &books(vec![
            taxed_paper(1),
            plain(2, COMP_KA, vec![line(PAPER, 1_000_000)]),
            plain(3, UNREG_MH, vec![line(EXEMPT, 500_000)]),
            plain(4, UNREG, vec![line(PAPER, 200_000)]),
            plain(5, UNREG, vec![line(EXEMPT, 300_000)]),
        ]),
        &gstin(),
        january(),
        &pack(),
        None,
    )
    .unwrap()
    {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    };
    assert_eq!(w.itc_all_other, amounts(180_000, 180_000));
    assert_eq!(w.itc_vouchers, vec![VoucherId(1)]);
    assert_eq!(
        w.inward_exempt,
        InwardExemptSupplies {
            exempt_nil_composition: InterIntra {
                inter_state: Paise::new(500_000),
                intra_state: Paise::new(1_300_000),
            },
            non_gst: InterIntra::default(),
        }
    );
    assert_eq!(
        w.inward_reverse_charge,
        Outcome::Value(InwardReverseCharge::default())
    );
    assert_eq!(w.reverse_charge_purchases, Vec::<VoucherId>::new());
    assert!(matches!(w.itc_table_4, Outcome::Value(_)));
}

#[test]
fn an_inter_state_purchase_from_a_composition_supplier_is_refused_naming_the_voucher() {
    // provenance: derived. The product lists a purchase from a composition dealer with an
    // inter-State nature as an exception, resolved by correcting the State, registration type or
    // GSTIN (help.tallysolutions.com/purchase-composition-dealers-interstate/, read 2026-12-20),
    // so it is in no figure until then: the working is Unsupported and names voucher 3.
    let u = refusal(vec![
        taxed_paper(1),
        plain(3, COMP_MH, vec![line(PAPER, 500_000)]),
    ]);
    assert!(u.reason.contains("voucher 3 dated"), "{u:?}");
    assert!(u.reason.contains("inter-State"), "{u:?}");
}

#[test]
fn tax_posted_by_a_composition_supplier_is_refused_naming_the_voucher() {
    // provenance: derived — s.10(4): a composition supplier collects no tax, so a voucher that
    // posts CGST 100.00 against its bill contradicts itself; the working is Unsupported and
    // names voucher 7, never a total that leaves it out.
    let v = plain(
        7,
        COMP_KA,
        vec![line(PAPER, 1_000_000), line(CGST_IN, 10_000)],
    );
    let u = refusal(vec![taxed_paper(1), v]);
    assert!(u.reason.contains("voucher 7 dated"), "{u:?}");
    assert!(u.what.contains("composition supplier"), "{u:?}");
}

#[test]
fn tax_posted_by_an_unregistered_supplier_stays_refused_in_the_reverse_charge_tables() {
    // provenance: derived — an unregistered person cannot charge tax; the voucher says it did, so
    // it is not routed as a no-tax purchase: it stays on the reverse-charge path as before, where
    // 3.1(d) and 4(A)(3) are Unsupported and name voucher 8; the forward tables are unaffected.
    let v = plain(
        8,
        UNREG,
        vec![line(PAPER, 1_000_000), line(CGST_IN, 10_000)],
    );
    let w = match build_gstr3b(&books(vec![v]), &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    match w.inward_reverse_charge {
        Outcome::Unsupported(u) => assert!(u.reason.contains("voucher 8 dated"), "{u:?}"),
        Outcome::Value(d) => panic!("expected Unsupported, got {d:?}"),
    }
    assert_eq!(w.inward_exempt, InwardExemptSupplies::default());
}

#[test]
fn a_notified_class_purchase_from_an_unregistered_supplier_is_handled_as_before() {
    // provenance: derived — GTA freight (SAC 996791) is sl.1 of 13/2017-CT(R), payable by the
    // recipient even from an unregistered supplier: 10,000.00 x 2.5% = 250.00 CGST + 250.00 SGST
    // in 3.1(d); the supply date is the user's.
    let v = purchase(
        1,
        date!(2026 - 01 - 10),
        Some(date!(2026 - 01 - 10)),
        UNREG,
        vec![line(GTA, 1_000_000)],
        false,
    );
    let w = match build_gstr3b(&books(vec![v]), &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let Outcome::Value(d) = w.inward_reverse_charge else {
        panic!("3.1(d) should be worked out")
    };
    assert_eq!(d.tax, amounts(25_000, 25_000));
    // Without a supply date the 3.1(d) figure cannot be told, as before.
    let undated = purchase(
        2,
        date!(2026 - 01 - 10),
        None,
        UNREG,
        vec![line(GTA, 1_000_000)],
        false,
    );
    let w = match build_gstr3b(&books(vec![undated]), &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert!(matches!(w.inward_reverse_charge, Outcome::Unsupported(_)));
}

#[test]
fn voucher_tax_of_a_composition_purchase_is_nil_with_the_heads_of_its_state() {
    // provenance: derived — s.10(4): no tax. 10,000.00 from Karnataka is intra-State (CGST and
    // SGST heads, nothing charged); 5,000.00 from Maharashtra is inter-State (IGST head, nothing
    // charged). The invoice value is the taxable value.
    let Outcome::Value(b) = breakup(&plain(2, COMP_KA, vec![line(PAPER, 1_000_000)])) else {
        panic!("not computed")
    };
    assert_eq!(b.heads, TaxHeads::CgstSgst);
    assert_eq!(b.taxable_total, Paise::new(1_000_000));
    assert_eq!(b.total_before_round_off, Paise::new(1_000_000));
    assert_eq!(b.totals.cgst, Paise::ZERO);
    assert_eq!(b.totals.igst, Paise::ZERO);
    let Outcome::Value(b) = breakup(&plain(3, COMP_MH, vec![line(PAPER, 500_000)])) else {
        panic!("not computed")
    };
    assert_eq!(b.heads, TaxHeads::Igst);
    assert_eq!(b.total_before_round_off, Paise::new(500_000));
}

#[test]
fn a_gta_bill_from_an_unregistered_supplier_without_the_mark_is_still_refused_by_voucher_tax() {
    // provenance: derived — GTA freight is in a notified class, so the untaxed bill may be under
    // reverse charge; the books cannot tell, so the engine refuses rather than say nil.
    let v = plain(9, UNREG, vec![line(GTA, 1_000_000)]);
    match breakup(&v) {
        Outcome::Unsupported(u) => assert!(u.reason.contains("reverse charge"), "{u:?}"),
        Outcome::Value(b) => panic!("expected Unsupported, got {b:?}"),
    }
}
