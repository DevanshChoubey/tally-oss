//! Card G10 tests: GSTR-3B working, books against portal (spec 6.3; CGST Act s.9, s.16, s.17(5);
//! IGST Act s.5).
//!
//! Provenance. Every figure is hand arithmetic written next to the case. Rates: the 18% slab with
//! 9% + 9% halves (CGST Act s.9, IGST Act s.5; GST 2.0 slab per `docs/research/04-gst.md` 2.2 [V],
//! the same rows as `packs/rates-slabs.toml`). Rounding: each head is rounded once per voucher to
//! the paisa (G4's product policy). Table meanings: 3.1(a) is outward taxable supplies other than
//! zero rated, nil rated and exempted; 4(A)(5) is all other ITC (GSTR-3B form). Blocked credit:
//! CGST Act s.17(5)(a) motor vehicles; which codes are blocked is fixture pack data (prefix 8703).
//! A line in a blocked category makes the working Unsupported, because its exceptions depend on use.
//! The portal values in the comparison tests are typed in the test, as a user would type them; they
//! are not observed portal output. No test here is `observed`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Outcome, Paise, Period, Qty, Rate,
    SignedAmount, StateCode, StockItemId, Uin, UnitId, VoucherId, VoucherTypeId,
    gstin_check_character,
};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr1::build_gstr1;
use ledgerly_gst::gstr3b::{
    Gstr3bField, Gstr3bPortalValues, Gstr3bTaxAmounts, Gstr3bWorking, InterIntra,
    InterStateRecipient, InterStateSupply, InwardExemptSupplies, ItcTable4, build_gstr3b,
};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::setoff::set_off;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, Books, Company, EntityKind, Features,
    Group, GstClassification, GstHistory, GstRegistration, InventoryLine, ItcMarkReason, Ledger,
    LedgerLine, Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod, PartyDetails,
    RegistrationType, RestartPeriod, StockItem, Taxability, Unit, UnitKind, ValuationMethod,
    Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

/// 4(B)(2) and the reclaim as `build_gstr3b` (no filing frequency given) leaves them.
fn no_frequency<T>() -> Outcome<T> {
    Outcome::unsupported(
        "the return that carries the reversal",
        "the filing frequency (monthly or quarterly) is not recorded for the company; choose it \
         in Setup",
    )
}

const KARNATAKA: u8 = 29;
const MAHARASHTRA: u8 = 27;

const SALES_TYPE: VoucherTypeId = VoucherTypeId(1);
const PURCHASE_TYPE: VoucherTypeId = VoucherTypeId(2);
const CREDIT_NOTE_TYPE: VoucherTypeId = VoucherTypeId(3);
const RECEIPT_TYPE: VoucherTypeId = VoucherTypeId(4);
const DEBIT_NOTE_TYPE: VoucherTypeId = VoucherTypeId(5);

const ITEM: StockItemId = StockItemId(1);
const CUSTOMER: LedgerId = LedgerId(11);
const SUPPLIER_KA: LedgerId = LedgerId(12);
const SUPPLIER_MH: LedgerId = LedgerId(13);
const SALES18: LedgerId = LedgerId(20);
const SALES_EXEMPT: LedgerId = LedgerId(21);
const PURCHASE18: LedgerId = LedgerId(22);
const CAR: LedgerId = LedgerId(23);
const PURCHASE_ITEM: LedgerId = LedgerId(24);
const SEZ_CUSTOMER: LedgerId = LedgerId(14);
const SALES_NIL: LedgerId = LedgerId(25);
const SALES_NON_GST: LedgerId = LedgerId(26);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn period() -> Period {
    Period::new(date!(2026 - 01 - 01), date!(2026 - 01 - 31)).unwrap()
}

fn gstin() -> Gstin {
    // Fictional GSTIN from ledgerly-core's test vectors (Karnataka).
    Gstin::parse("29ABCDE1234F1ZW").unwrap()
}

fn other_gstin() -> Gstin {
    // Same fictional PAN, Maharashtra; the check character comes from core's algorithm, which is
    // only a fixture identifier here (no expected value depends on it).
    let first14 = "27ABCDE1234F1Z";
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

/// The three blocked categories of the fixture (motor vehicles 8703, aircraft 8802, food 9963),
/// which a working with a purchase reads.
const BLOCKED_ENTRIES: &str = "[[entry]]\nid = \"itc.blocked.motor_vehicles\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(a)\"\n\
     [entry.params]\nsection = \"17(5)(a)\"\nhsn_prefixes = \"8703\"\n\
     [[entry]]\nid = \"itc.blocked.vessels_aircraft\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(aa)\"\n\
     [entry.params]\nsection = \"17(5)(aa)\"\nhsn_prefixes = \"8802\"\n\
     [[entry]]\nid = \"itc.blocked.food_beverages\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"CGST Act s.17(5)(b)\"\n\
     [entry.params]\nsection = \"17(5)(b)\"\nhsn_prefixes = \"9963\"\n";

/// A pack written for this file: the 18% and 5% GST 2.0 slabs, and optionally the three blocked
/// categories of the fixture (motor vehicles 8703, aircraft 8802, food 9963).
fn pack(with_itc: bool) -> RulePack {
    let mut text = "version = \"fixture-3b\"\n\
        [[entry]]\nid = \"slab.five\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"5\"\ncgst_percent = \"2.5\"\nsgst_percent = \"2.5\"\n\
        [[entry]]\nid = \"slab.eighteen\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"18\"\ncgst_percent = \"9\"\nsgst_percent = \"9\"\n"
        .to_owned();
    if with_itc {
        text.push_str(BLOCKED_ENTRIES);
    }
    load_pack(&text).unwrap()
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
            inventory: true,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Warn,
        keyboard_preset: None,
    }
}

fn ledger(
    id: LedgerId,
    party: Option<(RegistrationType, Option<u8>)>,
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
        party: party.map(|(registration, st)| PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: st.map(state),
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

fn masters() -> Masters {
    let mut m = Masters::default();
    // Every ledger here sits under GroupId(1). Round 3: ITC eligibility walks a ledger's group
    // chain for the ineligible-for-input-credit setting, so the group must exist (it was
    // referenced but missing before). Nothing is set on it, so no expected value changes.
    m.groups.insert(GroupId(1), group_one());
    for (id, name, base) in [
        (SALES_TYPE, "Sales", BaseVoucherKind::Sales),
        (PURCHASE_TYPE, "Purchase", BaseVoucherKind::Purchase),
        (CREDIT_NOTE_TYPE, "Credit Note", BaseVoucherKind::CreditNote),
        (RECEIPT_TYPE, "Receipt", BaseVoucherKind::Receipt),
        (DEBIT_NOTE_TYPE, "Debit Note", BaseVoucherKind::DebitNote),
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
            uqc: None,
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
    let parties = [
        (CUSTOMER, (RegistrationType::Regular, Some(KARNATAKA))),
        (SUPPLIER_KA, (RegistrationType::Regular, Some(KARNATAKA))),
        (SUPPLIER_MH, (RegistrationType::Regular, Some(MAHARASHTRA))),
        (SEZ_CUSTOMER, (RegistrationType::Sez, Some(KARNATAKA))),
    ];
    for (id, party) in parties {
        m.ledgers.insert(id, ledger(id, Some(party), None));
    }
    let goods = [
        (SALES18, None, Taxability::Taxable, Some(18)),
        (SALES_EXEMPT, None, Taxability::Exempt, None),
        (SALES_NIL, None, Taxability::NilRated, None),
        (SALES_NON_GST, None, Taxability::NonGst, None),
        (PURCHASE18, Some("482010"), Taxability::Taxable, Some(18)),
        (CAR, Some("870321"), Taxability::Taxable, Some(18)),
        (PURCHASE_ITEM, None, Taxability::Taxable, Some(18)),
    ];
    for (id, hsn, taxability, percent) in goods {
        m.ledgers
            .insert(id, ledger(id, None, Some(class(hsn, taxability, percent))));
    }
    m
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
        place_of_supply: Some(state(KARNATAKA)),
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

/// Item-invoice sale to the customer, place of supply `place`.
fn item_sale(id: u64, on: Date, place: u8, amounts: &[i64]) -> Voucher {
    Voucher {
        party: Some(CUSTOMER),
        place_of_supply: Some(state(place)),
        inventory_lines: amounts.iter().map(|a| inv_line(*a, SALES18)).collect(),
        ..voucher(id, SALES_TYPE, VoucherMode::ItemInvoice, on)
    }
}

/// Accounting-invoice sale: credit lines to the given sales ledgers.
fn ledger_sale(id: u64, on: Date, place: u8, lines: &[(LedgerId, i64)]) -> Voucher {
    Voucher {
        party: Some(CUSTOMER),
        place_of_supply: Some(state(place)),
        ledger_lines: lines.iter().map(|(l, a)| line(*l, *a, true)).collect(),
        ..voucher(id, SALES_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

/// Accounting-invoice purchase from `supplier`, place of supply Karnataka.
fn ledger_purchase(id: u64, on: Date, supplier: LedgerId, ledger: LedgerId, paise: i64) -> Voucher {
    Voucher {
        party: Some(supplier),
        ledger_lines: vec![line(ledger, paise, false)].into(),
        ..voucher(id, PURCHASE_TYPE, VoucherMode::AccountingInvoice, on)
    }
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

/// The books used by most tests (January 2026).
fn january_books() -> Books {
    let jan = date!(2026 - 01 - 15);
    // Item-invoice sale, two lines, intra-state.
    let s1 = item_sale(1, jan, KARNATAKA, &[600_000, 400_000]);
    // Accounting-invoice sale: taxable line and an exempt line, inter-state.
    let s2 = ledger_sale(
        2,
        jan,
        MAHARASHTRA,
        &[(SALES18, 250_050), (SALES_EXEMPT, 100_000)],
    );
    // Dated in February: not in January.
    let s3 = item_sale(3, date!(2026 - 02 - 02), KARNATAKA, &[5_000_000]);
    // Cancelled and optional vouchers are not in the books.
    let s4 = Voucher {
        status: VoucherStatus::Cancelled,
        ..item_sale(4, jan, KARNATAKA, &[7_000_000])
    };
    let s5 = Voucher {
        status: VoucherStatus::Optional,
        ..item_sale(5, jan, KARNATAKA, &[8_000_000])
    };
    // Voucher date in January, supply date in February: time of supply is in February.
    let s6 = {
        let mut v = ledger_sale(6, date!(2026 - 01 - 31), KARNATAKA, &[(SALES18, 9_000_000)]);
        v.rare.supply_date = Some(date!(2026 - 02 - 01));
        v
    };
    // Voucher date in February, supply date in January: time of supply is in January.
    let s7 = {
        let mut v = ledger_sale(7, date!(2026 - 02 - 03), KARNATAKA, &[(SALES18, 100_000)]);
        v.rare.supply_date = Some(date!(2026 - 01 - 31));
        v
    };
    // Eligible accounting-invoice purchase, intra-state.
    let p11 = ledger_purchase(11, jan, SUPPLIER_KA, PURCHASE18, 5_000_000);
    // Eligible item-invoice purchase, inter-state supplier.
    let p13 = Voucher {
        party: Some(SUPPLIER_MH),
        ledger_lines: vec![line(PURCHASE_ITEM, 2_000_050, false)].into(),
        inventory_lines: vec![inv_line(2_000_050, PURCHASE_ITEM)].into(),
        ..voucher(13, PURCHASE_TYPE, VoucherMode::ItemInvoice, jan)
    };
    // Reverse-charge purchase: neither 3.1(a) nor 4(A)(5).
    let p14 = Voucher {
        reverse_charge: true,
        ..ledger_purchase(14, jan, SUPPLIER_KA, PURCHASE18, 3_000_000)
    };
    // February purchase: not in January.
    let p15 = ledger_purchase(
        15,
        date!(2026 - 02 - 10),
        SUPPLIER_KA,
        PURCHASE18,
        6_000_000,
    );
    books_with(vec![s1, s2, s3, s4, s5, s6, s7, p11, p13, p14, p15])
}

/// A motor car purchase in January 2026. Its s.17(5)(a) exceptions depend on use, so the working
/// is Unsupported whenever it is in the period. It is kept out of [`january_books`] for that reason.
fn car_purchase() -> Voucher {
    ledger_purchase(12, date!(2026 - 01 - 15), SUPPLIER_KA, CAR, 10_000_000)
}

fn run(
    books: &Books,
    pack: &RulePack,
    portal: Option<&Gstr3bPortalValues>,
) -> Result<Outcome<Gstr3bWorking>, GstError> {
    build_gstr3b(books, &gstin(), period(), pack, portal)
}

fn value(books: &Books, portal: Option<&Gstr3bPortalValues>) -> Gstr3bWorking {
    match run(books, &pack(true), portal).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn assert_unsupported(books: &Books) {
    match run(books, &pack(true), None).unwrap() {
        Outcome::Unsupported(_) => {}
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

fn amounts(integrated: i64, central: i64, state_ut: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(integrated),
        central: Paise::new(central),
        state_ut: Paise::new(state_ut),
        cess: Paise::ZERO,
    }
}

/// The portal values that agree with the books of `january_books`.
fn agreeing_portal() -> Gstr3bPortalValues {
    Gstr3bPortalValues {
        outward_taxable_value: Paise::new(1_350_050),
        outward_tax: amounts(45_009, 99_000, 99_000),
        itc_all_other: amounts(360_009, 450_000, 450_000),
    }
}

#[test]
fn table_3_1_a_taxable_value_is_the_sum_of_outward_taxable_lines() {
    // provenance: derived — 3B table 3.1(a) = outward taxable supplies other than zero rated,
    // nil rated and exempted. January 2026 vouchers:
    //   S1 item invoice 6,000.00 + 4,000.00 = 10,000.00 taxable at 18%   -> 1,000,000 paise
    //   S2 accounting invoice: 2,500.50 taxable + 1,000.00 exempt        ->   250,050 paise taxable
    //   S7 supplied 31 Jan (voucher dated 3 Feb): 1,000.00 taxable       ->   100,000 paise
    // Left out: S3 (dated Feb), S4 (cancelled), S5 (optional), S6 (supplied 1 Feb).
    // Sum = 1,000,000 + 250,050 + 100,000 = 1,350,050 paise = Rs 13,500.50.
    let w = value(&january_books(), None);
    assert_eq!(w.outward_taxable_value, Paise::new(1_350_050));
    assert_eq!(
        w.outward_vouchers,
        vec![VoucherId(1), VoucherId(2), VoucherId(7)]
    );
}

#[test]
fn table_3_1_a_tax_is_per_head_over_the_taxable_vouchers() {
    // provenance: derived — CGST Act s.9 (intra-state: CGST + SGST) and IGST Act s.5 (inter-state:
    // IGST), 18% = 9% + 9%.
    //   S1 intra-state: 10,000.00 x 9% = 900.00 CGST and 900.00 SGST   -> 90,000 + 90,000 paise
    //   S2 inter-state: 2,500.50 x 18% = 450.09 IGST (the exempt line bears none) -> 45,009 paise
    //   S7 intra-state: 1,000.00 x 9% = 90.00 CGST and 90.00 SGST       ->  9,000 +  9,000 paise
    // Central = 90,000 + 9,000 = 99,000; state = 99,000; integrated = 45,009; cess = 0.
    let w = value(&january_books(), None);
    assert_eq!(w.outward_tax, amounts(45_009, 99_000, 99_000));
    assert_eq!(w.pack_version, "fixture-3b");
    assert_eq!(w.gstin, gstin());
    assert_eq!(w.period, period());
}

#[test]
fn table_4_a_5_is_the_tax_on_eligible_purchases_only() {
    // provenance: derived — 3B table 4(A)(5) = all other ITC; CGST Act s.16(1) allows credit of
    // tax on inputs. The motor car is not in january_books (see a_blocked_motor_car_...).
    //   P11 purchase 50,000.00 (HSN 482010) from a Karnataka supplier: CGST 4,500.00, SGST 4,500.00
    //       -> 450,000 + 450,000 paise, eligible.
    //   P13 item purchase 20,000.50 from a Maharashtra supplier (item HSN 847130): IGST
    //       20,000.50 x 18% = 3,600.09 -> 360,009 paise, eligible.
    // Left out: P14 (reverse charge), P15 (dated February).
    // 4(A)(5): integrated 360,009; central 450,000; state 450,000.
    // Nothing is in the not-claimable row: a line that is blocked or ineligible makes the working
    // Unsupported (blocked) or is rejected by compute (composition and unregistered suppliers),
    // so no line can be reported as a known, not-claimable amount.
    let w = value(&january_books(), None);
    assert_eq!(w.itc_all_other, amounts(360_009, 450_000, 450_000));
    assert_eq!(w.itc_vouchers, vec![VoucherId(11), VoucherId(13)]);
    assert_eq!(w.itc_not_claimable, Gstr3bTaxAmounts::default());
}

#[test]
fn a_blocked_motor_car_makes_the_working_unsupported_not_an_understated_4_a_5() {
    // provenance: derived — CGST Act s.17(5)(a): a motor car's exceptions (further supply,
    // passenger or goods transport, driving training) depend on use, which is not recorded. The
    // credit cannot be called blocked, so the working is Unsupported. A silent 4(A)(5) of zero
    // would be a wrong number, because the car may be claimable.
    let books = books_with(vec![car_purchase()]);
    assert_unsupported(&books);
}

#[test]
fn a_blocked_motor_car_is_unsupported_even_next_to_eligible_purchases() {
    // provenance: derived — the same rule with an eligible purchase in the period: the working as
    // a whole is Unsupported, so the eligible line's credit is not shown as the full 4(A)(5).
    let books = books_with(vec![
        ledger_purchase(
            11,
            date!(2026 - 01 - 15),
            SUPPLIER_KA,
            PURCHASE18,
            5_000_000,
        ),
        car_purchase(),
    ]);
    assert_unsupported(&books);
}

#[test]
fn reverse_charge_purchases_are_listed_not_added() {
    // provenance: derived — reverse-charge purchases are reported in 3B tables 3.1(d) and 4(A)(3),
    // not in 3.1(a) or 4(A)(5); the voucher is named so nothing is dropped silently. P14 is the
    // only purchase under reverse charge in January.
    let w = value(&january_books(), None);
    assert_eq!(w.reverse_charge_purchases, vec![VoucherId(14)]);
}

#[test]
fn no_portal_values_means_no_comparison() {
    // provenance: derived — the card: the comparison column is populated from an injected portal
    // value; with none injected there is nothing to compare.
    let w = value(&january_books(), None);
    assert_eq!(w.comparison, None);
    assert_eq!(
        w.differences(),
        [] as [&ledgerly_gst::gstr3b::ComparisonRow; 0]
    );
}

#[test]
fn agreeing_portal_values_list_no_differences() {
    // provenance: derived — books figures are those of the cases above (taxable value 1,350,050;
    // 3.1(a) tax 45,009 / 99,000 / 99,000; 4(A)(5) 360,009 / 450,000 / 450,000), so a portal that
    // shows the same numbers differs by 0 in every row.
    let portal = agreeing_portal();
    let w = value(&january_books(), Some(&portal));
    let rows = w.comparison.as_ref().unwrap();
    assert_eq!(rows.len(), 9);
    assert_eq!(
        w.differences(),
        [] as [&ledgerly_gst::gstr3b::ComparisonRow; 0]
    );
}

#[test]
fn differences_are_books_minus_portal_and_only_differing_rows_are_listed() {
    // provenance: derived — books taxable value 1,350,050; portal typed as 1,350,000 -> books minus
    // portal = +50 paise. Books 4(A)(5) central 450,000; portal typed as 400,000 -> +50,000.
    // Portal state/UT ITC typed as 460,000 against books 450,000 -> -10,000. Every other row
    // agrees, so exactly three rows are listed, in table order.
    let mut portal = agreeing_portal();
    portal.outward_taxable_value = Paise::new(1_350_000);
    portal.itc_all_other.central = Paise::new(400_000);
    portal.itc_all_other.state_ut = Paise::new(460_000);
    let w = value(&january_books(), Some(&portal));
    let listed: Vec<(Gstr3bField, i64, i64, i64)> = w
        .differences()
        .iter()
        .map(|r| (r.field, r.books.get(), r.portal.get(), r.difference.get()))
        .collect();
    assert_eq!(
        listed,
        vec![
            (Gstr3bField::OutwardTaxableValue, 1_350_050, 1_350_000, 50),
            (Gstr3bField::ItcCentral, 450_000, 400_000, 50_000),
            (Gstr3bField::ItcStateUt, 450_000, 460_000, -10_000),
        ]
    );
}

#[test]
fn an_empty_period_is_a_zero_working() {
    // provenance: derived — no voucher touches the period, so every sum over an empty set is 0.
    let books = books_with(vec![]);
    let w = value(&books, None);
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax, Gstr3bTaxAmounts::default());
    assert_eq!(w.itc_all_other, Gstr3bTaxAmounts::default());
    assert_eq!(w.outward_vouchers, [] as [ledgerly_core::VoucherId; 0]);
}

#[test]
fn the_gstin_must_be_a_registration_of_the_company() {
    // provenance: derived — a working for a GSTIN the company does not hold has no vouchers to
    // draw on; it is an error, not an empty working.
    let books = books_with(vec![]);
    let r = build_gstr3b(&books, &other_gstin(), period(), &pack(true), None);
    assert!(matches!(r, Err(GstError::NotFound { .. })));
}

#[test]
fn a_company_with_two_registrations_is_unsupported() {
    // provenance: derived — a voucher that records no GSTIN cannot be told to be of either of two
    // registrations (never guess). Until round s110 no voucher could record one, so the case was
    // shown on empty books; empty books have nothing to confuse now, so an unrecorded sale is put
    // in them. A company whose vouchers do record theirs is in s110_registrations.rs.
    let sale = item_sale(1, date!(2026 - 01 - 15), KARNATAKA, &[1_000_000]);
    let mut books = books_with(vec![sale]);
    books.company.registrations.push(GstRegistration {
        gstin: other_gstin(),
        state: state(MAHARASHTRA),
        effective_from: date!(2017 - 07 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    });
    assert_unsupported(&books);
}

#[test]
fn a_composition_registration_is_unsupported() {
    // provenance: derived — composition taxpayers file CMP-08 and GSTR-4, not GSTR-3B.
    let mut books = books_with(vec![]);
    books.company.registrations[0].composition = true;
    assert_unsupported(&books);
}

#[test]
fn gst_disabled_is_unsupported() {
    // provenance: derived — with the GST feature off the books carry no GST, so no working.
    let mut books = books_with(vec![]);
    books.company.features.gst = false;
    assert_unsupported(&books);
}

#[test]
fn a_registration_that_starts_after_the_period_is_unsupported() {
    // provenance: derived — the registration is effective 1 Mar 2026; January 2026 is before it,
    // so there is no return for the period.
    let mut books = books_with(vec![]);
    books.company.registrations[0].effective_from = date!(2026 - 03 - 01);
    assert_unsupported(&books);
}

#[test]
fn a_credit_note_that_takes_3_1_a_below_zero_is_unsupported() {
    // provenance: derived — the only 3.1(a) document of January is a credit note of 1,000.00
    // (100,000 paise) on a sale of an earlier month: 3.1(a) would be -100,000, which the portal
    // shows as zero, and no source read says how the rest is carried (round s83): Unsupported.
    let note = Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![line(SALES18, 100_000, false)].into(),
        ..voucher(
            20,
            CREDIT_NOTE_TYPE,
            VoucherMode::AccountingInvoice,
            date!(2026 - 01 - 20),
        )
    };
    assert_unsupported(&books_with(vec![note]));
}

#[test]
fn a_credit_note_outside_the_period_does_not_matter() {
    // provenance: derived — a credit note dated in February is not in the January working.
    let note = Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![line(SALES18, 100_000, false)].into(),
        ..voucher(
            20,
            CREDIT_NOTE_TYPE,
            VoucherMode::AccountingInvoice,
            date!(2026 - 02 - 20),
        )
    };
    let w = value(&books_with(vec![note]), None);
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
}

#[test]
fn an_advance_receipt_in_the_period_is_unsupported() {
    // provenance: pending — tax on an advance depends on the time-of-supply rules (card G12), so
    // the working does not guess whether it belongs in 3.1(a).
    let mut advance = line(CUSTOMER, 100_000, true);
    advance.bills.push(BillAllocation {
        kind: BillRefKind::Advance,
        name: "ADV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(100_000)),
    });
    let receipt = Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![advance].into(),
        ..voucher(
            21,
            RECEIPT_TYPE,
            VoucherMode::AsVoucher,
            date!(2026 - 01 - 20),
        )
    };
    assert_unsupported(&books_with(vec![receipt]));
}

#[test]
fn a_receipt_without_an_advance_is_ignored() {
    // provenance: derived — a receipt against an existing bill settles a debtor; it is not a
    // supply, so it is not in 3.1(a).
    let mut against = line(CUSTOMER, 100_000, true);
    against.bills.push(BillAllocation {
        kind: BillRefKind::Against,
        name: "INV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(100_000)),
    });
    let receipt = Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![against].into(),
        ..voucher(
            21,
            RECEIPT_TYPE,
            VoucherMode::AsVoucher,
            date!(2026 - 01 - 20),
        )
    };
    let w = value(&books_with(vec![receipt]), None);
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
}

#[test]
fn an_outward_supply_under_reverse_charge_is_unsupported() {
    // provenance: pending — where tax paid by the recipient is reported is not derived here.
    let sale = Voucher {
        reverse_charge: true,
        ..item_sale(30, date!(2026 - 01 - 15), KARNATAKA, &[100_000])
    };
    assert_unsupported(&books_with(vec![sale]));
}

#[test]
fn a_supply_to_an_sez_party_is_unsupported() {
    // provenance: derived — a supply to an SEZ is zero-rated (IGST Act s.16(1)(b)) and belongs in
    // table 3.1(b), not 3.1(a); this working does not fill 3.1(b), so it must not drop the
    // voucher silently: Unsupported.
    let sale = Voucher {
        party: Some(SEZ_CUSTOMER),
        ..item_sale(31, date!(2026 - 01 - 15), KARNATAKA, &[100_000])
    };
    assert_unsupported(&books_with(vec![sale]));
}

#[test]
fn a_payment_dated_before_the_invoice_without_a_supply_date_is_unsupported() {
    // provenance: pending — the time of supply moves with an earlier payment (CGST Act s.12/s.13),
    // which card G12 will decide; until then the period of the supply is unknown.
    let sale = {
        let mut v = item_sale(32, date!(2026 - 01 - 15), KARNATAKA, &[100_000]);
        v.rare.payment_date = Some(date!(2025 - 12 - 20));
        v
    };
    // The payment is in December and the invoice in January: January's working cannot place it.
    assert_unsupported(&books_with(vec![sale]));
}

#[test]
fn a_pack_without_blocked_categories_makes_a_taxable_purchase_unsupported() {
    // provenance: derived — engineering rule A8: an unverifiable blocked category means "not
    // blocked" cannot be claimed, so any taxable purchase in the period makes the working
    // Unsupported (the fixture pack has the slabs but no itc.blocked.* entries).
    let books = books_with(vec![ledger_purchase(
        1,
        date!(2026 - 01 - 15),
        SUPPLIER_KA,
        PURCHASE18,
        5_000_000,
    )]);
    assert!(matches!(
        run(&books, &pack(false), None).unwrap(),
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_sale_in_a_period_with_no_verified_rate_is_unsupported() {
    // provenance: derived — the fixture item's GST details and the pack's slabs both start 2025-09-22, so a supply on
    // 2025-06-01 has no verified rate and G4 returns Unsupported; the working passes it on.
    let books = books_with(vec![item_sale(
        1,
        date!(2025 - 06 - 01),
        KARNATAKA,
        &[100_000],
    )]);
    let june = Period::new(date!(2025 - 06 - 01), date!(2025 - 06 - 30)).unwrap();
    let r = build_gstr3b(&books, &gstin(), june, &pack(true), None).unwrap();
    assert!(matches!(r, Outcome::Unsupported(_)));
}

#[test]
fn voucher_order_does_not_change_the_working() {
    // provenance: derived — rule A7: same input, same output. The books keep vouchers in a
    // BTreeMap by id, so inserting them in reverse gives the same working.
    let books = january_books();
    let mut reversed = books_with(vec![]);
    for (id, v) in books.vouchers.iter().rev() {
        reversed.vouchers.insert(*id, v.clone());
    }
    assert_eq!(value(&books, None), value(&reversed, None));
}

// Explicit settings on the motor car (round-3 fix). Provenance: derived, Tally ineligible-ITC page
// (https://help.tallysolutions.com/docs/te9rel66/Tax_India/gst/gst_accounting_for_ineligible_itc.htm,
// read 2026-11-21). The car's tax is 9,000.00 CGST and 9,000.00 SGST = 900,000 paise each.

#[test]
fn a_motor_car_marked_ineligible_on_its_ledger_goes_to_the_not_claimable_row() {
    // provenance: derived — the purchase ledger is marked Yes, so the credit is ineligible.
    let mut books = books_with(vec![car_purchase()]);
    books.masters.ledgers.get_mut(&CAR).unwrap().ineligible_itc = Some(true);
    let w = value(&books, None);
    assert_eq!(w.itc_all_other, Gstr3bTaxAmounts::default());
    assert_eq!(w.itc_vouchers, Vec::<VoucherId>::new());
    assert_eq!(w.itc_not_claimable, amounts(0, 900_000, 900_000));
}

#[test]
fn a_motor_car_marked_eligible_on_its_ledger_is_claimed() {
    // provenance: derived — the purchase ledger is marked No (explicit user setting), so the HSN
    // rule (s.17(5)(a) fixture) does not apply and the credit is claimed in 4(A)(5).
    let mut books = books_with(vec![car_purchase()]);
    books.masters.ledgers.get_mut(&CAR).unwrap().ineligible_itc = Some(false);
    let w = value(&books, None);
    assert_eq!(w.itc_all_other, amounts(0, 900_000, 900_000));
    assert_eq!(w.itc_vouchers, vec![VoucherId(12)]);
}

// ---------------------------------------------------------------- round s23: 3.1(c), 3.1(e), deemed exports
//
// provenance (all three tests): derived — the GST portal's GSTR-3B help page
// (https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read 2026-11-28) fills 3.1(a) from
// GSTR-1 tables 4A and 6C ("Deemed exports"), 3.1(c) with "Nil rated and exempted supplies
// (columns 2 and 3)" of GSTR-1 table 8, and 3.1(e) with "Non-GST outward supplies (column 4)".

#[test]
fn table_3_1_c_is_the_value_of_nil_rated_and_exempt_lines() {
    // provenance: derived — January books: S2 has an exempt line of 1,000.00 = 100,000 paise and
    // no other voucher in the period has a nil-rated, exempt or non-GST line.
    let w = value(&january_books(), None);
    assert_eq!(w.outward_nil_exempt_value, Paise::new(100_000));
    assert_eq!(w.outward_non_gst_value, Paise::ZERO);
    assert_eq!(w.other_outward_vouchers, vec![VoucherId(2)]);
    // 3.1(a) is unchanged by the exempt line (see the 3.1(a) tests above).
    assert_eq!(w.outward_taxable_value, Paise::new(1_350_050));
}

#[test]
fn nil_rated_goes_to_3_1_c_and_non_gst_to_3_1_e() {
    // provenance: derived — one January sale with nil-rated 500.00, exempt 100.00 and non-GST
    // 700.00 lines: 3.1(c) = 50,000 + 10,000 = 60,000 paise; 3.1(e) = 70,000 paise; nothing
    // in 3.1(a) and no tax.
    let s = ledger_sale(
        30,
        date!(2026 - 01 - 20),
        KARNATAKA,
        &[
            (SALES_NIL, 50_000),
            (SALES_EXEMPT, 10_000),
            (SALES_NON_GST, 70_000),
        ],
    );
    let w = value(&books_with(vec![s]), None);
    assert_eq!(w.outward_nil_exempt_value, Paise::new(60_000));
    assert_eq!(w.outward_non_gst_value, Paise::new(70_000));
    assert_eq!(w.other_outward_vouchers, vec![VoucherId(30)]);
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax, amounts(0, 0, 0));
}

#[test]
fn a_deemed_export_is_in_3_1_a() {
    // provenance: derived — the help page puts GSTR-1 6C (deemed exports) in 3.1(a). A deemed
    // export of 1,000.00 at 18% to the regular customer in Karnataka: 1,000.00 x 9% = 90.00 CGST
    // and 90.00 SGST (CGST Act s.9; the recipient's refund route does not change the tax).
    let mut s = ledger_sale(31, date!(2026 - 01 - 20), KARNATAKA, &[(SALES18, 100_000)]);
    s.rare.extra.insert(
        ledgerly_gst::classify::SUPPLY_OPTION_KEY.to_owned(),
        "deemed_export".to_owned(),
    );
    let w = value(&books_with(vec![s]), None);
    assert_eq!(w.outward_taxable_value, Paise::new(100_000));
    assert_eq!(w.outward_tax, amounts(0, 9_000, 9_000));
    assert_eq!(w.outward_vouchers, vec![VoucherId(31)]);
}

// ---- S23 round 2: table 3.1(b), zero-rated outward supplies ----
//
// Source: GST portal FAQ "Form GSTR-3B" (https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm,
// read 2026-11-28): table 3.1(b) is filled from GSTR-1 tables 6A (exports) and 6B (SEZ
// supplies), with their notes and amendments. Tax: IGST Act s.7(5)(a)/(b) (inter-State: IGST)
// and s.16(3)/(4) (under LUT no tax; on payment IGST at the rate).

const OVERSEAS_CUSTOMER: LedgerId = LedgerId(15);
const EXPORT_SALES: LedgerId = LedgerId(27);

fn zero_rated_books(vouchers: Vec<Voucher>) -> Books {
    let mut b = books_with(vouchers);
    b.masters.ledgers.insert(
        OVERSEAS_CUSTOMER,
        ledger(
            OVERSEAS_CUSTOMER,
            Some((RegistrationType::Overseas, None)),
            None,
        ),
    );
    b.masters.ledgers.insert(
        EXPORT_SALES,
        ledger(
            EXPORT_SALES,
            None,
            Some(class(Some("8471"), Taxability::Taxable, Some(18))),
        ),
    );
    b
}

fn zero_rated_sale(id: u64, party: LedgerId, option: &str) -> Voucher {
    let mut s = Voucher {
        party: Some(party),
        ..ledger_sale(
            id,
            date!(2026 - 01 - 20),
            KARNATAKA,
            &[(EXPORT_SALES, 100_000)],
        )
    };
    if party == OVERSEAS_CUSTOMER {
        s.place_of_supply = None;
    }
    s.rare.extra.insert(
        ledgerly_gst::classify::SUPPLY_OPTION_KEY.to_owned(),
        option.to_owned(),
    );
    s
}

#[test]
fn table_3_1_b_holds_sez_supplies_and_exports_with_and_without_payment() {
    // provenance: derived — four zero-rated sales of 1,000.00 (100,000 paise) at 18%:
    // SEZ with payment IGST 180.00, SEZ under LUT 0, export with payment 180.00, export under
    // LUT 0. 3.1(b) value = 4 x 100,000 = 400,000 paise; IGST = 18,000 + 18,000 = 36,000 paise;
    // no central or state tax (inter-State, s.7(5)). 3.1(a) holds none of them.
    let w = value(
        &zero_rated_books(vec![
            zero_rated_sale(41, SEZ_CUSTOMER, "with_payment"),
            zero_rated_sale(42, SEZ_CUSTOMER, "under_lut"),
            zero_rated_sale(43, OVERSEAS_CUSTOMER, "with_payment"),
            zero_rated_sale(44, OVERSEAS_CUSTOMER, "under_lut"),
        ]),
        None,
    );
    assert_eq!(w.zero_rated_value, Paise::new(400_000));
    assert_eq!(w.zero_rated_tax, amounts(36_000, 0, 0));
    assert_eq!(
        w.zero_rated_vouchers,
        vec![VoucherId(41), VoucherId(42), VoucherId(43), VoucherId(44)]
    );
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax, amounts(0, 0, 0));
    assert_eq!(w.outward_vouchers, [] as [VoucherId; 0]);
}

#[test]
fn a_zero_rated_sale_beside_a_domestic_sale_keeps_3_1_a_to_the_domestic_one() {
    // provenance: derived — the domestic sale of 1,000.00 at 18% in Karnataka is 3.1(a): CGST
    // 90.00 and SGST 90.00 (9,000 paise each); the SEZ sale under LUT is 3.1(b): value 100,000,
    // no tax.
    let w = value(
        &zero_rated_books(vec![
            ledger_sale(45, date!(2026 - 01 - 20), KARNATAKA, &[(SALES18, 100_000)]),
            zero_rated_sale(46, SEZ_CUSTOMER, "under_lut"),
        ]),
        None,
    );
    assert_eq!(w.outward_taxable_value, Paise::new(100_000));
    assert_eq!(w.outward_tax, amounts(0, 9_000, 9_000));
    assert_eq!(w.zero_rated_value, Paise::new(100_000));
    assert_eq!(w.zero_rated_tax, amounts(0, 0, 0));
    assert_eq!(w.zero_rated_vouchers, vec![VoucherId(46)]);
}

#[test]
fn the_outward_tax_to_pay_adds_the_tax_paid_on_zero_rated_supplies() {
    // provenance: derived — the tax payable that table 6.1 sets off is the tax on every outward
    // supply the return declares, so 3.1(b)'s IGST is payable beside 3.1(a)'s (IGST Act s.16(3)(b)
    // as substituted by the Finance Act 2021: a supply "on payment of integrated tax", read
    // 2026-11-28 at https://www.advocatekhoj.com/library/bareacts/integratedgst2017/16.php).
    // Domestic sale 1,000.00 at 18%: CGST 90.00 and SGST 90.00; SEZ sale with payment 1,000.00 at
    // 18%: IGST 180.00. To pay: IGST 18,000, CGST 9,000, SGST 9,000 paise.
    let w = value(
        &zero_rated_books(vec![
            ledger_sale(47, date!(2026 - 01 - 20), KARNATAKA, &[(SALES18, 100_000)]),
            zero_rated_sale(48, SEZ_CUSTOMER, "with_payment"),
        ]),
        None,
    );
    assert_eq!(
        w.outward_tax_payable().unwrap(),
        amounts(18_000, 9_000, 9_000)
    );
}

// ---- round s82: credit notes on SEZ and export supplies reduce 3.1(b) ----
//
// Source: the same GSTR-3B help FAQ 6 (read 2026-12-20): 3.1(b) is filled from tables 6A and 6B
// and the notes of table 9B "pertaining to invoices declared in Table-6A,6B". A note counts only
// when GSTR-1 places it: its invoice is found through the note's reference and has its nature.

/// The zero-rated books with a GSTIN on the SEZ customer (GSTR-1 reports an SEZ party by it).
fn note_books(vouchers: Vec<Voucher>) -> Books {
    let mut b = zero_rated_books(vouchers);
    if let Some(party) = b
        .masters
        .ledgers
        .get_mut(&SEZ_CUSTOMER)
        .and_then(|l| l.party.as_mut())
    {
        party.gstin = Some(Gstin::parse("24AAACB1111C1ZT").unwrap());
    }
    b
}

/// A credit note of `paise` to `party` under `option`, naming `reference`.
fn zero_rated_note(
    id: u64,
    party: LedgerId,
    paise: i64,
    option: &str,
    reference: Option<&str>,
) -> Voucher {
    let mut n = Voucher {
        party: Some(party),
        ledger_lines: vec![line(EXPORT_SALES, paise, false)].into(),
        reference: reference.map(Into::into),
        ..voucher(
            id,
            CREDIT_NOTE_TYPE,
            VoucherMode::AccountingInvoice,
            date!(2026 - 01 - 25),
        )
    };
    if party == OVERSEAS_CUSTOMER {
        n.place_of_supply = None;
    }
    n.rare.extra.insert(
        ledgerly_gst::classify::SUPPLY_OPTION_KEY.to_owned(),
        option.to_owned(),
    );
    n
}

fn assert_unsupported_with(books: &Books, part: &str) {
    match run(books, &pack(true), None).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains(part), "{}", u.reason),
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn a_credit_note_on_an_sez_supply_takes_its_value_and_igst_off_3_1_b() {
    // provenance: derived — SEZ sale 41 with payment 100,000 paise (IGST 18,000), export 42 under
    // LUT 100,000 (no IGST); credit note 43 on sale 41 for 40,000 (IGST 18% = 7,200). 3.1(b)
    // value = 100,000 + 100,000 - 40,000 = 160,000; IGST = 18,000 - 7,200 = 10,800.
    let w = value(
        &note_books(vec![
            zero_rated_sale(41, SEZ_CUSTOMER, "with_payment"),
            zero_rated_sale(42, OVERSEAS_CUSTOMER, "under_lut"),
            zero_rated_note(43, SEZ_CUSTOMER, 40_000, "with_payment", Some("41")),
        ]),
        None,
    );
    assert_eq!(w.zero_rated_value, Paise::new(160_000));
    assert_eq!(w.zero_rated_tax, amounts(10_800, 0, 0));
    assert_eq!(
        w.zero_rated_vouchers,
        vec![VoucherId(41), VoucherId(42), VoucherId(43)]
    );
}

#[test]
fn a_credit_note_on_an_export_of_an_earlier_period_reduces_this_periods_3_1_b() {
    // provenance: derived — export 44 with payment is dated 10 Dec 2025 (not in January); SEZ
    // sale 45 with payment in January: 100,000 (IGST 18,000). Credit note 46 of 25 Jan names
    // export 44 with its date: 30,000 (IGST 5,400). January's 3.1(b): value 100,000 - 30,000 =
    // 70,000; IGST 18,000 - 5,400 = 12,600.
    let mut export = zero_rated_sale(44, OVERSEAS_CUSTOMER, "with_payment");
    export.date = date!(2025 - 12 - 10);
    let mut note = zero_rated_note(46, OVERSEAS_CUSTOMER, 30_000, "with_payment", Some("44"));
    note.reference_date = Some(date!(2025 - 12 - 10));
    let w = value(
        &note_books(vec![
            export,
            zero_rated_sale(45, SEZ_CUSTOMER, "with_payment"),
            note,
        ]),
        None,
    );
    assert_eq!(w.zero_rated_value, Paise::new(70_000));
    assert_eq!(w.zero_rated_tax, amounts(12_600, 0, 0));
}

#[test]
fn credit_notes_that_take_3_1_b_below_zero_give_the_figure_with_its_sign() {
    // provenance: derived (round s111 replaced the refusal) — table 3.1 takes negative values
    // "from September, 2024" (GST portal manual "Create and Submit GSTR-3B",
    // https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm, read 2026-12-25).
    // The only 3.1(b) document of January 2026 is a note of 30,000 paise on an export of December
    // with payment: value -30,000, IGST -(30,000 x 18%) = -5,400.
    let mut export = zero_rated_sale(44, OVERSEAS_CUSTOMER, "with_payment");
    export.date = date!(2025 - 12 - 10);
    let note = zero_rated_note(46, OVERSEAS_CUSTOMER, 30_000, "with_payment", Some("44"));
    let w = value(&note_books(vec![export, note]), None);
    assert_eq!(w.zero_rated_value, Paise::new(-30_000));
    assert_eq!(w.zero_rated_tax, amounts(-5_400, 0, 0));
    assert!(w.outward_below_zero());
}

#[test]
fn a_zero_rated_credit_note_that_gstr_1_cannot_place_is_unsupported() {
    // provenance: derived — a note with no reference, and one whose nature (under LUT) differs
    // from its invoice's (with payment), are not placed in GSTR-1, so 3.1(b) does not count them
    // and the working says so rather than show a figure the return lacks.
    assert_unsupported_with(
        &note_books(vec![
            zero_rated_sale(41, SEZ_CUSTOMER, "with_payment"),
            zero_rated_note(43, SEZ_CUSTOMER, 40_000, "with_payment", None),
        ]),
        "names no original invoice",
    );
    assert_unsupported_with(
        &note_books(vec![
            zero_rated_sale(41, SEZ_CUSTOMER, "with_payment"),
            zero_rated_note(43, SEZ_CUSTOMER, 40_000, "under_lut", Some("41")),
        ]),
        "an SEZ supply with payment of IGST",
    );
}

// ---- table 3.2: inter-State supplies to unregistered, composition and UIN recipients ----------

const UNREGISTERED_MH: LedgerId = LedgerId(30);
const COMPOSITION_MH: LedgerId = LedgerId(31);
const UIN_DL: LedgerId = LedgerId(32);
const GUJARAT: u8 = 24;
const DELHI: u8 = 7;

fn table_3_2_books(vouchers: Vec<Voucher>) -> Books {
    let mut b = books_with(vouchers);
    for (id, registration, st) in [
        (UNREGISTERED_MH, RegistrationType::Unregistered, MAHARASHTRA),
        (COMPOSITION_MH, RegistrationType::Composition, MAHARASHTRA),
        (UIN_DL, RegistrationType::Uin, DELHI),
    ] {
        b.masters
            .ledgers
            .insert(id, ledger(id, Some((registration, Some(st))), None));
    }
    b
}

fn sale_to(id: u64, party: Option<LedgerId>, place: u8, paise: i64) -> Voucher {
    Voucher {
        party,
        ..ledger_sale(id, date!(2026 - 01 - 20), place, &[(SALES18, paise)])
    }
}

fn supply(recipient: InterStateRecipient, place: u8, taxable: i64, igst: i64) -> InterStateSupply {
    InterStateSupply {
        recipient,
        place_of_supply: state(place),
        taxable_value: Paise::new(taxable),
        igst: Paise::new(igst),
    }
}

#[test]
fn table_3_2_lists_inter_state_supplies_to_unregistered_and_composition_buyers_by_place() {
    // provenance: derived — CBIC Circular 170/02/2022-GST para 3.2 and 3.3 (read 2026-11-28,
    // https://www.gstcouncil.gov.in/sites/default/files/2024-06/cir-170-02-2022-cgst.pdf): Table
    // 3.2 holds inter-State supplies to unregistered persons, composition taxable persons and UIN
    // holders "place of supply-wise", although they are already part of Table 3.1. The company is
    // in Karnataka; every sale is at 18%, so IGST = 18% of the value:
    // 51 unregistered, Maharashtra, 1,000.00 -> IGST 180.00; 52 no party (an unregistered buyer,
    // as GSTR-1 treats it), Gujarat, 2,000.00 -> 360.00; 53 unregistered, Maharashtra, 500.00 ->
    // 90.00; 54 composition, Maharashtra, 1,000.00 -> 180.00. Not in 3.2: 56 unregistered within
    // Karnataka (intra-State) and 57 a regular customer in Maharashtra. Rows: unregistered 24
    // (2,000.00 / 360.00), unregistered 27 (1,500.00 / 270.00), composition 27. 3.1(a) holds all
    // six sales: 6,500.00. (A sale to a UIN holder is Unsupported in G6, see the next test.)
    let w = value(
        &table_3_2_books(vec![
            sale_to(51, Some(UNREGISTERED_MH), MAHARASHTRA, 100_000),
            sale_to(52, None, GUJARAT, 200_000),
            sale_to(53, Some(UNREGISTERED_MH), MAHARASHTRA, 50_000),
            sale_to(54, Some(COMPOSITION_MH), MAHARASHTRA, 100_000),
            sale_to(56, Some(UNREGISTERED_MH), KARNATAKA, 100_000),
            sale_to(57, Some(CUSTOMER), MAHARASHTRA, 100_000),
        ]),
        None,
    );
    assert_eq!(
        w.inter_state_supplies,
        Outcome::Value(vec![
            supply(InterStateRecipient::Unregistered, GUJARAT, 200_000, 36_000),
            supply(
                InterStateRecipient::Unregistered,
                MAHARASHTRA,
                150_000,
                27_000
            ),
            supply(
                InterStateRecipient::Composition,
                MAHARASHTRA,
                100_000,
                18_000
            ),
        ])
    );
    assert_eq!(w.outward_taxable_value, Paise::new(650_000));
}

#[test]
fn a_sale_to_a_uin_holder_leaves_the_working_unsupported() {
    // provenance: derived (rule "never a wrong number") — G6 does not classify a supply to a UIN
    // holder, so its table (3.1(a) and 3.2) cannot be filled and nothing is shown.
    assert_unsupported(&table_3_2_books(vec![sale_to(
        55,
        Some(UIN_DL),
        DELHI,
        100_000,
    )]));
}

#[test]
fn an_inter_state_sale_to_a_uin_holder_with_a_uin_is_a_3_2_row_and_an_intra_state_one_is_not() {
    // provenance: derived — CBIC Circular 170/02/2022-GST para 3.2 and 3.3 (read 2026-11-28, link
    // above): Table 3.2 holds inter-State supplies to UIN holders place of supply-wise. Karnataka
    // company, 18% sale of 1,000.00 (100,000 paise): to Delhi IGST 180.00 (18,000 paise), a 3.2
    // row for Delhi; within Karnataka CGST + SGST, no 3.2 row. Both stay in 3.1(a): 100,000 and
    // 100,000. The UIN is made up to the `22YYAAA99999UN*` (see `ledgerly_core::Uin`) layout (registration FAQ MF-15,
    // read 2026-12-20).
    let mut b = table_3_2_books(vec![sale_to(55, Some(UIN_DL), DELHI, 100_000)]);
    if let Some(p) = b
        .masters
        .ledgers
        .get_mut(&UIN_DL)
        .and_then(|l| l.party.as_mut())
    {
        p.uin = Some(Uin::parse("0724XYZ00124UN2").unwrap());
    }
    let w = value(&b, None);
    assert_eq!(
        w.inter_state_supplies,
        Outcome::Value(vec![supply(
            InterStateRecipient::Uin,
            DELHI,
            100_000,
            18_000
        )])
    );
    assert_eq!(w.outward_taxable_value, Paise::new(100_000));
    let b = {
        let mut b = table_3_2_books(vec![sale_to(56, Some(UIN_DL), KARNATAKA, 100_000)]);
        if let Some(p) = b
            .masters
            .ledgers
            .get_mut(&UIN_DL)
            .and_then(|l| l.party.as_mut())
        {
            p.uin = Some(Uin::parse("0724XYZ00124UN2").unwrap());
        }
        b
    };
    let w = value(&b, None);
    assert_eq!(w.inter_state_supplies, Outcome::Value(vec![]));
    assert_eq!(w.outward_taxable_value, Paise::new(100_000));
}

// ---- table 5: exempt, nil rated and non-GST inward supplies ------------------------------------

const PURCHASE_EXEMPT: LedgerId = LedgerId(33);
const PURCHASE_NIL: LedgerId = LedgerId(34);
const PURCHASE_NON_GST: LedgerId = LedgerId(35);

fn table_5_books(vouchers: Vec<Voucher>) -> Books {
    let mut b = books_with(vouchers);
    for (id, taxability) in [
        (PURCHASE_EXEMPT, Taxability::Exempt),
        (PURCHASE_NIL, Taxability::NilRated),
        (PURCHASE_NON_GST, Taxability::NonGst),
    ] {
        b.masters
            .ledgers
            .insert(id, ledger(id, None, Some(class(None, taxability, None))));
    }
    b
}

#[test]
fn table_5_splits_exempt_nil_and_non_gst_purchases_into_inter_and_intra_state() {
    // provenance: derived — GSTN manual "Create and Submit GSTR-3B" (read 2026-11-28,
    // https://tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm): Table 5 row (a)
    // "From suppliers under composition scheme, Supplies exempt from tax and Nil rated supplies",
    // row (b) "Supplies which are not covered under GST Act", each "Inter-state" and
    // "Intra-state". Place of supply Karnataka (the fixture's default): the Karnataka supplier's
    // purchases are intra-State, the Maharashtra supplier's inter-State (IGST Act s.7, s.8).
    // 61 exempt from Karnataka 1,000.00 and 62 nil rated from Karnataka 500.00 -> (a) intra
    // 1,500.00; 63 exempt from Maharashtra 2,000.00 -> (a) inter 2,000.00; 64 non-GST from
    // Maharashtra 300.00 -> (b) inter; 65 non-GST from Karnataka 400.00 -> (b) intra. 4(A)(5)
    // holds nothing: no tax was charged.
    let jan = date!(2026 - 01 - 20);
    let w = value(
        &table_5_books(vec![
            ledger_purchase(61, jan, SUPPLIER_KA, PURCHASE_EXEMPT, 100_000),
            ledger_purchase(62, jan, SUPPLIER_KA, PURCHASE_NIL, 50_000),
            ledger_purchase(63, jan, SUPPLIER_MH, PURCHASE_EXEMPT, 200_000),
            ledger_purchase(64, jan, SUPPLIER_MH, PURCHASE_NON_GST, 30_000),
            ledger_purchase(65, jan, SUPPLIER_KA, PURCHASE_NON_GST, 40_000),
        ]),
        None,
    );
    assert_eq!(
        w.inward_exempt,
        InwardExemptSupplies {
            exempt_nil_composition: InterIntra {
                inter_state: Paise::new(200_000),
                intra_state: Paise::new(150_000),
            },
            non_gst: InterIntra {
                inter_state: Paise::new(30_000),
                intra_state: Paise::new(40_000),
            },
        }
    );
    assert_eq!(w.itc_all_other, Gstr3bTaxAmounts::default());
}

/// A purchase of 10,000.00 (HSN 482010) from the Karnataka supplier whose invoice line the user
/// marked ineligible for input credit, beside the eligible 50,000.00 purchase P11.
fn marked_books() -> Books {
    let jan = date!(2026 - 01 - 15);
    let mut marked = ledger_purchase(16, jan, SUPPLIER_KA, PURCHASE18, 1_000_000);
    marked.ledger_lines.first_mut().unwrap().rare.ineligible_itc = Some(true);
    books_with(vec![
        ledger_purchase(11, jan, SUPPLIER_KA, PURCHASE18, 5_000_000),
        marked,
    ])
}

#[test]
fn credit_marked_ineligible_is_in_4_a_5_and_reversed_in_4_b_1() {
    // provenance: derived — CBIC Circular 170/02/2022-GST (6 July 2022; read 2026-11-28 at
    // gstcouncil.gov.in/sites/default/files/2024-06/cir-170-02-2022-cgst.pdf) para 4.3 A: table
    // 4(A) holds the credit "including ineligible ITC"; para 4.3 B: ITC ineligible under s.17(5)
    // is reversed in 4(B)(1); para 4.3 D: 4(C) = 4(A) - [4(B)(1) + 4(B)(2)]. The help page "GSTR-3B
    // report" (help.tallysolutions.com/gstr-3b-report/, read 2026-11-28) lists purchases with
    // "Is ineligible for input credit?" enabled under 4(D)(1) "As per section 17(5)" of its
    // report, and says those details "will be reported in section 4B.1 (ITC Reversed) instead of
    // section 4D.1".
    //   P11 50,000.00 at 9% + 9%: CGST 4,500.00, SGST 4,500.00 (450,000 paise each), eligible.
    //   P16 10,000.00 at 9% + 9%: CGST 900.00, SGST 900.00 (90,000 paise each), marked.
    //   4(A)(5) = 450,000 + 90,000 = 540,000 each; 4(B)(1) = 90,000 each;
    //   4(C) = 540,000 - 90,000 = 450,000 each (no reverse charge, so 4(A)(3) is 0).
    // The claimable credit itc_all_other stays 450,000 each.
    let w = value(&marked_books(), None);
    assert_eq!(w.itc_all_other, amounts(0, 450_000, 450_000));
    assert_eq!(w.itc_permanent_reversal, amounts(0, 90_000, 90_000));
    assert_eq!(
        w.itc_table_4,
        Outcome::Value(ItcTable4 {
            reverse_charge: Gstr3bTaxAmounts::default(),
            all_other: amounts(0, 540_000, 540_000),
            reversed_permanently: amounts(0, 90_000, 90_000),
            net_before_4b2: amounts(0, 450_000, 450_000),
            reversed_other: Gstr3bTaxAmounts::default(),
            reclaimed: Gstr3bTaxAmounts::default(),
            ineligible_other: Gstr3bTaxAmounts::default(),
            reversed_rule_37: no_frequency(),
            reclaimable: no_frequency(),
        })
    );
}

#[test]
fn the_portal_4_a_5_is_compared_with_the_credit_before_reversal() {
    // provenance: derived — Circular 170/02/2022-GST para 4.3 A (read 2026-11-28): the portal's
    // 4(A)(5) is filled from GSTR-2B and includes ineligible credit, so a portal showing the
    // books' 4(A)(5) of 540,000 each (see credit_marked_ineligible_is_in_4_a_5_and_reversed_in_4_b_1)
    // differs in no row.
    let portal = Gstr3bPortalValues {
        outward_taxable_value: Paise::ZERO,
        outward_tax: Gstr3bTaxAmounts::default(),
        itc_all_other: amounts(0, 540_000, 540_000),
    };
    let w = value(&marked_books(), Some(&portal));
    assert_eq!(
        w.differences(),
        [] as [&ledgerly_gst::gstr3b::ComparisonRow; 0]
    );
}

#[test]
fn eligible_and_marked_lines_on_one_invoice_whose_rounding_splits_leave_table_4_unsupported() {
    // provenance: derived — the invoice's tax per head is rounded once (G4). Two lines of 0.25
    // at 9% + 9% bear 0.0225 each: the invoice's CGST is 0.045 -> 0.05 (half away from zero),
    // but the eligible line alone rounds to 0.02 and the marked line to 0.02, 0.04 in all. No
    // rule says how the invoice's tax is split between 4(B)(1) and the rest, so table 4 is
    // Unsupported rather than off by a paisa; the claimable credit is still 0.02.
    let jan = date!(2026 - 01 - 15);
    let mut v = ledger_purchase(16, jan, SUPPLIER_KA, PURCHASE18, 25);
    let mut marked = line(PURCHASE18, 25, false);
    marked.rare.ineligible_itc = Some(true);
    v.push_ledger_line(marked);
    let w = value(&books_with(vec![v]), None);
    assert_eq!(w.itc_all_other, amounts(0, 2, 2));
    assert!(matches!(w.itc_table_4, Outcome::Unsupported(_)));
}

#[test]
fn the_portal_4_a_5_is_compared_with_each_invoices_tax_rounded_once_even_when_table_4_is_unsupported()
 {
    // provenance: derived — the invoice's tax per head is rounded once (G4), and the portal's
    // 4(A)(5) holds the invoice's whole input tax, ineligible included (Circular
    // 170/02/2022-GST para 4.3 A, read 2026-11-28). The invoice of
    // eligible_and_marked_lines_on_one_invoice_whose_rounding_splits_leave_table_4_unsupported
    // has CGST and SGST of 0.045 each, rounded half away from zero to 0.05: 5 paise each, not the
    // 2 + 2 = 4 of its parts. A portal showing 5 paise per head differs in no row.
    let jan = date!(2026 - 01 - 15);
    let mut v = ledger_purchase(16, jan, SUPPLIER_KA, PURCHASE18, 25);
    let mut marked = line(PURCHASE18, 25, false);
    marked.rare.ineligible_itc = Some(true);
    v.push_ledger_line(marked);
    let portal = Gstr3bPortalValues {
        outward_taxable_value: Paise::ZERO,
        outward_tax: Gstr3bTaxAmounts::default(),
        itc_all_other: amounts(0, 5, 5),
    };
    let w = value(&books_with(vec![v]), Some(&portal));
    assert_eq!(w.itc_available_all_other, amounts(0, 5, 5));
    assert_eq!(
        w.differences(),
        [] as [&ledgerly_gst::gstr3b::ComparisonRow; 0]
    );
}

// ---- round s83: ordinary credit notes reduce 3.1(a) and table 3.2 ----
//
// Source: GSTR-3B help FAQ 6 (https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read
// 2026-12-20): 3.1(a) is filled from GSTR-1 tables 4A to 11 and the notes of 9A to 9C, 3.2 from
// 5A, 7B_1 and the same notes; "Negative values, if any, shall not be considered in the table and
// system will provide the value as zero". Every case: 18% = 9% + 9% intra-State, 18% IGST
// inter-State; 5% = 2.5% + 2.5%. A note counts only where GSTR-1 places it.

const SALES5: LedgerId = LedgerId(40);

/// Books for the notes: a GSTIN on the registered customer (GSTR-1 reports it), a 5% sales ledger.
fn note_books_3a(vouchers: Vec<Voucher>) -> Books {
    let mut b = table_3_2_books(vouchers);
    if let Some(p) = b
        .masters
        .ledgers
        .get_mut(&CUSTOMER)
        .and_then(|l| l.party.as_mut())
    {
        p.gstin = Some(Gstin::parse("24AAACB1111C1ZT").unwrap());
    }
    if let Some(p) = b
        .masters
        .ledgers
        .get_mut(&COMPOSITION_MH)
        .and_then(|l| l.party.as_mut())
    {
        p.gstin = Some(other_gstin());
    }
    b.masters.ledgers.insert(
        SALES5,
        ledger(
            SALES5,
            None,
            Some(class(None, Taxability::Taxable, Some(5))),
        ),
    );
    b
}

/// The slabs, the B2CL threshold (Rs 1,00,000), as GSTR-1 needs it for an inter-State note, and the
/// blocked categories.
fn pack_3a() -> RulePack {
    let text = "version = \"fixture-s83\"\n\
        [[entry]]\nid = \"slab.five\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"5\"\ncgst_percent = \"2.5\"\nsgst_percent = \"2.5\"\n\
        [[entry]]\nid = \"slab.eighteen\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"18\"\ncgst_percent = \"9\"\nsgst_percent = \"9\"\n\
        [[entry]]\nid = \"gstr1.b2cl_threshold\"\neffective_from = \"2024-08-01\"\nlegal_ref = \"fixture\"\n\
        [entry.params]\ninvoice_value_rupees = \"100000\"\n";
    load_pack(&format!("{text}{BLOCKED_ENTRIES}")).unwrap()
}

fn working_3a(books: &Books) -> Outcome<Gstr3bWorking> {
    build_gstr3b(books, &gstin(), period(), &pack_3a(), None).unwrap()
}

fn value_3a(books: &Books) -> Gstr3bWorking {
    match working_3a(books) {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn unsupported_3a(books: &Books, part: &str) {
    match working_3a(books) {
        Outcome::Unsupported(u) => assert!(u.reason.contains(part), "{}", u.reason),
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

/// A sale of `lines` to `party` in `place`, on `on`.
fn sale_on(id: u64, party: LedgerId, place: u8, on: Date, lines: &[(LedgerId, i64)]) -> Voucher {
    Voucher {
        party: Some(party),
        ..ledger_sale(id, on, place, lines)
    }
}

/// A credit note on `lines` (debits to the sales ledgers), naming the invoice `reference`.
fn note_on(
    id: u64,
    party: LedgerId,
    place: u8,
    lines: &[(LedgerId, i64)],
    reference: Option<&str>,
) -> Voucher {
    Voucher {
        party: Some(party),
        place_of_supply: Some(state(place)),
        reference: reference.map(Into::into),
        ledger_lines: lines.iter().map(|(l, a)| line(*l, *a, false)).collect(),
        ..voucher(
            id,
            CREDIT_NOTE_TYPE,
            VoucherMode::AccountingInvoice,
            date!(2026 - 01 - 25),
        )
    }
}

const JAN_10: Date = date!(2026 - 01 - 10);

/// Round s84: a note with no invoice number says the invoice's date (10 January 2026), since
/// CGST Act s.34(2) needs the date to tell whether its time limit has passed.
fn dated_ref(mut note: Voucher) -> Voucher {
    note.reference_date = Some(JAN_10);
    note
}

#[test]
fn a_partial_local_credit_note_takes_its_value_and_tax_off_3_1_a() {
    // provenance: derived — sale 61 of 1,000.00 (100,000 paise) in Karnataka: CGST and SGST
    // 9,000 paise each. Credit note 62 of 400.00 (40,000 paise) on it: 3,600 each. 3.1(a):
    // value 100,000 - 40,000 = 60,000; CGST = SGST = 9,000 - 3,600 = 5,400.
    let w = value_3a(&note_books_3a(vec![
        sale_on(61, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 100_000)]),
        note_on(62, CUSTOMER, KARNATAKA, &[(SALES18, 40_000)], Some("61")),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(60_000));
    assert_eq!(w.outward_tax, amounts(0, 5_400, 5_400));
    assert_eq!(w.outward_vouchers, vec![VoucherId(61), VoucherId(62)]);
}

#[test]
fn a_full_local_credit_note_leaves_3_1_a_at_zero() {
    // provenance: derived — the note of 100,000 paise reverses sale 61 of 100,000 (9,000 + 9,000):
    // 3.1(a) is 0 in value and tax, not below zero.
    let w = value_3a(&note_books_3a(vec![
        sale_on(61, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 100_000)]),
        note_on(62, CUSTOMER, KARNATAKA, &[(SALES18, 100_000)], Some("61")),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax, amounts(0, 0, 0));
}

#[test]
fn an_inter_state_credit_note_takes_igst_off_3_1_a() {
    // provenance: derived — sale 63 of 2,000.00 (200,000 paise) to Maharashtra: IGST 18% =
    // 36,000. Credit note 64 of 500.00 (50,000): IGST 9,000. 3.1(a): value 150,000, IGST 27,000.
    let w = value_3a(&note_books_3a(vec![
        sale_on(63, CUSTOMER, MAHARASHTRA, JAN_10, &[(SALES18, 200_000)]),
        note_on(64, CUSTOMER, MAHARASHTRA, &[(SALES18, 50_000)], Some("63")),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(150_000));
    assert_eq!(w.outward_tax, amounts(27_000, 0, 0));
}

#[test]
fn a_note_on_a_sale_of_an_earlier_month_reduces_this_months_3_1_a() {
    // provenance: derived — sale 65 of 1,000.00 is dated 10 Dec 2025 (not in January); sale 66 of
    // 3,000.00 is in January (CGST = SGST = 27,000). Note 67 of 25 Jan, 500.00 (50,000, 4,500
    // each), names sale 65 and its date. Same financial year (2025-26). January: value
    // 300,000 - 50,000 = 250,000; CGST = SGST = 27,000 - 4,500 = 22,500.
    let mut note = note_on(67, CUSTOMER, KARNATAKA, &[(SALES18, 50_000)], Some("65"));
    note.reference_date = Some(date!(2025 - 12 - 10));
    let w = value_3a(&note_books_3a(vec![
        sale_on(
            65,
            CUSTOMER,
            KARNATAKA,
            date!(2025 - 12 - 10),
            &[(SALES18, 100_000)],
        ),
        sale_on(66, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 300_000)]),
        note,
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(250_000));
    assert_eq!(w.outward_tax, amounts(0, 22_500, 22_500));
}

#[test]
fn a_note_across_the_financial_year_end_is_unsupported_naming_it() {
    // provenance: derived — sale 68 is dated 20 Mar 2025 (financial year 2024-25), note 69 is
    // dated 25 Jan 2026. CGST Act s.34(2) as substituted by Finance Act 2022 s.102 (1 Oct 2022):
    // the note must be declared by the thirtieth day of November following the end of the year of
    // the supply, here 30 Nov 2025. 25 Jan 2026 is after it, so the note is refused by name
    // (voucher 69) rather than counted. (Round s84 read the text; round s83 refused every such note.)
    let books = note_books_3a(vec![
        sale_on(
            68,
            CUSTOMER,
            KARNATAKA,
            date!(2025 - 03 - 20),
            &[(SALES18, 100_000)],
        ),
        sale_on(70, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 300_000)]),
        note_on(69, CUSTOMER, KARNATAKA, &[(SALES18, 50_000)], Some("68")),
    ]);
    unsupported_3a(&books, "voucher 69");
    unsupported_3a(&books, "earlier financial year");
}

#[test]
fn a_credit_note_across_two_rates_takes_each_rate_off() {
    // provenance: derived — sale 71: 1,000.00 at 18% (CGST 9,000 paise) and 1,000.00 at 5%
    // (2,500 paise) in Karnataka: value 200,000; CGST = SGST = 11,500. Note 72: 500.00 at 18%
    // (4,500) and 200.00 at 5% (500): value 70,000; 5,000 each. 3.1(a): value 130,000; CGST =
    // SGST = 6,500.
    let w = value_3a(&note_books_3a(vec![
        sale_on(
            71,
            CUSTOMER,
            KARNATAKA,
            JAN_10,
            &[(SALES18, 100_000), (SALES5, 100_000)],
        ),
        note_on(
            72,
            CUSTOMER,
            KARNATAKA,
            &[(SALES18, 50_000), (SALES5, 20_000)],
            Some("71"),
        ),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(130_000));
    assert_eq!(w.outward_tax, amounts(0, 6_500, 6_500));
}

#[test]
fn a_b2cs_credit_note_takes_its_value_and_tax_off_3_1_a() {
    // provenance: derived — sale 73 of 1,000.00 to an unregistered buyer in Karnataka (B2CS,
    // 9,000 each); note 74 of 300.00 (30,000; 2,700 each) in the same place, rate and State is
    // a reduction of GSTR-1 table 7. 3.1(a): value 70,000; CGST = SGST = 6,300.
    let w = value_3a(&note_books_3a(vec![
        sale_on(
            73,
            UNREGISTERED_MH,
            KARNATAKA,
            JAN_10,
            &[(SALES18, 100_000)],
        ),
        dated_ref(note_on(
            74,
            UNREGISTERED_MH,
            KARNATAKA,
            &[(SALES18, 30_000)],
            None,
        )),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(70_000));
    assert_eq!(w.outward_tax, amounts(0, 6_300, 6_300));
}

#[test]
fn an_inter_state_b2cs_credit_note_reduces_its_table_3_2_row() {
    // provenance: derived — sale 75 of 500.00 (50,000) to an unregistered buyer, place Maharashtra:
    // IGST 9,000; invoice value 59,000 is not above the 1,00,000 threshold, so B2CS and a 3.2 row.
    // Note 76 of 200.00 (20,000; IGST 3,600) names it. 3.1(a): 30,000 and IGST 5,400; the 3.2 row
    // (unregistered, Maharashtra): 30,000 and 5,400.
    let w = value_3a(&note_books_3a(vec![
        sale_on(
            75,
            UNREGISTERED_MH,
            MAHARASHTRA,
            JAN_10,
            &[(SALES18, 50_000)],
        ),
        note_on(
            76,
            UNREGISTERED_MH,
            MAHARASHTRA,
            &[(SALES18, 20_000)],
            Some("75"),
        ),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(30_000));
    assert_eq!(w.outward_tax, amounts(5_400, 0, 0));
    assert_eq!(
        w.inter_state_supplies,
        Outcome::Value(vec![supply(
            InterStateRecipient::Unregistered,
            MAHARASHTRA,
            30_000,
            5_400
        )])
    );
}

#[test]
fn a_nil_rated_credit_note_comes_off_3_1_c() {
    // provenance: derived (round s111 replaced the refusal). GSTR-3B help, FAQ 6, in the one cell
    // beside rows 3.1(a), 3.1(b), 3.1(c), 3.1(e) and 3.2: "Negative values may arise in these tables
    // due to credit notes and downward amendment of outward supplies"
    // (https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm), and FORM GSTR-3B instruction 1:
    // "Value of invoices + value of Debit Notes - value of credit notes"
    // (https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf), both read 2026-12-25. The
    // figure does not turn on the note's table in GSTR-1, which is not settled. Sale 77 of 100,000
    // paise nil rated less note 78 of 10,000 is 90,000; 3.1(a) has nothing.
    let w = value_3a(&note_books_3a(vec![
        sale_on(77, CUSTOMER, KARNATAKA, JAN_10, &[(SALES_NIL, 100_000)]),
        note_on(78, CUSTOMER, KARNATAKA, &[(SALES_NIL, 10_000)], Some("77")),
    ]));
    assert_eq!(w.outward_nil_exempt_value, Paise::new(90_000));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax, amounts(0, 0, 0));
    assert_eq!(w.other_outward_vouchers, vec![VoucherId(77), VoucherId(78)]);
}

#[test]
fn a_credit_note_gstr_1_cannot_place_is_unsupported_naming_it() {
    // provenance: derived — an inter-State note to an unregistered buyer with no reference: GSTR-1
    // cannot tell its original invoice, so it is not placed, so 3.1(a) does not count it.
    unsupported_3a(
        &note_books_3a(vec![
            sale_on(
                79,
                UNREGISTERED_MH,
                MAHARASHTRA,
                JAN_10,
                &[(SALES18, 50_000)],
            ),
            note_on(80, UNREGISTERED_MH, MAHARASHTRA, &[(SALES18, 20_000)], None),
        ]),
        "voucher 80",
    );
}

#[test]
fn a_credit_note_in_a_table_3_2_row_below_zero_makes_3_2_unsupported() {
    // provenance: derived — sale 81 of 500.00 (50,000, IGST 9,000) to a composition buyer in
    // Maharashtra is dated 10 Dec 2025. In January, sale 83 of 1,000.00 (100,000) goes to a
    // regular buyer (not in 3.2) and note 82 of 200.00 (20,000) corrects sale 81. 3.1(a) stays
    // positive (100,000 - 20,000 = 80,000) but the 3.2 row (composition, Maharashtra) would be
    // -20,000, which the portal shows as zero and no source says how the rest is carried: table
    // 3.2 is Unsupported while 3.1(a) is shown.
    let mut note = note_on(
        82,
        COMPOSITION_MH,
        MAHARASHTRA,
        &[(SALES18, 20_000)],
        Some("81"),
    );
    note.reference_date = Some(date!(2025 - 12 - 10));
    let w = value_3a(&note_books_3a(vec![
        sale_on(
            81,
            COMPOSITION_MH,
            MAHARASHTRA,
            date!(2025 - 12 - 10),
            &[(SALES18, 50_000)],
        ),
        sale_on(83, CUSTOMER, MAHARASHTRA, JAN_10, &[(SALES18, 100_000)]),
        note,
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(80_000));
    assert!(matches!(w.inter_state_supplies, Outcome::Unsupported(_)));
}

#[test]
fn gstr_1_net_of_notes_equals_3_1_a_for_a_month_with_notes() {
    // provenance: derived — sale 84 of 1,000.00 to the registered buyer (B2B 100,000), sale 85
    // of 400.00 to an unregistered buyer in Karnataka (B2CS 40,000), note 86 of 300.00 (30,000)
    // to the registered buyer (CDNR), note 87 of 100.00 (10,000) to the unregistered buyer (table
    // 7 reduction, so B2CS reads 30,000). GSTR-1: 100,000 + 30,000 - 30,000 = 100,000; 3.1(a)
    // must be the same 100,000.
    let books = note_books_3a(vec![
        sale_on(84, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 100_000)]),
        sale_on(85, UNREGISTERED_MH, KARNATAKA, JAN_10, &[(SALES18, 40_000)]),
        note_on(86, CUSTOMER, KARNATAKA, &[(SALES18, 30_000)], Some("84")),
        dated_ref(note_on(
            87,
            UNREGISTERED_MH,
            KARNATAKA,
            &[(SALES18, 10_000)],
            None,
        )),
    ]);
    let w = value_3a(&books);
    let Outcome::Value((r, _)) = build_gstr1(&books, &gstin(), period(), &pack_3a()).unwrap()
    else {
        panic!("GSTR-1 is Unsupported");
    };
    let mut taxable = Paise::ZERO;
    for party in &r.b2b {
        for inv in &party.invoices {
            for item in &inv.items {
                taxable = taxable.checked_add(item.taxable).unwrap();
            }
        }
    }
    for row in &r.b2cs {
        taxable = taxable.checked_add(row.line.taxable).unwrap();
    }
    for party in &r.cdnr {
        for note in &party.notes {
            for item in &note.items {
                taxable = taxable.checked_sub(item.taxable).unwrap();
            }
        }
    }
    assert_eq!(taxable, Paise::new(100_000));
    assert_eq!(w.outward_taxable_value, taxable);
}

#[test]
fn set_off_after_a_note_uses_the_net_tax() {
    // provenance: derived — sale 88 of 1,000.00 in Karnataka (9,000 + 9,000), note 89 of 400.00
    // (3,600 + 3,600): payable CGST = SGST = 5,400 paise = Rs 54.00. Purchase 90 of 1,000.00 from
    // a Karnataka supplier: credit CGST = SGST = 9,000 = Rs 90.00. Central credit pays central
    // tax and State credit pays State tax (s.49(5)): no cash, Rs 36.00 (3,600 paise) of each unused.
    let w = value_3a(&note_books_3a(vec![
        sale_on(88, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 100_000)]),
        note_on(89, CUSTOMER, KARNATAKA, &[(SALES18, 40_000)], Some("88")),
        ledger_purchase(90, JAN_10, SUPPLIER_KA, PURCHASE18, 100_000),
    ]));
    let liability = w.outward_tax_payable().unwrap();
    assert_eq!(liability, amounts(0, 5_400, 5_400));
    let r = set_off(liability, w.itc_all_other).unwrap();
    assert_eq!(r.cash_payable, amounts(0, 0, 0));
    assert_eq!(r.credit_unused, amounts(0, 3_600, 3_600));
}

// ---- round s84: CGST Act s.34(2), the time limit of a credit note across the year end ----------
//
// Source: the CBIC copy of the Act (p.63) as amended by Finance Act 2022 s.102: "not later than
// the thirtieth day of November following the end of the financial year in which such supply was
// made, or the date of furnishing of the relevant annual return, whichever is earlier"; read
// 2026-12-20. A sale of 10 March 2026 (financial year 2025-26) has the limit 30 November 2026,
// and the day the note's return is furnished is compared with it (round s110).

/// A sale of 1,000.00 on 10 March 2026, a sale of 3,000.00 on `on`, and a credit note of 400.00
/// dated `on` that names the first sale. Sale 91 keeps 3.1(a) above zero.
fn march_sale_books(on: Date) -> Books {
    let mut note = note_on(92, CUSTOMER, KARNATAKA, &[(SALES18, 40_000)], Some("90"));
    note.date = on;
    note_books_3a(vec![
        sale_on(
            90,
            CUSTOMER,
            KARNATAKA,
            date!(2026 - 03 - 10),
            &[(SALES18, 100_000)],
        ),
        sale_on(91, CUSTOMER, KARNATAKA, on, &[(SALES18, 300_000)]),
        note,
    ])
}

fn working_in(books: &Books, from: Date, to: Date) -> Outcome<Gstr3bWorking> {
    build_gstr3b(
        books,
        &gstin(),
        Period::new(from, to).unwrap(),
        &pack_3a(),
        None,
    )
    .unwrap()
}

#[test]
fn a_march_sale_returned_in_april_reduces_april_3_1_a() {
    // provenance: derived — sale 90 of 1,000.00 (100,000 paise; 9,000 CGST and 9,000 SGST) on 10
    // Mar 2026; note 92 of 400.00 (40,000; 3,600 each) on 15 Apr 2026, within the limit of 30 Nov
    // 2026. April also has sale 91 of 3,000.00 (300,000; 27,000 each). 3.1(a): value 300,000 -
    // 40,000 = 260,000; CGST = SGST = 27,000 - 3,600 = 23,400.
    let books = march_sale_books(date!(2026 - 04 - 15));
    let Outcome::Value(w) = working_in(&books, date!(2026 - 04 - 01), date!(2026 - 04 - 30)) else {
        panic!("expected a value");
    };
    assert_eq!(w.outward_taxable_value, Paise::new(260_000));
    assert_eq!(w.outward_tax, amounts(0, 23_400, 23_400));
}

/// [`working_in`] for the month from `from`, with the given facts.
fn working_with(
    books: &Books,
    from: Date,
    to: Date,
    facts: &ledgerly_gst::return_facts::ReturnFacts,
) -> Outcome<Gstr3bWorking> {
    ledgerly_gst::gstr3b::build_gstr3b_with_facts(
        books,
        &gstin(),
        Period::new(from, to).unwrap(),
        &pack_3a(),
        None,
        facts,
    )
    .unwrap()
}

#[test]
fn the_last_month_whose_note_reduces_tax_is_october() {
    // provenance: derived — changed in round s110. This test was
    // `a_note_on_the_last_day_of_the_limit_reduces_tax`: it had note 92 of 30 Nov 2026 count,
    // taking the note's own date as the day of declaration. s.34(2) has the note declared "in the
    // return for the month during which such credit note has been issued", and the Ministry of
    // Finance release of 4 Oct 2022 (gstcouncil.gov.in/sites/default/files/2024-02/pib1865179.pdf,
    // read 2026-12-21), asked about s.34(2) among others, says the act is done in a return
    // "filed/ furnished upto 30th November", not in the return for November. The return for
    // November is furnished in December, so the note of 30 Nov is refused, naming 2026-11-30. For
    // a monthly filer the last is 31 Oct 2026, whose return is due by 24 Nov: value 300,000 -
    // 40,000; CGST = SGST = 27,000 - 3,600 = 23,400.
    let monthly = ledgerly_gst::return_facts::ReturnFacts::with_cycle(Some(
        ledgerly_gst::itc_conditions::ReturnCycle::Monthly,
    ));
    let books = march_sale_books(date!(2026 - 10 - 31));
    let (from, to) = (date!(2026 - 10 - 01), date!(2026 - 10 - 31));
    let Outcome::Value(w) = working_with(&books, from, to, &monthly) else {
        panic!("expected a value");
    };
    assert_eq!(w.outward_taxable_value, Paise::new(260_000));
    assert_eq!(w.outward_tax, amounts(0, 23_400, 23_400));

    let books = march_sale_books(date!(2026 - 11 - 30));
    let (from, to) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));
    match working_with(&books, from, to, &monthly) {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("voucher 92"), "{}", u.reason);
            assert!(u.reason.contains("2026-11-30"), "{}", u.reason);
        }
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn a_note_the_day_after_the_limit_is_refused_naming_the_limit() {
    // provenance: derived — as above, note 92 dated 1 Dec 2026 is one day after 30 Nov 2026: it
    // does not reduce tax, so the working is refused, naming voucher 92 and the day 2026-11-30.
    let books = march_sale_books(date!(2026 - 12 - 01));
    match working_in(&books, date!(2026 - 12 - 01), date!(2026 - 12 - 31)) {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("voucher 92"), "{}", u.reason);
            assert!(u.reason.contains("2026-11-30"), "{}", u.reason);
        }
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn the_annual_return_ends_the_limit_of_a_note_earlier() {
    // provenance: derived (round s110) — s.34(2) "or the date of furnishing of the relevant annual
    // return, whichever is earlier". Sale 90 is of 2025-26, whose annual return was furnished on
    // 10 Nov 2026. Note 92 of 15 Oct is declared in the October return: filed on 9 Nov it counts,
    // CGST = SGST = 27,000 - 3,600 = 23,400; filed on 11 Nov it is refused, naming 2026-11-10; not
    // marked filed it is refused, saying to mark it.
    let books = march_sale_books(date!(2026 - 10 - 15));
    let october = |filed: Option<Date>| {
        let facts = ledgerly_gst::return_facts::ReturnFacts {
            cycle: Some(ledgerly_gst::itc_conditions::ReturnCycle::Monthly),
            annual_returns: [(2025, date!(2026 - 11 - 10))].into(),
            gstr3b_filed: filed
                .map(|on| (date!(2026 - 10 - 01), on))
                .into_iter()
                .collect(),
            ..Default::default()
        };
        working_with(&books, date!(2026 - 10 - 01), date!(2026 - 10 - 31), &facts)
    };
    match october(Some(date!(2026 - 11 - 09))) {
        Outcome::Value(w) => assert_eq!(w.outward_tax, amounts(0, 23_400, 23_400)),
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
    for (filed, part) in [
        (Some(date!(2026 - 11 - 11)), "2026-11-10"),
        (None, "mark that GSTR-3B as filed"),
    ] {
        match october(filed) {
            Outcome::Unsupported(u) => {
                assert!(u.reason.contains("voucher 92"), "{}", u.reason);
                assert!(u.reason.contains(part), "{}", u.reason);
            }
            Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
        }
    }
}

#[test]
fn a_note_that_does_not_say_its_invoice_is_refused_with_what_to_enter() {
    // provenance: derived — note 93 names a reference ("999") that no sale of the party has and no
    // reference date: its invoice's date is unknown, so the limit cannot be applied and the note
    // is refused, naming voucher 93 and saying to enter the reference or its date.
    let books = note_books_3a(vec![
        sale_on(94, CUSTOMER, KARNATAKA, JAN_10, &[(SALES18, 100_000)]),
        note_on(93, CUSTOMER, KARNATAKA, &[(SALES18, 10_000)], Some("999")),
    ]);
    unsupported_3a(&books, "voucher 93");
    unsupported_3a(&books, "reference date");
}

// ---- round s84: debit notes to suppliers (purchase returns) reduce 4(A)(5) ---------------------
//
// Source: the GSTR-3B help (tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read 2026-12-20):
// 4A(5) is filled "on net basis" from GSTR-2B, "Above sections covers Invoices, Debit notes and
// Credit notes on net basis". Circular 170/02/2022-GST para 4.3 C puts only Rule 37, s.16(2)(b)
// and (c) and mistakes in 4(B)(2), so a return of goods is not there. The note's tax is taken
// from the note; its eligibility from the purchase it corrects, found by the supplier's invoice
// number that is the note's reference. 9% CGST and 9% SGST on 18% purchases.

const PURCHASE5: LedgerId = LedgerId(41);
const JAN_5: Date = date!(2026 - 01 - 05);
const JAN_25: Date = date!(2026 - 01 - 25);

/// The books, with a 5% purchase ledger (HSN 482010).
fn debit_books(vouchers: Vec<Voucher>) -> Books {
    let mut b = books_with(vouchers);
    b.masters.ledgers.insert(
        PURCHASE5,
        ledger(
            PURCHASE5,
            None,
            Some(class(Some("482010"), Taxability::Taxable, Some(5))),
        ),
    );
    b
}

/// A purchase from the Karnataka supplier on supplier invoice `number` of the same day.
fn bill_purchase(id: u64, on: Date, number: &str, lines: &[(LedgerId, i64)]) -> Voucher {
    Voucher {
        party: Some(SUPPLIER_KA),
        reference: Some(number.into()),
        reference_date: Some(on),
        ledger_lines: lines.iter().map(|(l, a)| line(*l, *a, false)).collect(),
        ..voucher(id, PURCHASE_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

/// A debit note to the Karnataka supplier, crediting the purchase ledgers.
fn debit_note(id: u64, on: Date, reference: Option<&str>, lines: &[(LedgerId, i64)]) -> Voucher {
    Voucher {
        party: Some(SUPPLIER_KA),
        reference: reference.map(Into::into),
        ledger_lines: lines.iter().map(|(l, a)| line(*l, *a, true)).collect(),
        ..voucher(id, DEBIT_NOTE_TYPE, VoucherMode::AccountingInvoice, on)
    }
}

fn debit_working(books: &Books) -> Gstr3bWorking {
    match run(books, &pack(true), None).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

fn debit_unsupported(books: &Books, part: &str) {
    match run(books, &pack(true), None).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains(part), "{}", u.reason),
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn a_purchase_return_in_the_month_of_the_purchase_nets_4_a_5() {
    // provenance: derived — purchase 20 of 1,000.00 (100,000 paise): CGST = SGST = 9,000. Debit
    // note 21 of 400.00 (40,000) naming invoice B-1: 3,600 each. 4(A)(5) = 9,000 - 3,600 = 5,400
    // each, claimable and as the form has it.
    let w = debit_working(&debit_books(vec![
        bill_purchase(20, JAN_5, "B-1", &[(PURCHASE18, 100_000)]),
        debit_note(21, JAN_25, Some("B-1"), &[(PURCHASE18, 40_000)]),
    ]));
    assert_eq!(w.itc_all_other, amounts(0, 5_400, 5_400));
    assert_eq!(w.itc_available_all_other, amounts(0, 5_400, 5_400));
    assert_eq!(w.itc_vouchers, vec![VoucherId(20), VoucherId(21)]);
    let Outcome::Value(t) = &w.itc_table_4 else {
        panic!("table 4 is Unsupported");
    };
    assert_eq!(t.all_other, amounts(0, 5_400, 5_400));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
}

#[test]
fn a_purchase_returned_in_a_later_month_nets_that_months_4_a_5() {
    // provenance: derived — purchase 22 of 1,000.00 is dated 10 Dec 2025 (invoice B-2); it is not
    // in January. January has purchase 23 of 3,000.00 (300,000: 27,000 each). Debit note 24 of
    // 400.00 (3,600 each) dated 25 Jan names B-2: January 4(A)(5) = 27,000 - 3,600 = 23,400 each.
    let dec = date!(2025 - 12 - 10);
    let w = debit_working(&debit_books(vec![
        bill_purchase(22, dec, "B-2", &[(PURCHASE18, 100_000)]),
        bill_purchase(23, date!(2026 - 01 - 12), "B-3", &[(PURCHASE18, 300_000)]),
        debit_note(24, JAN_25, Some("B-2"), &[(PURCHASE18, 40_000)]),
    ]));
    assert_eq!(w.itc_all_other, amounts(0, 23_400, 23_400));
    assert_eq!(w.itc_available_all_other, amounts(0, 23_400, 23_400));
}

#[test]
fn a_return_across_two_rates_takes_each_rate_off() {
    // provenance: derived — purchase 25: 1,000.00 at 18% (9,000 each) and 1,000.00 at 5% (2,500
    // each): 11,500 each. Debit note 26: 500.00 at 18% (4,500) and 200.00 at 5% (500): 5,000 each.
    // 4(A)(5) = 6,500 each.
    let w = debit_working(&debit_books(vec![
        bill_purchase(
            25,
            JAN_5,
            "B-4",
            &[(PURCHASE18, 100_000), (PURCHASE5, 100_000)],
        ),
        debit_note(
            26,
            JAN_25,
            Some("B-4"),
            &[(PURCHASE18, 50_000), (PURCHASE5, 20_000)],
        ),
    ]));
    assert_eq!(w.itc_all_other, amounts(0, 6_500, 6_500));
}

#[test]
fn a_return_of_blocked_credit_leaves_the_4_b_1_reversal_net_of_it() {
    // provenance: derived — purchase 27 of 1,000.00 is marked ineligible on its line (s.17(5)):
    // 9,000 each in 4(A)(5) and in 4(B)(1), nothing claimable. Debit note 28 of 400.00 (3,600
    // each) names it: 4(A)(5) = 5,400 each, 4(B)(1) = 5,400 each (so 4(B)(1) does not reverse the
    // 3,600 returned), claimable credit 0, 4(C) before 4(B)(2) = 5,400 - 5,400 = 0.
    let mut purchase = bill_purchase(27, JAN_5, "B-5", &[(PURCHASE18, 100_000)]);
    purchase
        .ledger_lines
        .first_mut()
        .unwrap()
        .rare
        .ineligible_itc = Some(true);
    let w = debit_working(&debit_books(vec![
        purchase,
        debit_note(28, JAN_25, Some("B-5"), &[(PURCHASE18, 40_000)]),
    ]));
    assert_eq!(w.itc_all_other, Gstr3bTaxAmounts::default());
    assert_eq!(w.itc_available_all_other, amounts(0, 5_400, 5_400));
    assert_eq!(w.itc_permanent_reversal, amounts(0, 5_400, 5_400));
    assert_eq!(w.itc_not_claimable, amounts(0, 5_400, 5_400));
    let Outcome::Value(t) = &w.itc_table_4 else {
        panic!("table 4 is Unsupported");
    };
    assert_eq!(t.reversed_permanently, amounts(0, 5_400, 5_400));
    assert_eq!(t.net_before_4b2, Gstr3bTaxAmounts::default());
}

#[test]
fn a_return_of_a_reverse_charge_purchase_is_refused_naming_the_note() {
    // provenance: derived — purchase 29 is marked reverse charge; whether a return nets against
    // table 3.1(d) and 4(A)(3) is not settled by a source read, so the note (voucher 30) is refused.
    let mut purchase = bill_purchase(29, JAN_5, "B-6", &[(PURCHASE18, 100_000)]);
    purchase.reverse_charge = true;
    debit_unsupported(
        &debit_books(vec![
            purchase,
            debit_note(30, JAN_25, Some("B-6"), &[(PURCHASE18, 40_000)]),
        ]),
        "voucher 30",
    );
}

#[test]
fn a_debit_note_with_no_usable_reference_is_refused_saying_what_to_enter() {
    // provenance: derived — note 32 names no invoice; note 34 names B-9, which no purchase of the
    // supplier has. The credit to take off depends on the purchase, so each is refused by name.
    let purchase = bill_purchase(31, JAN_5, "B-7", &[(PURCHASE18, 100_000)]);
    debit_unsupported(
        &debit_books(vec![
            purchase.clone(),
            debit_note(32, JAN_25, None, &[(PURCHASE18, 40_000)]),
        ]),
        "supplier's invoice number",
    );
    debit_unsupported(
        &debit_books(vec![
            purchase,
            debit_note(34, JAN_25, Some("B-9"), &[(PURCHASE18, 40_000)]),
        ]),
        "voucher 34",
    );
}

#[test]
fn a_return_larger_than_the_months_credit_is_unsupported() {
    // provenance: derived — purchase 35 of 1,000.00 is dated 10 Dec 2025; January has no purchase,
    // so debit note 36 (3,600 each) would take 4(A)(5) to -3,600 each. The help lets 4A(5) be
    // negative but how 4(C) and the set-off carry it was not read: no figure is shown.
    debit_unsupported(
        &debit_books(vec![
            bill_purchase(35, date!(2025 - 12 - 10), "B-8", &[(PURCHASE18, 100_000)]),
            debit_note(36, JAN_25, Some("B-8"), &[(PURCHASE18, 40_000)]),
        ]),
        "below zero",
    );
}

#[test]
fn set_off_after_a_purchase_return_uses_the_net_credit() {
    // provenance: derived — sale 50 of 1,000.00 in Karnataka: CGST = SGST = 9,000 payable.
    // Purchase 37 of 1,000.00 (9,000 each), debit note 38 of 400.00 (3,600 each): credit 5,400
    // each. Central credit pays central tax and State credit State tax (s.49(5)): cash 3,600 of
    // each, nothing unused.
    let w = debit_working(&debit_books(vec![
        ledger_sale(50, JAN_10, KARNATAKA, &[(SALES18, 100_000)]),
        bill_purchase(37, JAN_5, "B-10", &[(PURCHASE18, 100_000)]),
        debit_note(38, JAN_25, Some("B-10"), &[(PURCHASE18, 40_000)]),
    ]));
    let liability = w.outward_tax_payable().unwrap();
    assert_eq!(liability, amounts(0, 9_000, 9_000));
    let r = set_off(liability, w.itc_all_other).unwrap();
    assert_eq!(r.cash_payable, amounts(0, 3_600, 3_600));
    assert_eq!(r.credit_unused, amounts(0, 0, 0));
}

// Round s91: why credit is not available. Provenance for every figure below: derived. CBIC
// Circular 170/02/2022-GST (read 2026-12-20, gstcouncil.gov.in) para 4.3 A: 4(A) is filled from
// GSTR-2B "except for the ineligible ITC on account of limitation of time period" (s.16(4)) "or
// where the recipient of an intra-State supply is located in a different State / UT than that of
// place of supply"; para 4.3 B: s.17(5) credit is reversed in 4(B)(1); para 4.3 F: the first two
// "may be reported ... in Table 4D (2)". Arithmetic, 18% as 9% + 9%: P11 of 50,000.00 bears CGST
// 4,500.00 and SGST 4,500.00 (450,000 paise each); the purchase of 10,000.00 bears 900.00 each
// (90,000 paise each).

/// Table 4 of a working, or a failure naming what was refused.
fn table_4_of(w: &Gstr3bWorking) -> ItcTable4 {
    match &w.itc_table_4 {
        Outcome::Value(t) => t.clone(),
        other @ Outcome::Unsupported(_) => panic!("table 4 not worked out: {other:?}"),
    }
}

/// P11 (50,000.00, eligible) beside purchase 16 of 10,000.00 whose line carries `mark` and
/// `reason`.
fn books_marked(mark: Option<bool>, reason: Option<ItcMarkReason>) -> Books {
    let jan = date!(2026 - 01 - 15);
    let mut marked = ledger_purchase(16, jan, SUPPLIER_KA, PURCHASE18, 1_000_000);
    if let Some(line) = marked.ledger_lines.first_mut() {
        line.rare.ineligible_itc = mark;
        line.rare.ineligible_reason = reason;
    }
    books_with(vec![
        ledger_purchase(11, jan, SUPPLIER_KA, PURCHASE18, 5_000_000),
        marked,
    ])
}

#[test]
fn a_mark_without_a_reason_and_one_that_says_blocked_are_both_s_17_5() {
    // 4(A)(5) 450,000 + 90,000 = 540,000 each; 4(B)(1) 90,000 each; 4(C) 450,000 each; 4(D)(2) nil.
    let old = table_4_of(&value(&books_marked(Some(true), None), None));
    let said = table_4_of(&value(
        &books_marked(Some(true), Some(ItcMarkReason::Blocked)),
        None,
    ));
    assert_eq!(old.all_other, amounts(0, 540_000, 540_000));
    assert_eq!(old.reversed_permanently, amounts(0, 90_000, 90_000));
    assert_eq!(old.net_before_4b2, amounts(0, 450_000, 450_000));
    assert_eq!(old.ineligible_other, Gstr3bTaxAmounts::default());
    assert_eq!(said, old);
}

#[test]
fn credit_past_the_time_limit_is_in_4_d_2_and_not_in_4_a_or_4_b_1() {
    // 4(A)(5) is P11 alone, 450,000 each; nothing is reversed; 4(C) 450,000 each; 4(D)(2) is the
    // marked purchase, 90,000 each. The portal's 4(A)(5) does not hold it either.
    let w = value(
        &books_marked(Some(true), Some(ItcMarkReason::TimeLimit)),
        None,
    );
    let t = table_4_of(&w);
    assert_eq!(t.all_other, amounts(0, 450_000, 450_000));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.net_before_4b2, amounts(0, 450_000, 450_000));
    assert_eq!(t.ineligible_other, amounts(0, 90_000, 90_000));
    assert_eq!(w.itc_all_other, amounts(0, 450_000, 450_000));
    assert_eq!(w.itc_not_claimable, amounts(0, 90_000, 90_000));
}

#[test]
fn credit_marked_for_the_place_of_supply_is_in_4_d_2_too() {
    // The same figures as the time limit: both reasons go to the same row.
    let t = table_4_of(&value(
        &books_marked(Some(true), Some(ItcMarkReason::PlaceOfSupply)),
        None,
    ));
    assert_eq!(t.all_other, amounts(0, 450_000, 450_000));
    assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
    assert_eq!(t.ineligible_other, amounts(0, 90_000, 90_000));
}

#[test]
fn a_reason_without_a_mark_changes_nothing() {
    // The reason is read only while the line is marked: unmarked, the purchase is eligible and
    // 4(A)(5) is 450,000 + 90,000 = 540,000 each, with nothing reversed and nothing in 4(D)(2).
    for mark in [None, Some(false)] {
        let t = table_4_of(&value(
            &books_marked(mark, Some(ItcMarkReason::TimeLimit)),
            None,
        ));
        assert_eq!(t.all_other, amounts(0, 540_000, 540_000));
        assert_eq!(t.reversed_permanently, Gstr3bTaxAmounts::default());
        assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
    }
}

#[test]
fn an_intra_state_purchase_received_in_another_state_is_in_4_d_2() {
    // Purchase 17 of 10,000.00 from the Maharashtra supplier with Maharashtra as place of supply:
    // the supply is intra-State (CGST + SGST, 90,000 each) and the company is registered in
    // Karnataka, so the recipient is in another State than the place of supply (para 4.3 A).
    // 4(A)(5) is P11 alone, 450,000 each; 4(D)(2) is 90,000 each.
    let jan = date!(2026 - 01 - 15);
    let mut other_state = ledger_purchase(17, jan, SUPPLIER_MH, PURCHASE18, 1_000_000);
    other_state.place_of_supply = Some(state(MAHARASHTRA));
    let books = books_with(vec![
        ledger_purchase(11, jan, SUPPLIER_KA, PURCHASE18, 5_000_000),
        other_state,
    ]);
    let w = value(&books, None);
    let t = table_4_of(&w);
    assert_eq!(t.all_other, amounts(0, 450_000, 450_000));
    assert_eq!(t.ineligible_other, amounts(0, 90_000, 90_000));
    assert_eq!(w.itc_all_other, amounts(0, 450_000, 450_000));
}

#[test]
fn an_inter_state_purchase_is_not_held_back_by_its_place_of_supply() {
    // Purchase 18 of 10,000.00 from Maharashtra, place of supply Karnataka: inter-State, IGST
    // 18% = 1,800.00 = 180,000 paise, received where the company is: eligible, nothing in 4(D)(2).
    let jan = date!(2026 - 01 - 15);
    let books = books_with(vec![ledger_purchase(
        18,
        jan,
        SUPPLIER_MH,
        PURCHASE18,
        1_000_000,
    )]);
    let t = table_4_of(&value(&books, None));
    assert_eq!(t.all_other, amounts(180_000, 0, 0));
    assert_eq!(t.ineligible_other, Gstr3bTaxAmounts::default());
}

/// An item purchase from the Maharashtra supplier of two items, 10,000.00 and 5,000.00, whose
/// purchase ledger is on two ledger lines (round s110), changed by `change`.
fn split_purchase(change: impl FnOnce(&mut [LedgerLine])) -> Books {
    let mut lines = vec![
        line(PURCHASE_ITEM, 1_000_000, false),
        line(PURCHASE_ITEM, 500_000, false),
    ];
    change(&mut lines);
    books_with(vec![Voucher {
        party: Some(SUPPLIER_MH),
        ledger_lines: lines.into(),
        inventory_lines: vec![
            inv_line(1_000_000, PURCHASE_ITEM),
            inv_line(500_000, PURCHASE_ITEM),
        ]
        .into(),
        ..voucher(
            71,
            PURCHASE_TYPE,
            VoucherMode::ItemInvoice,
            date!(2026 - 01 - 15),
        )
    }])
}

#[test]
fn a_purchase_ledger_on_two_like_lines_gives_the_credit_of_both() {
    // provenance: derived (round s110). CGST Act s.16(1): credit of the tax charged on the supply,
    // however the books split it into lines. 15,000.00 at 18 per cent inter-State: IGST 1,800.00 +
    // 900.00 = 2,700.00 = 270,000 paise. Marked ineligible alike, all of it is not claimable.
    let w = value(&split_purchase(|_| {}), None);
    assert_eq!(w.itc_all_other.integrated, Paise::new(270_000));
    assert_eq!(w.itc_not_claimable.integrated, Paise::ZERO);
    let marked = split_purchase(|lines| {
        for l in lines {
            l.rare.ineligible_itc = Some(true);
        }
    });
    let w = value(&marked, None);
    assert_eq!(w.itc_all_other.integrated, Paise::ZERO);
    assert_eq!(w.itc_not_claimable.integrated, Paise::new(270_000));
}

#[test]
fn a_purchase_ledger_on_two_unlike_lines_is_refused_naming_the_voucher() {
    // provenance: derived (rule A1). With one of the two lines marked, or one on the credit side,
    // the books do not say which item is which, so no figure is given.
    let marked = split_purchase(|lines| lines[1].rare.ineligible_itc = Some(true));
    let credited = split_purchase(|lines| lines[1] = line(PURCHASE_ITEM, 500_000, true));
    for (books, part) in [
        (marked, "marked differently"),
        (credited, "debited and credited"),
    ] {
        match run(&books, &pack(true), None).unwrap() {
            Outcome::Unsupported(u) => {
                assert!(u.reason.contains("voucher 71"), "{u:?}");
                assert!(u.reason.contains(part), "{u:?}");
            }
            Outcome::Value(w) => panic!("a guess was made: {w:?}"),
        }
    }
}
