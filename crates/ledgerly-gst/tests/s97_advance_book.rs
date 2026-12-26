//! Round s97 tests: the tax on advances received, Tables 11A and 11B and GSTR-3B 3.1(a).
//!
//! Provenance. Every expected figure is hand arithmetic written next to the case; no test is
//! `observed`. Rules used: the amount received includes the tax (the accounting product's help
//! on advance receipts: "Advance Amount, which includes GST"), so a head's tax is the amount
//! times that head's percent over 100 plus the rate, rounded half up to the paisa once per
//! receipt; the tax of a part set against an invoice is cumulative and proportional, so that the
//! parts add up to the receipt's tax (no page read gives a rounding rule, so these are the
//! choices of `advance_book`). Table meanings: the GSTR-1 user guide, Tables 11A and 11B; the
//! GSTR-3B user guide, 3.1(a) filled from them. Amounts are paise.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CompanyId, Date, Decimal, GroupId, Gstin, LedgerId, Outcome, Paise, Period, SignedAmount,
    StateCode, VoucherId, VoucherTypeId,
};
use ledgerly_gst::advance::ADVANCE_KEY;
use ledgerly_gst::advance_book::{AdvanceRow, AdvanceTables, AdvanceTax, advance_tables};
use ledgerly_gst::gstr1::{Bucket, build_gstr1, build_gstr1_with_documents};
use ledgerly_gst::gstr3b::{Gstr3bWorking, build_gstr3b};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, Books, Company, EntityKind, Features,
    Group, GstClassification, GstRegistration, Ledger, LedgerLine, Masters, NegativeStockPolicy,
    NumberingConfig, NumberingMethod, PartyDetails, RegistrationType, RestartPeriod, Taxability,
    Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use time::macros::date;

const KARNATAKA: u8 = 29;
const MAHARASHTRA: u8 = 27;

const SALES_TYPE: VoucherTypeId = VoucherTypeId(1);
const RECEIPT_TYPE: VoucherTypeId = VoucherTypeId(4);
const PAYMENT_TYPE: VoucherTypeId = VoucherTypeId(6);

const CUSTOMER: LedgerId = LedgerId(11);
const SEZ_CUSTOMER: LedgerId = LedgerId(14);
const SALES18: LedgerId = LedgerId(20);
const BANK: LedgerId = LedgerId(30);

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn gstin() -> Gstin {
    // Fictional GSTIN from ledgerly-core's test vectors (Karnataka).
    Gstin::parse("29ABCDE1234F1ZW").unwrap()
}

fn month(year: i32, m: time::Month) -> Period {
    let from = Date::from_calendar_date(year, m, 1).unwrap();
    let to = Date::from_calendar_date(year, m, m.length(year)).unwrap();
    Period::new(from, to).unwrap()
}

fn january() -> Period {
    month(2026, time::Month::January)
}

/// The 18% and 5% slabs of the GST 2.0 fixture and the two advance entries, as the bundled pack
/// has them (`advance.rate_not_known` is 18%).
fn pack() -> RulePack {
    load_pack(
        "version = \"fixture-s97\"\n\
        [[entry]]\nid = \"slab.five\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"5\"\ncgst_percent = \"2.5\"\nsgst_percent = \"2.5\"\n\
        [[entry]]\nid = \"slab.eighteen\"\neffective_from = \"2025-09-22\"\nlegal_ref = \"fixture: GST 2.0 slab\"\n\
        [entry.params]\nigst_percent = \"18\"\ncgst_percent = \"9\"\nsgst_percent = \"9\"\n\
        [[entry]]\nid = \"advance.rate_not_known\"\neffective_from = \"2017-07-01\"\nlegal_ref = \"fixture: Rule 50 proviso\"\n\
        [entry.params]\npercent = \"18\"\n\
        [[entry]]\nid = \"advance.goods\"\neffective_from = \"2017-11-15\"\nlegal_ref = \"fixture: N.66/2017-CT\"\n\
        [entry.params]\ntreatment = \"no_tax_on_advance\"\n",
    )
    .unwrap()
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

fn ledger(id: LedgerId, party: Option<RegistrationType>, gst: Option<GstClassification>) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: format!("Ledger {}", id.0),
        aliases: vec![],
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: party.map(|registration| PartyDetails {
            registration,
            gstin: None,
            pan: None,
            state: Some(state(KARNATAKA)),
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

fn masters() -> Masters {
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
        (SALES_TYPE, "Sales", BaseVoucherKind::Sales),
        (RECEIPT_TYPE, "Receipt", BaseVoucherKind::Receipt),
        (PAYMENT_TYPE, "Payment", BaseVoucherKind::Payment),
    ] {
        m.voucher_types.insert(id, voucher_type(id, name, base));
    }
    m.ledgers.insert(
        CUSTOMER,
        ledger(CUSTOMER, Some(RegistrationType::Regular), None),
    );
    m.ledgers.insert(
        SEZ_CUSTOMER,
        ledger(SEZ_CUSTOMER, Some(RegistrationType::Sez), None),
    );
    m.ledgers.insert(BANK, ledger(BANK, None, None));
    m.ledgers.insert(
        SALES18,
        ledger(
            SALES18,
            None,
            Some(GstClassification {
                hsn: None,
                taxability: Taxability::Taxable,
                rate_percent: Some(ledgerly_core::Rate(Decimal::new(18, 0))),
                nature: None,
                reverse_charge: false,
            }),
        ),
    );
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

fn bill(kind: BillRefKind, name: &str, paise: i64, credit: bool) -> BillAllocation {
    let amount = Paise::new(paise);
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount: if credit {
            SignedAmount::cr(amount)
        } else {
            SignedAmount::dr(amount)
        },
    }
}

/// A receipt of `paise` from `party` that opens the advance `name`; `details` is the GST details
/// text the entry screen keeps with it.
fn receipt(
    id: u64,
    on: Date,
    party: LedgerId,
    name: &str,
    paise: i64,
    details: Option<&str>,
) -> Voucher {
    let mut from_party = line(party, paise, true);
    from_party
        .bills
        .push(bill(BillRefKind::Advance, name, paise, true));
    let mut v = Voucher {
        party: Some(party),
        ledger_lines: vec![line(BANK, paise, false), from_party].into(),
        ..voucher(id, RECEIPT_TYPE, VoucherMode::AsVoucher, on)
    };
    if let Some(text) = details {
        v.rare.extra.insert(ADVANCE_KEY.to_owned(), text.to_owned());
    }
    v
}

/// A sale of `taxable` to the customer (place of supply Karnataka) that sets `adjusts` against
/// advances: each is the advance's name and the amount of it used.
fn invoice(id: u64, on: Date, taxable: i64, adjusts: &[(&str, i64)]) -> Voucher {
    let mut lines = vec![line(SALES18, taxable, true)];
    for (name, paise) in adjusts {
        let mut from_party = line(CUSTOMER, *paise, false);
        from_party
            .bills
            .push(bill(BillRefKind::Against, name, *paise, false));
        lines.push(from_party);
    }
    Voucher {
        party: Some(CUSTOMER),
        ledger_lines: lines.into(),
        ..voucher(id, SALES_TYPE, VoucherMode::AccountingInvoice, on)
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

fn tables(books: &Books, period: Period) -> AdvanceTables {
    advance_tables(books, &gstin(), period, &pack()).unwrap()
}

fn row(place: u8, inter: bool, gross: i64, taxable: i64, heads: (i64, i64, i64)) -> AdvanceRow {
    AdvanceRow {
        place: state(place),
        rate: Decimal::new(18, 0),
        inter,
        gross: Paise::new(gross),
        taxable: Paise::new(taxable),
        tax: AdvanceTax {
            integrated: Paise::new(heads.0),
            central: Paise::new(heads.1),
            state_ut: Paise::new(heads.2),
        },
    }
}

fn working(books: &Books) -> Gstr3bWorking {
    match build_gstr3b(books, &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
    }
}

#[test]
fn an_advance_at_18_percent_in_the_same_state_has_central_and_state_tax() {
    // derived: 11,800.00 received for services at 18% in Karnataka (the company's State), which
    // includes the tax. Each head is 9%: 1,180,000 x 9 / 118 = 90,000 paise. Taxable value
    // = 1,180,000 - 90,000 - 90,000 = 1,000,000.
    let books = books_with(vec![receipt(
        21,
        date!(2026 - 01 - 10),
        CUSTOMER,
        "ADV-1",
        1_180_000,
        Some("services;18;29"),
    )]);
    let t = tables(&books, january());
    assert_eq!(
        t.received,
        vec![row(
            KARNATAKA,
            false,
            1_180_000,
            1_000_000,
            (0, 90_000, 90_000)
        )]
    );
    assert_eq!(t.adjusted, vec![]);
    assert_eq!(t.issues, vec![]);
    assert_eq!(t.received_vouchers, vec![VoucherId(21)]);
}

#[test]
fn an_advance_at_18_percent_for_another_state_has_integrated_tax() {
    // derived: the same 11,800.00 with the place of supply Maharashtra (27): integrated tax is
    // 18%: 1,180,000 x 18 / 118 = 180,000 paise; taxable value 1,000,000.
    let books = books_with(vec![receipt(
        21,
        date!(2026 - 01 - 10),
        CUSTOMER,
        "ADV-1",
        1_180_000,
        Some("services;18;27"),
    )]);
    let t = tables(&books, january());
    assert_eq!(
        t.received,
        vec![row(
            MAHARASHTRA,
            true,
            1_180_000,
            1_000_000,
            (180_000, 0, 0)
        )]
    );
    assert_eq!(t.issues, vec![]);
}

#[test]
fn an_advance_invoiced_in_the_same_month_is_in_neither_table() {
    // derived: received 10 Jan, invoiced 20 Jan for the whole 1,180,000. The invoice carries
    // its own tax, so 11A = 1,180,000 - 1,180,000 = 0 and 11B (advances of an earlier period) = 0.
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        invoice(
            22,
            date!(2026 - 01 - 20),
            1_000_000,
            &[("ADV-1", 1_180_000)],
        ),
    ]);
    let t = tables(&books, january());
    assert_eq!(t, AdvanceTables::default());
}

#[test]
fn an_advance_invoiced_next_month_is_in_11a_then_in_11b() {
    // derived: received 10 Jan (tax 90,000 + 90,000), invoiced 5 Feb for all of it. January 11A
    // holds the whole advance; February 11A is empty (nothing received) and 11B takes the whole
    // advance off: gross 1,180,000, taxable 1,000,000, tax 90,000 + 90,000.
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        invoice(
            22,
            date!(2026 - 02 - 05),
            1_000_000,
            &[("ADV-1", 1_180_000)],
        ),
    ]);
    let jan = tables(&books, january());
    assert_eq!(
        jan.received,
        vec![row(
            KARNATAKA,
            false,
            1_180_000,
            1_000_000,
            (0, 90_000, 90_000)
        )]
    );
    assert_eq!(jan.adjusted, vec![]);
    let feb = tables(&books, month(2026, time::Month::February));
    assert_eq!(feb.received, vec![]);
    assert_eq!(
        feb.adjusted,
        vec![row(
            KARNATAKA,
            false,
            1_180_000,
            1_000_000,
            (0, 90_000, 90_000)
        )]
    );
    assert_eq!(feb.issues, vec![]);
}

#[test]
fn an_advance_adjusted_in_three_parts_adds_up_to_its_tax() {
    // derived: 1,000.00 (100,000 paise) at 18% in Karnataka. Each head: 100,000 x 9 / 118
    // = 7,627.1186 -> 7,627. Total tax 15,254; taxable 84,746.
    // Invoices set 30,000 (5 Feb), 30,000 (5 Mar) and 40,000 (5 Apr) against it.
    // Cumulative share of one head: 7,627 x 30,000 / 100,000 = 2,288.1 -> 2,288;
    // 7,627 x 60,000 / 100,000 = 4,576.2 -> 4,576, so part 2 = 4,576 - 2,288 = 2,288;
    // 7,627 x 100,000 / 100,000 = 7,627, so part 3 = 7,627 - 4,576 = 3,051.
    // 2,288 + 2,288 + 3,051 = 7,627. Taxable of each part = gross - 2 x head:
    // 30,000 - 4,576 = 25,424; 25,424; 40,000 - 6,102 = 33,898 (sum 84,746).
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            100_000,
            Some("services;18;29"),
        ),
        invoice(22, date!(2026 - 02 - 05), 25_424, &[("ADV-1", 30_000)]),
        invoice(23, date!(2026 - 03 - 05), 25_424, &[("ADV-1", 30_000)]),
        invoice(24, date!(2026 - 04 - 05), 33_898, &[("ADV-1", 40_000)]),
    ]);
    assert_eq!(
        tables(&books, january()).received,
        vec![row(KARNATAKA, false, 100_000, 84_746, (0, 7_627, 7_627))]
    );
    assert_eq!(
        tables(&books, month(2026, time::Month::February)).adjusted,
        vec![row(KARNATAKA, false, 30_000, 25_424, (0, 2_288, 2_288))]
    );
    assert_eq!(
        tables(&books, month(2026, time::Month::March)).adjusted,
        vec![row(KARNATAKA, false, 30_000, 25_424, (0, 2_288, 2_288))]
    );
    assert_eq!(
        tables(&books, month(2026, time::Month::April)).adjusted,
        vec![row(KARNATAKA, false, 40_000, 33_898, (0, 3_051, 3_051))]
    );
}

#[test]
fn an_advance_for_goods_bears_no_tax() {
    // derived: Notification 66/2017-CT: no tax is paid on an advance for goods by a registered
    // person who is not under composition; the tax is on the invoice. So no row, no issue.
    let books = books_with(vec![receipt(
        21,
        date!(2026 - 01 - 10),
        CUSTOMER,
        "ADV-1",
        1_180_000,
        Some("goods"),
    )]);
    assert_eq!(tables(&books, january()), AdvanceTables::default());
}

#[test]
fn an_advance_whose_rate_is_not_known_is_taxed_at_18_percent() {
    // derived: Rule 50 proviso: where the rate cannot be determined, 18% applies. So the same
    // figures as the 18% case: 1,180,000 x 9 / 118 = 90,000 per head.
    let books = books_with(vec![receipt(
        21,
        date!(2026 - 01 - 10),
        CUSTOMER,
        "ADV-1",
        1_180_000,
        Some("services;unknown;29"),
    )]);
    assert_eq!(
        tables(&books, january()).received,
        vec![row(
            KARNATAKA,
            false,
            1_180_000,
            1_000_000,
            (0, 90_000, 90_000)
        )]
    );
}

#[test]
fn a_refund_of_an_advance_is_in_no_table_and_one_of_the_same_month_is_refused() {
    // derived: with the refund on 25 Jan, the month of the receipt, no page read says whether
    // Table 11A then holds the advance: an issue names the payment (31). With it on 25 Feb,
    // January is as it was filed: Table 11A is the advance received in the month and not invoiced
    // in it (1,180,000; tax 1,180,000 x 9 / 118 = 90,000 a head; taxable 1,000,000). In February
    // (round s111) the advance is in no table: Table 11B holds advances "adjusted against the
    // supplies being shown in this tax period" (FORM GSTR-1), and there is no supply; the supplier
    // applies "for refund of GST paid on such advances by filing FORM GST RFD-01" (CBIC Circular
    // 137/07/2020-GST, question 2, https://cbic-gst.gov.in/pdf/Circular_Refund_137_7_2020.pdf,
    // read 2026-12-25). So `refunded` has the whole advance with its tax, 90,000 a head. (Before
    // that circular was read the test asserted that February was refused.)
    let mut refund_line = line(CUSTOMER, 1_180_000, false);
    refund_line
        .bills
        .push(bill(BillRefKind::Against, "ADV-1", 1_180_000, false));
    let refund = |on: Date| Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![refund_line.clone(), line(BANK, 1_180_000, true)].into(),
        ..voucher(31, PAYMENT_TYPE, VoucherMode::AsVoucher, on)
    };
    let advance = receipt(
        21,
        date!(2026 - 01 - 10),
        CUSTOMER,
        "ADV-1",
        1_180_000,
        Some("services;18;29"),
    );
    let books = books_with(vec![advance.clone(), refund(date!(2026 - 01 - 25))]);
    let t = tables(&books, january());
    let refund_issue = t
        .issues
        .iter()
        .find(|i| i.voucher == VoucherId(31))
        .unwrap();
    assert!(
        refund_issue.reason.contains("voucher 31"),
        "{refund_issue:?}"
    );
    assert!(refund_issue.reason.contains("refund"), "{refund_issue:?}");
    let later = books_with(vec![advance, refund(date!(2026 - 02 - 25))]);
    let t = tables(&later, january());
    assert_eq!(t.issues, vec![]);
    assert_eq!(
        t.received,
        vec![row(29, false, 1_180_000, 1_000_000, (0, 90_000, 90_000))]
    );
    let t = tables(&later, month(2026, time::Month::February));
    assert!(t.is_empty(), "{t:?}");
    assert_eq!(
        t.refunded,
        vec![row(29, false, 1_180_000, 1_000_000, (0, 90_000, 90_000))]
    );
}

/// A payment of `paise` back to the customer against the advance ADV-1.
fn refund_of(id: u64, on: Date, paise: i64) -> Voucher {
    let mut to_party = line(CUSTOMER, paise, false);
    to_party
        .bills
        .push(bill(BillRefKind::Against, "ADV-1", paise, false));
    Voucher {
        party: Some(CUSTOMER),
        ledger_lines: vec![to_party, line(BANK, paise, true)].into(),
        ..voucher(id, PAYMENT_TYPE, VoucherMode::AsVoucher, on)
    }
}

#[test]
fn what_is_left_after_a_part_refund_is_adjusted_with_its_own_share_of_the_tax() {
    // derived (sources at the test above): 1,180,000 received in January (90,000 a head). On 10
    // February 472,000 goes back: its share is 90,000 x 472 / 1,180 = 36,000 a head, taxable
    // 472,000 - 72,000 = 400,000. On 5 March an invoice takes the other 708,000: 90,000 - 36,000 =
    // 54,000 a head, taxable 708,000 - 108,000 = 600,000, in Table 11B.
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        refund_of(31, date!(2026 - 02 - 10), 472_000),
        invoice(32, date!(2026 - 03 - 05), 600_000, &[("ADV-1", 708_000)]),
    ]);
    let feb = tables(&books, month(2026, time::Month::February));
    assert!(feb.is_empty(), "{feb:?}");
    assert_eq!(
        feb.refunded,
        vec![row(29, false, 472_000, 400_000, (0, 36_000, 36_000))]
    );
    assert_eq!(feb.refunded_tax().unwrap().central, Paise::new(36_000));
    let march = tables(&books, month(2026, time::Month::March));
    assert_eq!(march.issues, vec![]);
    assert_eq!(march.refunded, vec![]);
    assert_eq!(
        march.adjusted,
        vec![row(29, false, 708_000, 600_000, (0, 54_000, 54_000))]
    );
}

#[test]
fn a_refund_and_an_invoice_that_take_more_than_the_advance_are_refused() {
    // derived: 472,000 refunded and 1,000,000 invoiced are 1,472,000, above the 1,180,000
    // received, so the later entry (32) is named and nothing is adjusted.
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        refund_of(31, date!(2026 - 02 - 10), 472_000),
        invoice(32, date!(2026 - 03 - 05), 850_000, &[("ADV-1", 1_000_000)]),
    ]);
    let march = tables(&books, month(2026, time::Month::March));
    let named: Vec<VoucherId> = march.issues.iter().map(|i| i.voucher).collect();
    assert_eq!(named, vec![VoucherId(32)]);
    assert_eq!(march.adjusted, vec![]);
}

#[test]
fn a_refund_of_an_earlier_advance_leaves_3_1_a_as_the_sales_give_it() {
    // derived: the advance of 10 December 2025 is refunded on 25 January. FORM GSTR-3B instruction
    // 1 takes off "value of advances adjusted against invoices" and nothing for a refund, so
    // 3.1(a) of January is the sale alone: 500,000, and 500,000 x 9% = 45,000 a head.
    let w = working(&books_with(vec![
        receipt(
            21,
            date!(2025 - 12 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        refund_of(31, date!(2026 - 01 - 25), 1_180_000),
        invoice(10, date!(2026 - 01 - 15), 500_000, &[]),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::new(500_000));
    assert_eq!(w.outward_tax.central, Paise::new(45_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(45_000));
}

#[test]
fn an_inter_state_advance_set_against_an_intra_state_invoice_takes_integrated_tax_below_zero() {
    // derived: 1,180,000 received on 10 December 2025 for a supply then placed in Maharashtra:
    // integrated tax 1,180,000 x 18 / 118 = 180,000, taxable 1,000,000. The invoice of 20 January
    // is placed in Karnataka: taxable 1,000,000, 90,000 a head. FORM GSTR-3B instruction 1: "Value
    // of invoices ... - value of advances adjusted against invoices": taxable 1,000,000 -
    // 1,000,000 = 0, integrated tax 0 - 180,000 = -180,000, central and State tax 90,000 each. The
    // portal takes negative values in table 3.1 from September 2024 (manual "Create and Submit
    // GSTR-3B", read 2026-12-25).
    let w = working(&books_with(vec![
        receipt(
            21,
            date!(2025 - 12 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;27"),
        ),
        invoice(
            22,
            date!(2026 - 01 - 20),
            1_000_000,
            &[("ADV-1", 1_180_000)],
        ),
    ]));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax.integrated, Paise::new(-180_000));
    assert_eq!(w.outward_tax.central, Paise::new(90_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(90_000));
    assert!(w.outward_below_zero());
}

#[test]
fn an_invoice_against_a_name_two_receipts_share_stops_its_own_month_too() {
    // derived: two January receipts carry the name ADV-1, so which of them the February invoice
    // settles is not known. January is refused naming both receipts; February is refused naming
    // the invoice (23), because its Table 11B would be short and the tax counted twice.
    let advance = |id: u64| {
        receipt(
            id,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        )
    };
    let books = books_with(vec![
        advance(21),
        advance(22),
        invoice(
            23,
            date!(2026 - 02 - 05),
            1_000_000,
            &[("ADV-1", 1_180_000)],
        ),
    ]);
    let named = |period: Period| -> Vec<VoucherId> {
        let t = tables(&books, period);
        t.issues.iter().map(|i| i.voucher).collect()
    };
    assert_eq!(named(january()), vec![VoucherId(21), VoucherId(22)]);
    assert_eq!(
        named(month(2026, time::Month::February)),
        vec![VoucherId(23)]
    );
}

#[test]
fn an_advance_with_no_details_or_from_an_sez_unit_is_refused() {
    // derived: with no details nothing says goods or services, a rate or a place: refused,
    // naming the receipt. An SEZ unit's advance has no rule read: refused too.
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            None,
        ),
        receipt(
            22,
            date!(2026 - 01 - 11),
            SEZ_CUSTOMER,
            "ADV-2",
            1_180_000,
            Some("services;18;29"),
        ),
    ]);
    let t = tables(&books, january());
    assert_eq!(t.received, vec![]);
    let numbers: Vec<VoucherId> = t.issues.iter().map(|i| i.voucher).collect();
    assert_eq!(numbers, vec![VoucherId(21), VoucherId(22)]);
    assert!(t.issues.first().unwrap().reason.contains("receipt 21"));
}

#[test]
fn an_invoice_dated_before_the_receipt_or_taking_too_much_is_refused() {
    // derived: an invoice of 2 Jan cannot settle an advance received on 10 Jan; an invoice of
    // 1,500,000 against an advance of 1,180,000 takes more than there is.
    let early = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        invoice(
            22,
            date!(2026 - 01 - 02),
            1_000_000,
            &[("ADV-1", 1_180_000)],
        ),
    ]);
    assert!(
        tables(&early, january())
            .issues
            .iter()
            .any(|i| i.voucher == VoucherId(22))
    );
    let over = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        invoice(
            22,
            date!(2026 - 01 - 20),
            1_000_000,
            &[("ADV-1", 1_500_000)],
        ),
    ]);
    assert!(
        tables(&over, january())
            .issues
            .iter()
            .any(|i| i.voucher == VoucherId(22))
    );
}

#[test]
fn gstr1_leaves_the_receipt_out_of_the_buckets_when_its_tax_is_in_the_tables() {
    // derived: a receipt with an advance that the tables take is `NotRelevant` (its tax is in
    // 11A); one that they cannot take needs correction and says why.
    let books = books_with(vec![
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        receipt(22, date!(2026 - 01 - 11), CUSTOMER, "ADV-2", 590_000, None),
    ]);
    let (_, buckets) =
        match build_gstr1_with_documents(&books, &gstin(), january(), &pack(), &[]).unwrap() {
            Outcome::Value(built) => built,
            Outcome::Unsupported(u) => panic!("unexpected Unsupported: {u:?}"),
        };
    let find = |id: u64| buckets.iter().find(|b| b.voucher == VoucherId(id)).unwrap();
    assert_eq!(find(21).bucket, Bucket::NotRelevant);
    assert_eq!(find(22).bucket, Bucket::NeedsCorrection);
    assert!(find(22).reason.as_deref().unwrap().contains("receipt 22"));
    // The plain builder (used by the annual return and the amendment working) does not carry
    // Tables 11A and 11B, so it refuses a period that has them.
    match build_gstr1(&books, &gstin(), january(), &pack()).unwrap() {
        Outcome::Unsupported(_) => {}
        Outcome::Value(_) => panic!("expected Unsupported"),
    }
}

#[test]
fn gstr3b_adds_the_advance_to_3_1_a_and_takes_it_off_when_invoiced() {
    // derived: a sale of 500,000 taxable in January: CGST = SGST = 500,000 x 9% = 45,000.
    // Without an advance: taxable 500,000, central 45,000, state 45,000.
    let sale = invoice(10, date!(2026 - 01 - 15), 500_000, &[]);
    let without = working(&books_with(vec![sale.clone()]));
    assert_eq!(without.outward_taxable_value, Paise::new(500_000));
    assert_eq!(without.outward_tax.central, Paise::new(45_000));
    // With the 11,800.00 advance of 10 Jan, not yet invoiced: 11A adds taxable 1,000,000 and
    // 90,000 + 90,000: taxable 1,500,000, central 135,000, state 135,000.
    let with = working(&books_with(vec![
        sale.clone(),
        receipt(
            21,
            date!(2026 - 01 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
    ]));
    assert_eq!(with.outward_taxable_value, Paise::new(1_500_000));
    assert_eq!(with.outward_tax.central, Paise::new(135_000));
    assert_eq!(with.outward_tax.state_ut, Paise::new(135_000));
    // The advance of 10 Dec 2025 invoiced in January by a sale of 1,000,000 that sets 1,180,000
    // against it: the invoice has taxable 1,000,000 and 90,000 + 90,000; 11B takes the same off
    // (taxable 1,000,000, 90,000, 90,000), so 3.1(a) shows the 500,000 sale only.
    let carried = working(&books_with(vec![
        sale,
        receipt(
            21,
            date!(2025 - 12 - 10),
            CUSTOMER,
            "ADV-1",
            1_180_000,
            Some("services;18;29"),
        ),
        invoice(
            22,
            date!(2026 - 01 - 20),
            1_000_000,
            &[("ADV-1", 1_180_000)],
        ),
    ]));
    assert_eq!(carried.outward_taxable_value, Paise::new(500_000));
    assert_eq!(carried.outward_tax.central, Paise::new(45_000));
    assert_eq!(carried.outward_tax.state_ut, Paise::new(45_000));
}

#[test]
fn gstr3b_refuses_an_advance_it_cannot_work_out() {
    // derived: a receipt with no details is refused, naming it, rather than left out of 3.1(a).
    let books = books_with(vec![receipt(
        21,
        date!(2026 - 01 - 10),
        CUSTOMER,
        "ADV-1",
        1_180_000,
        None,
    )]);
    match build_gstr3b(&books, &gstin(), january(), &pack(), None).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("receipt 21"), "{}", u.reason),
        Outcome::Value(w) => panic!("expected Unsupported, got {w:?}"),
    }
}

#[test]
fn a_company_with_no_advances_has_empty_tables() {
    // derived: books with only a sale have no advance, so the tables are empty.
    let books = books_with(vec![invoice(10, date!(2026 - 01 - 15), 500_000, &[])]);
    assert_eq!(tables(&books, january()), AdvanceTables::default());
}
