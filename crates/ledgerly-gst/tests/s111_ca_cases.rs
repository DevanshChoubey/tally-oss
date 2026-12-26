//! GST cases of round s111, worked by hand from the Act or printed by CBIC or ICAI, and written
//! down before the engine was run.
//!
//! Provenance (`derived` unless a test says otherwise), read 2026-12-25:
//! * `[C98]` CBIC Circular 98/17/2019-GST,
//!   <https://gstcouncil.gov.in/sites/default/files/2024-06/circular-98-17-2019-gst.pdf>.
//! * `[ACT]` CGST Act on CBIC's site, <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-30092020.pdf>.
//! * ICAI, Final course, GST (law at 30-4-2026): `[ITC26]` chapter 7,
//!   <https://resource.cdn.icai.org/94704bos-aps6312-p5ch7.pdf>; `[RET26]` chapter 13,
//!   <https://resource.cdn.icai.org/94710bos-aps6312-p5ch13.pdf>; `[POS]` place of supply,
//!   <https://resource.cdn.icai.org/87069bos-aps1530-p2b-m1-may2026-ch4.pdf>.
//! * IGST Act s.7(5) and s.11, and the reverse-charge lists: from memory of the statute and, for
//!   the scrap entries of 1-11-2026, SECONDARY sources (search extracts); no official reading.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::inconsistent_digit_grouping,
    reason = "test code: rule B2 lets tests unwrap and panic; paise grouped as rupees_paise"
)]

use ledgerly_core::{
    CompanyId, Date, Decimal, FinancialYear, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period,
    Qty, Rate, SignedAmount, StateCode, StockItemId, UnitId, VoucherId, VoucherTypeId,
    gstin_check_character,
};
use ledgerly_gst::classify::{EXPORT_SERVICE_PLACE_KEY, SUPPLY_OPTION_KEY};
use ledgerly_gst::compute::{GstBreakup, compute_voucher_tax};
use ledgerly_gst::gstr1::{Bucket, build_gstr1};
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, Gstr3bWorking, build_gstr3b};
use ledgerly_gst::gstr9::{Gstr9Amounts, Table4Row, Table5Row, build_gstr9};
use ledgerly_gst::itc_conditions::{
    AnnualCommonCreditInputs, CommonCredit, CommonCreditInputs, ReturnCycle, UnpaidInvoice,
    credit_note_time_limit, itc_time_limit, rule37_reversal, rule42_annual_recomputation,
    rule42_common_credit,
};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::pos::{
    GoodsMovement, IntraTax, PlaceOfSupply, Recipient, ServiceKind, SupplyCategory, SupplyFacts,
    place_of_supply,
};
use ledgerly_gst::rule42_report::{Rule42Marks, rule42_month};
use ledgerly_gst::setoff::set_off;
use ledgerly_gst::time_of_supply::{GoodsOrServices, RateSide, SupplyDates, rate_change_rule};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EcommerceSection, EcommerceSupply, EntityKind,
    Features, Group, GstClassification, GstHistory, GstRegistration, InventoryLine, Ledger,
    LedgerLine, Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod, PartyDetails,
    RegistrationType, RestartPeriod, StockItem, Taxability, Unit, UnitKind, ValuationMethod,
    Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

/// Integrated, central and State tax in rupees.
fn tax(i: i64, c: i64, s: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: rs(i),
        central: rs(c),
        state_ut: rs(s),
        cess: Paise::ZERO,
    }
}

fn value<T: std::fmt::Debug>(o: Outcome<T>) -> T {
    match o {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

// ---- Set-off ----

#[test]
fn set_off_in_the_order_of_the_circular() {
    // observed in [C98] para 5: liability 1000/300/300, credit 1300/200/200: nothing in cash, the
    // integrated credit used up, 100 left in central or State credit.
    let r = set_off(tax(1_000, 300, 300), tax(1_300, 200, 200)).unwrap();
    assert_eq!(r.cash_total().unwrap(), Paise::ZERO);
    let u = r.credit_unused;
    assert_eq!(u.integrated, Paise::ZERO);
    assert_eq!(u.central.checked_add(u.state_ut).unwrap(), rs(100));

    // [C98] para 4, cells (IV), (V) and "Not permitted": central credit of 700 pays central 100,
    // then integrated 500, and never the State's 100.
    let r = set_off(tax(500, 100, 100), tax(0, 700, 0)).unwrap();
    assert_eq!(r.cash_payable, tax(0, 0, 100));
    assert_eq!(r.credit_unused, tax(0, 100, 0));

    // Integrated credit of 100 is best spent on the head without credit of its own: cash 200.
    let r = set_off(tax(0, 300, 300), tax(100, 500, 0)).unwrap();
    assert_eq!(r.cash_payable, tax(0, 0, 200));
    assert_eq!(r.credit_unused, tax(0, 200, 0));
}

// ---- Rule 42 ----

fn common(total: Gstr3bTaxAmounts, exempt: i64, turnover: i64) -> CommonCreditInputs {
    CommonCreditInputs {
        total,
        non_business: tax(0, 0, 0),
        exempt: tax(0, 0, 0),
        blocked: tax(0, 0, 0),
        taxable_only: tax(0, 0, 0),
        exempt_turnover: rs(exempt),
        total_turnover: rs(turnover),
        common_partly_non_business: false,
        last_period_turnover: None,
    }
}

fn rule42(i: &CommonCreditInputs) -> CommonCredit {
    value(rule42_common_credit(i).unwrap())
}

#[test]
fn rule_42_in_icais_worked_answer() {
    // [ITC26], the answer on Shree Ganesh: common credit 17,500 central; exempt 64,00,000 of
    // 1,43,72,000. ICAI reverses 7,793 (7,792.93 to the paisa). The engine refuses every share
    // that is not a whole number of paise, since the Rules give no rounding, so it gives no figure
    // here: an open gap, and not a wrong number.
    let i = common(tax(0, 17_500, 17_500), 64_00_000, 1_43_72_000);
    assert!(rule42_common_credit(&i).unwrap().is_unsupported());
    // The same credit with the exempt part brought to a share that is exact: 71,86,000 is half of
    // 1,43,72,000: 8,750 in each head.
    let c = rule42(&common(tax(0, 17_500, 17_500), 71_86_000, 1_43_72_000));
    assert_eq!((c.d1, c.d2), (tax(0, 8_750, 8_750), tax(0, 0, 0)));
}

#[test]
fn rule_42_with_the_five_per_cent_and_the_years_recomputation() {
    // Rule 42(1) as printed in [ITC26]: T 1,00,000 less 5,000, 10,000 and 5,000 = C1 80,000; less
    // T4 30,000 = C2 50,000; D1 = 2,50,000 / 10,00,000 = 12,500; D2 5% = 2,500; C3 35,000.
    let i = CommonCreditInputs {
        non_business: tax(0, 5_000, 0),
        exempt: tax(0, 10_000, 0),
        blocked: tax(0, 5_000, 0),
        taxable_only: tax(0, 30_000, 0),
        common_partly_non_business: true,
        ..common(tax(0, 1_00_000, 0), 2_50_000, 10_00_000)
    };
    let c = rule42(&i);
    let central = |a: Gstr3bTaxAmounts| a.central;
    assert_eq!((central(c.c1), central(c.c2)), (rs(80_000), rs(50_000)));
    assert_eq!((central(c.d1), central(c.d2)), (rs(12_500), rs(2_500)));
    assert_eq!(
        (central(c.c3), central(c.reversal)),
        (rs(35_000), rs(15_000))
    );

    // Rule 42(2): the year's 15,000 against what the months reversed.
    let annual = |monthly: i64| {
        value(
            rule42_annual_recomputation(&AnnualCommonCreditInputs {
                financial_year: FinancialYear::april(2025).unwrap(),
                year: i.clone(),
                monthly_reversals: tax(0, monthly, 0),
                construction_services_para_5b: false,
                cycle: ReturnCycle::Monthly,
            })
            .unwrap(),
        )
    };
    // 12,000 reversed: 3,000 more, with interest from 1 April 2026, by the September return.
    let a = annual(12_000);
    assert_eq!(a.additional_reversal, tax(0, 3_000, 0));
    assert_eq!(a.interest_from, Some(date!(2026 - 04 - 01)));
    assert_eq!(a.last_return_period.to(), date!(2026 - 09 - 30));
    // 18,000 reversed: 3,000 back.
    let a = annual(18_000);
    assert_eq!(a.credit_to_reclaim, tax(0, 3_000, 0));
    assert_eq!(a.interest_from, None);
}

// ---- Time limits ----

#[test]
fn thirtieth_of_november_or_the_annual_return() {
    // [ITC26] s.16(4): the invoices of 2025-26 to 30 November 2026, both ends of the year; an
    // annual return furnished on 15 October 2026 brings it to that day, one on 5 December does
    // not move it. s.34(2) has the same words for a credit note.
    let end = date!(2026 - 11 - 30);
    let early = date!(2026 - 10 - 15);
    let late = date!(2026 - 12 - 05);
    for day in [date!(2025 - 04 - 01), date!(2026 - 03 - 31)] {
        assert_eq!(value(itc_time_limit(day, None)), end);
        assert_eq!(value(itc_time_limit(day, Some(early))), early);
        assert_eq!(value(itc_time_limit(day, Some(late))), end);
        assert_eq!(value(credit_note_time_limit(day, late, None)), end);
    }
    assert_eq!(
        value(itc_time_limit(date!(2026 - 04 - 01), None)),
        date!(2027 - 11 - 30)
    );
}

#[test]
fn the_180th_day_of_rule_37() {
    // Invoice of 18-9-2025: 12 days are left in September, then 31+30+31+31+28 = 151 to the end
    // of February (163), so the 180th day is 17 March 2026. ICAI's answer 5 in [ITC26] has a
    // payment of 18 March "after the expiry of 180 days".
    let inv = |paid: Date, amount: i64| UnpaidInvoice {
        invoice_date: date!(2025 - 09 - 18),
        payable: rs(1_18_000),
        deemed_paid: Paise::ZERO,
        payments: vec![(paid, rs(amount))],
        itc: tax(0, 9_000, 9_000),
        reverse_charge: false,
    };
    let go = |i: &UnpaidInvoice| value(rule37_reversal(i, ReturnCycle::Monthly).unwrap());
    assert_eq!(go(&inv(date!(2026 - 03 - 17), 1_18_000)), None);
    let r = go(&inv(date!(2026 - 03 - 18), 1_18_000)).unwrap();
    assert_eq!(r.reversal, tax(0, 9_000, 9_000));
    assert_eq!(r.tax_period.from(), date!(2026 - 04 - 01));
    // A quarter paid in time leaves three quarters of the credit: 6,750 in each head.
    let r = go(&inv(date!(2026 - 03 - 17), 29_500)).unwrap();
    assert_eq!((r.unpaid, r.reversal), (rs(88_500), tax(0, 6_750, 6_750)));
}

#[test]
fn section_14_around_22_september_2025() {
    // [ACT] s.14(1), the new rates of 22-9-2025 as the change.
    let change = date!(2025 - 09 - 22);
    let (b, a) = (date!(2025 - 09 - 21), date!(2025 - 09 - 22));
    let side = |supply, invoice, payment| {
        value(rate_change_rule(
            &SupplyDates {
                invoice: Some(invoice),
                supply: Some(supply),
                payment: Some(payment),
                kind: GoodsOrServices::Services,
            },
            change,
        ))
    };
    // Supplied before: the new rate only when invoice and payment are both after.
    assert_eq!(side(b, a, a), RateSide::After);
    assert_eq!(side(b, b, a), RateSide::Before);
    assert_eq!(side(b, a, b), RateSide::Before);
    // Supplied after: the old rate only when invoice and payment are both before.
    assert_eq!(side(a, b, a), RateSide::After);
    assert_eq!(side(a, a, b), RateSide::After);
    assert_eq!(side(a, b, b), RateSide::Before);
}

// ---- Place of supply ----

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn place(
    supplier: u8,
    registration: RegistrationType,
    recipient: Option<u8>,
    category: SupplyCategory,
) -> PlaceOfSupply {
    value(place_of_supply(&SupplyFacts {
        supplier_state: state(supplier),
        supplier_is_sez: false,
        recipient: Recipient {
            registration,
            state: recipient.map(state),
        },
        category,
        with_payment: Some(false),
    }))
}

#[test]
fn place_of_supply_in_icais_examples() {
    use RegistrationType::{Consumer, Overseas, Regular, Sez};
    let to = |code: u8| {
        SupplyCategory::Goods(GoodsMovement::Moved {
            destination: state(code),
        })
    };
    let service = SupplyCategory::Service(ServiceKind::General);
    let sgst = PlaceOfSupply::Intra {
        tax: IntraTax::Sgst,
    };
    // [POS] examples 1 and 2: Nashik to Pune, and to Ahmedabad.
    assert_eq!(place(27, Regular, Some(27), to(27)), sgst);
    assert_eq!(place(27, Regular, Some(24), to(24)), PlaceOfSupply::Inter);
    // s.12(2)(a) and (b): the registered recipient's place; an unregistered one's address on
    // record, else the supplier's place.
    assert_eq!(place(27, Regular, Some(29), service), PlaceOfSupply::Inter);
    assert_eq!(place(27, Consumer, Some(29), service), PlaceOfSupply::Inter);
    assert_eq!(place(27, Consumer, None, service), sgst);
    // IGST Act s.7(5)(b): an SEZ unit in the supplier's own State is still inter-State.
    let sez = PlaceOfSupply::ZeroRatedSez {
        with_payment: false,
    };
    assert_eq!(place(27, Sez, Some(27), to(27)), sez);
    // s.11(b): goods exported.
    let export = PlaceOfSupply::ZeroRatedExport {
        with_payment: false,
    };
    assert_eq!(place(27, Overseas, None, to(27)), export);
}

// ---- One month through GSTR-1, GSTR-3B and GSTR-9 ----

const HOME: u8 = 29;
const FAR: u8 = 24;
const SALES: VoucherTypeId = VoucherTypeId(1);
const NOTE: VoucherTypeId = VoucherTypeId(2);
const PURCHASE: VoucherTypeId = VoucherTypeId(3);
const BUYER: LedgerId = LedgerId(11);
const CONSUMER_FAR: LedgerId = LedgerId(12);
const CONSUMER_HOME: LedgerId = LedgerId(13);
const ABROAD: LedgerId = LedgerId(14);
const SUPPLIER: LedgerId = LedgerId(15);
const RAG_PICKER: LedgerId = LedgerId(16);
const GOODS: LedgerId = LedgerId(20);
const EXEMPT: LedgerId = LedgerId(21);
const PAPER: LedgerId = LedgerId(22);
const PLASTIC: LedgerId = LedgerId(23);

fn pack() -> RulePack {
    let one = |t: &str| load_pack(t).unwrap();
    one(include_str!("../packs/rates-slabs.toml"))
        .merge(&one(include_str!("../packs/gstr-rules.toml")))
        .unwrap()
        .merge(&one(include_str!("../packs/rcm.toml")))
        .unwrap()
}

/// A fictional GSTIN with its check character.
fn gstin(first: &str) -> Gstin {
    let check = gstin_check_character(first).unwrap();
    Gstin::parse(&format!("{first}{check}")).unwrap()
}

fn own() -> Gstin {
    gstin("29ABCDE1234F1Z")
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Made Up Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(HOME),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: own(),
            state: state(HOME),
            effective_from: date!(2017 - 07 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2024 - 04 - 01),
        books_begin: date!(2024 - 04 - 01),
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

#[expect(
    clippy::too_many_lines,
    reason = "the fixture lists every master the month uses"
)]
fn masters() -> Masters {
    use RegistrationType::{Overseas, Regular, Unregistered};
    let mut m = Masters::default();
    m.groups.insert(
        GroupId(1),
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
        },
    );
    for (id, name, base) in [
        (SALES, "Sales", BaseVoucherKind::Sales),
        (NOTE, "Credit Note", BaseVoucherKind::CreditNote),
        (PURCHASE, "Purchase", BaseVoucherKind::Purchase),
    ] {
        let numbering = NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: true,
            prefix: String::new(),
            suffix: String::new(),
            width: 0,
            restart: RestartPeriod::Yearly,
            series: vec![],
            start: 1,
            prefill_zero: true,
        };
        m.voucher_types.insert(
            id,
            VoucherType {
                id,
                name: name.to_owned(),
                base,
                abbreviation: name.to_owned(),
                numbering,
                active: true,
                tally: None,
                print_after_save: false,
                renumber: ledgerly_model::Renumbering::Retain,
            },
        );
    }
    let buyer = gstin("29AAACB1111C1Z");
    let supplier = gstin("29AAACS2222C1Z");
    for (id, registration, number, place) in [
        (BUYER, Regular, Some(buyer), Some(HOME)),
        (CONSUMER_FAR, Unregistered, None, Some(FAR)),
        (CONSUMER_HOME, Unregistered, None, Some(HOME)),
        (ABROAD, Overseas, None, None),
        (SUPPLIER, Regular, Some(supplier), Some(HOME)),
        (RAG_PICKER, Unregistered, None, Some(HOME)),
    ] {
        let mut l = ledger(id);
        l.party = Some(PartyDetails {
            registration,
            gstin: number,
            pan: None,
            state: place.map(state),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        });
        m.ledgers.insert(id, l);
    }
    // SAC 998313 is a service, so no unit quantity code is needed in Table 12.
    for (id, hsn, taxability, percent) in [
        (GOODS, "998313", Taxability::Taxable, Some(18)),
        (EXEMPT, "999293", Taxability::Exempt, None),
        (PAPER, "998314", Taxability::Taxable, Some(18)),
        (PLASTIC, "3915", Taxability::Taxable, Some(18)),
    ] {
        let mut l = ledger(id);
        l.gst = Some(GstClassification {
            hsn: Some(Hsn::parse(hsn).unwrap()),
            taxability,
            rate_percent: percent.map(|p| Rate(Decimal::new(p, 0))),
            nature: None,
            reverse_charge: false,
        });
        m.ledgers.insert(id, l);
    }
    m
}

fn voucher(
    id: u64,
    kind: VoucherTypeId,
    on: Date,
    party: LedgerId,
    pos: Option<u8>,
    lines: &[(LedgerId, i64)],
) -> Voucher {
    let credit = kind == SALES;
    let line = |(ledger, paise): &(LedgerId, i64)| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger: *ledger,
        amount: if credit {
            SignedAmount::cr(Paise::new(*paise))
        } else {
            SignedAmount::dr(Paise::new(*paise))
        },
        bills: vec![].into(),
        cost: vec![].into(),
    };
    Voucher {
        id: VoucherId(id),
        type_id: kind,
        number: Some(format!("D-{id}").into()),
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(party),
        place_of_supply: pos.map(state),
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.iter().map(line).collect(),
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

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// November 2026: services of 1,00,000 to a registered buyer in the State and a credit note of
/// 10,000 on it; 60,000 to a consumer in another State; an export of 50,000 under LUT; 20,000
/// exempt; purchases of 40,000 with tax, and 10,000 of plastic scrap from an unregistered
/// collector. All taxable lines at 18%.
fn november_books() -> Books {
    let day = |d: u8| Date::from_calendar_date(2026, time::Month::November, d).unwrap();
    let home = Some(HOME);
    let mut export = voucher(4, SALES, day(6), ABROAD, None, &[(GOODS, 50_000_00)]);
    export
        .rare
        .extra
        .insert(SUPPLY_OPTION_KEY.to_owned(), "under_lut".to_owned());
    export.rare.extra.insert(
        EXPORT_SERVICE_PLACE_KEY.to_owned(),
        "outside_india".to_owned(),
    );
    let mut note = voucher(2, NOTE, day(20), BUYER, home, &[(GOODS, 10_000_00)]);
    note.reference = Some("D-1".into());
    note.reference_date = Some(day(3));
    let mut scrap = voucher(
        7,
        PURCHASE,
        day(12),
        RAG_PICKER,
        home,
        &[(PLASTIC, 10_000_00)],
    );
    scrap.reverse_charge = true;
    scrap.rare.supply_date = Some(day(12));
    books(vec![
        voucher(1, SALES, day(3), BUYER, home, &[(GOODS, 1_00_000_00)]),
        note,
        voucher(
            3,
            SALES,
            day(5),
            CONSUMER_FAR,
            Some(FAR),
            &[(GOODS, 60_000_00)],
        ),
        export,
        voucher(
            5,
            SALES,
            day(8),
            CONSUMER_HOME,
            home,
            &[(EXEMPT, 20_000_00)],
        ),
        voucher(6, PURCHASE, day(10), SUPPLIER, home, &[(PAPER, 40_000_00)]),
        scrap,
    ])
}

fn three_b(b: &Books) -> Gstr3bWorking {
    value(build_gstr3b(b, &own(), november(), &pack(), None).unwrap())
}

#[test]
fn a_month_in_gstr_3b_and_its_payment() {
    let w = three_b(&november_books());
    // 3.1(a): 1,00,000 - 10,000 + 60,000 = 1,50,000; central and State 9% of 90,000 = 8,100;
    // integrated 18% of 60,000 = 10,800.
    assert_eq!(w.outward_taxable_value, rs(1_50_000));
    assert_eq!(w.outward_tax, tax(10_800, 8_100, 8_100));
    // 3.1(b) the export, no tax under LUT; 3.1(c) the exempt service.
    assert_eq!(
        (w.zero_rated_value, w.zero_rated_tax),
        (rs(50_000), tax(0, 0, 0))
    );
    assert_eq!(w.outward_nil_exempt_value, rs(20_000));
    // 3.2: the consumer in the other State.
    let to = value(w.inter_state_supplies.clone());
    assert_eq!(to.len(), 1);
    let row = to.first().unwrap();
    assert_eq!((row.taxable_value, row.igst), (rs(60_000), rs(10_800)));
    // 3.1(d) and 4(A)(3): the scrap (4/2017-CT(R) as amended by 04/2026, from 1-11-2026):
    // 9% + 9% of 10,000 = 900 + 900.
    let rc = value(w.inward_reverse_charge.clone());
    assert_eq!((rc.taxable_value, rc.tax), (rs(10_000), tax(0, 900, 900)));
    assert_eq!(value(w.itc_reverse_charge.clone()).itc, tax(0, 900, 900));
    // 4(A)(5): 9% + 9% of 40,000.
    assert_eq!(w.itc_available_all_other, tax(0, 3_600, 3_600));
    // Payment: central 8,100 - 4,500 = 3,600 and the same for the State; integrated 10,800, as no
    // credit is left. The 1,800 of reverse charge is cash besides.
    let r = set_off(w.outward_tax_payable().unwrap(), tax(0, 4_500, 4_500)).unwrap();
    assert_eq!(r.cash_payable, tax(10_800, 3_600, 3_600));
}

#[test]
fn plastic_scrap_before_november_2026_is_not_under_reverse_charge() {
    // SECONDARY: 04/2026-Central Tax (Rate) applies from 1-11-2026, so on 31-10-2026 it is not.
    let mut b = november_books();
    let october = date!(2026 - 10 - 31);
    let v = b.vouchers.get_mut(&VoucherId(7)).unwrap();
    v.date = october;
    v.rare.supply_date = Some(october);
    v.reverse_charge = false;
    let p = Period::new(date!(2026 - 10 - 01), october).unwrap();
    let w = value(build_gstr3b(&b, &own(), p, &pack(), None).unwrap());
    assert_eq!(
        value(w.inward_reverse_charge).tax,
        Gstr3bTaxAmounts::default()
    );
}

#[test]
fn the_same_month_in_gstr_1() {
    let (r, _) = value(build_gstr1(&november_books(), &own(), november(), &pack()).unwrap());
    let b2b: Vec<_> = r.b2b.iter().flat_map(|p| &p.invoices).collect();
    assert_eq!(b2b.len(), 1);
    // Invoice value with tax: 1,18,000.
    assert_eq!(b2b.first().unwrap().value, rs(1_18_000));
    // 70,800 with tax is within Rs 1,00,000: Table 7, not Table 5.
    assert_eq!(r.b2cl.len(), 0);
    assert_eq!(r.b2cs.len(), 1);
    assert_eq!(r.b2cs.first().unwrap().line.taxable, rs(60_000));
    assert_eq!(r.exp.iter().map(|g| g.invoices.len()).sum::<usize>(), 1);
    let note = r.cdnr.first().unwrap().notes.first().unwrap();
    assert_eq!(note.value, rs(11_800));
    // Table 8 holds the exempt 20,000; Table 13 one series of invoices and one of notes.
    assert_eq!(r.nil.len(), 1);
    assert_eq!(r.doc_issue.len(), 2);
}

#[test]
fn large_consumer_invoices_at_one_lakh_and_a_rupee() {
    // [RET26] ch. 13: Table 5 takes inter-State invoices of value "exceeding Rs 1,00,000". The
    // invoice is rounded to the rupee. 84,745.76 + 18% (15,254.24) is 1,00,000.00; 84,746.18 +
    // 15,254.31 is 1,00,000.49, an invoice of 1,00,000; 84,746.19 + 15,254.31 is 1,00,000.50, an
    // invoice of 1,00,001.
    let sold = |paise: i64| {
        let v = voucher(
            1,
            SALES,
            date!(2026 - 11 - 05),
            CONSUMER_FAR,
            Some(FAR),
            &[(GOODS, paise)],
        );
        value(build_gstr1(&books(vec![v]), &own(), november(), &pack()).unwrap()).0
    };
    for paise in [84_745_76, 84_746_18] {
        let at = sold(paise);
        assert_eq!((at.b2cl.len(), at.b2cs.len()), (0, 1), "{paise}");
    }
    let over = sold(84_746_19);
    assert_eq!((over.b2cl.len(), over.b2cs.len()), (1, 0));
    let inv = over.b2cl.first().unwrap().invoices.first().unwrap();
    assert_eq!(inv.value, rs(1_00_001));
}

#[test]
fn the_year_in_gstr_9() {
    // FORM GSTR-9, tables 4 and 5, for 2026-27 with the one month above.
    let year = FinancialYear::april(2026).unwrap();
    let today = date!(2027 - 05 - 01);
    let w = value(build_gstr9(&november_books(), &own(), year, today, &pack()).unwrap());
    let four = |r| value(w.row4(r).unwrap().clone());
    let cell = |t: i64, i: i64, c: i64| Gstr9Amounts {
        taxable: rs(t),
        central: rs(c),
        state_ut: rs(c),
        integrated: rs(i),
        cess: Paise::ZERO,
    };
    assert_eq!(four(Table4Row::A), cell(60_000, 10_800, 0));
    assert_eq!(four(Table4Row::B), cell(1_00_000, 0, 9_000));
    assert_eq!(four(Table4Row::C), cell(0, 0, 0));
    assert_eq!(four(Table4Row::G), cell(10_000, 0, 900));
    assert_eq!(four(Table4Row::I), cell(10_000, 0, 900));
    let five = |r| value(w.row5(r).unwrap().clone());
    assert_eq!(five(Table5Row::A), rs(50_000));
    assert_eq!(five(Table5Row::D), rs(20_000));
    assert_eq!(five(Table5Row::E), Paise::ZERO);
}

#[test]
fn sales_an_operator_pays_the_tax_on_are_in_the_turnover_of_rule_42() {
    // F is the "total turnover in the State" (rule 42(1)(i)): CGST Act s.2(112), "the aggregate
    // value of all taxable supplies (excluding the value of inward supplies on which tax is
    // payable ... on reverse charge basis) and exempt supplies" ([ACT]). A service through an
    // e-commerce operator that pays its tax under s.9(5) is still the supplier's taxable supply:
    // CBIC Circular 167/23/2021-GST, Sl. 4, "for threshold consideration or any other purpose in
    // the Act, the person providing restaurant service through ECO shall account such services in
    // his aggregate turnover" (<https://cbic-gst.gov.in/pdf/Circular-167-17-12-2021-GST.pdf>, read
    // 2026-12-25).
    // Taxable 1,00,000, through the operator 2,00,000, exempt 1,00,000: E / F = 1 / 4. Common
    // credit 9% of 4,00,000 = 36,000 in each head: D1 = 9,000. Without the operator's 2,00,000 it
    // would be 1 / 2 and 18,000.
    let operator = LedgerId(17);
    let on = date!(2026 - 11 - 09);
    let home = Some(HOME);
    let mut through = voucher(3, SALES, on, CONSUMER_HOME, home, &[(GOODS, 2_00_000_00)]);
    through.rare.ecommerce = Some(EcommerceSupply {
        operator,
        section: EcommerceSection::Pays95,
    });
    let mut b = books(vec![
        voucher(1, SALES, on, BUYER, home, &[(GOODS, 1_00_000_00)]),
        voucher(2, SALES, on, CONSUMER_HOME, home, &[(EXEMPT, 1_00_000_00)]),
        through,
        voucher(4, PURCHASE, on, SUPPLIER, home, &[(PAPER, 4_00_000_00)]),
    ]);
    let mut l = b.masters.ledgers.get(&SUPPLIER).unwrap().clone();
    l.id = operator;
    l.name = "Operator".to_owned();
    if let Some(p) = l.party.as_mut() {
        p.gstin = None;
        p.ecommerce_operator = Some(gstin("29AAACO3333C1C"));
    }
    b.masters.ledgers.insert(operator, l);
    let m = value(
        rule42_month(
            &b,
            &own(),
            november(),
            Some(ReturnCycle::Monthly),
            &pack(),
            Rule42Marks::default(),
        )
        .unwrap(),
    );
    assert_eq!(
        (m.exempt_turnover, m.total_turnover),
        (rs(1_00_000), rs(4_00_000))
    );
    assert_eq!(m.steps.d1, tax(0, 9_000, 9_000));
}

// ---- Second pass: item rates by date, rounding, and a period before August 2024 ----

/// An item with the given (first day, rate) entries.
fn item(rates: &[(Date, i64)]) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(1),
        name: "Cooler".to_owned(),
        aliases: vec![],
        group: None,
        unit: UnitId(1),
        alt_unit: None,
        hsn: Some(Hsn::parse("8415").unwrap()),
        gst_history: rates
            .iter()
            .map(|(from, percent)| GstHistory {
                effective_from: *from,
                taxability: Taxability::Taxable,
                rate_percent: Some(Rate(Decimal::new(*percent, 0))),
            })
            .collect(),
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

/// The tax on one item of `paise` sold on `on`, in the State or outside it.
fn item_tax(rates: &[(Date, i64)], on: Date, pos: u8, paise: i64) -> Outcome<GstBreakup> {
    let mut m = masters();
    m.units.insert(
        UnitId(1),
        Unit {
            id: UnitId(1),
            symbol: "nos".to_owned(),
            formal_name: "Numbers".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: Some("NOS".to_owned()),
            tally: None,
        },
    );
    m.stock_items.insert(StockItemId(1), item(rates));
    let mut v = voucher(1, SALES, on, CONSUMER_HOME, Some(pos), &[]);
    v.mode = VoucherMode::ItemInvoice;
    v.inventory_lines = vec![InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: StockItemId(1),
        qty: Qty(Decimal::ONE),
        unit: UnitId(1),
        rate: Rate(Decimal::new(paise, 2)),
        discount_percent: None,
        amount: Paise::new(paise),
        ledger: Some(GOODS),
        godowns: vec![],
    }]
    .into();
    let rules = value(pack().for_time_of_supply(on));
    compute_voucher_tax(&v, &m, &rules, &company()).unwrap()
}

#[test]
fn an_items_rate_changes_on_22_september_2025() {
    // From memory of 9/2025-Central Tax (Rate), in force 22-9-2025: goods of 28% to 18%. By hand,
    // Rs 10,000 in the State: 1,400 + 1,400 on 21 September and 900 + 900 on the 22nd.
    // The old slabs are in the rule pack without a notification read, so the engine gives no
    // figure for the 21st.
    let rates = [(date!(2017 - 07 - 01), 28), (date!(2025 - 09 - 22), 18)];
    let last = item_tax(&rates, date!(2025 - 09 - 21), HOME, 10_000_00);
    assert!(last.is_unsupported());
    let first = value(item_tax(&rates, date!(2025 - 09 - 22), HOME, 10_000_00));
    assert_eq!((first.totals.cgst, first.totals.sgst), (rs(900), rs(900)));
    // An item left at 28% has no such slab from the 22nd: refused, not charged at 28%.
    let stale = item_tax(&rates[..1], date!(2025 - 09 - 22), HOME, 10_000_00);
    assert!(stale.is_unsupported());
}

#[test]
fn tax_to_the_paisa_and_the_invoice_to_the_rupee() {
    // 100.55 at 5%: in the State 2.51375 each, 2.51; 105.57, and 0.43 makes 106. Outside it
    // 5.0275, 5.03; 105.58, and 0.42 makes 106. (To the paisa and the rupee is the product's
    // policy; the Act rounds the tax payable, s.170.)
    let rates = [(date!(2025 - 09 - 22), 5)];
    let on = date!(2026 - 11 - 05);
    let near = value(item_tax(&rates, on, HOME, 100_55));
    let p = Paise::new;
    assert_eq!((near.totals.cgst, near.totals.sgst), (p(2_51), p(2_51)));
    assert_eq!(
        (near.total_before_round_off, near.round_off),
        (p(105_57), p(43))
    );
    let far = value(item_tax(&rates, on, FAR, 100_55));
    assert_eq!((far.totals.igst, far.round_off), (p(5_03), p(42)));
}

#[test]
fn gstr_1_for_july_2024_places_no_consumer_invoice() {
    // The limit was Rs 2,50,000 to 31-7-2024 (from memory; not in the rule pack). An inter-State
    // consumer invoice of July 2024 must not be placed by the later limit. With the shipped pack
    // it is refused for its rate already (no slab before 22-9-2025); with a slab of 18% added for
    // the test it is refused for the limit.
    let on = date!(2024 - 07 - 31);
    let july = Period::new(date!(2024 - 07 - 01), on).unwrap();
    let slab = "version = \"fixture\"\n[[entry]]\nid = \"slab.eighteen\"\n\
        effective_from = \"2017-07-01\"\nlegal_ref = \"TEST FIXTURE\"\n[entry.params]\n\
        igst_percent = \"18\"\ncgst_percent = \"9\"\nsgst_percent = \"9\"\n";
    let rules = load_pack(include_str!("../packs/gstr-rules.toml")).unwrap();
    let with_slab = load_pack(slab).unwrap().merge(&rules).unwrap();
    for (rules, why) in [(pack(), "no verified rate slab"), (with_slab, "b2cl")] {
        for paise in [2_00_000_00, 3_00_000_00] {
            let v = voucher(1, SALES, on, CONSUMER_FAR, Some(FAR), &[(GOODS, paise)]);
            let built = build_gstr1(&books(vec![v]), &own(), july, &rules).unwrap();
            let (r, buckets) = value(built);
            assert_eq!((r.b2cl.len(), r.b2cs.len()), (0, 0));
            let b = buckets.first().unwrap();
            assert_eq!(b.bucket, Bucket::NeedsCorrection);
            let reason = b.reason.clone().unwrap_or_default();
            assert!(reason.contains(why), "{reason}");
        }
    }
}
