//! Round s99: sales through an e-commerce operator, posted through the engine, reach GSTR-1
//! Table 14 and GSTR-3B 3.1.1(ii), and the JSON export says it does not carry Table 14.
//!
//! Provenance: `derived`, by hand, beside each case. Sources, read 2026-12-20: the GSTN advisory
//! on Tables 14 and 15 (<https://tutorial.gst.gov.in/downloads/news/updated_advisory_new_table1415_cr23892_sj_10.01.2024.pdf>):
//! 14(a) lists by operator the supplies of section 52 already in Tables 4 to 10; 14(b) lists those
//! of section 9(5), net of credit and debit notes, and fills GSTR-3B 3.1.1(ii); the GSTR-3B advisory on
//! s.9(5) (<https://tutorial.gst.gov.in/downloads/news/gstr_3b_sec_9_5_advisory_19_07_22.pdf>): the
//! supplier does not put such supplies in 3.1(a). Tax is 18 per cent (CGST 9 and SGST 9 within
//! Karnataka, IGST 18 between States).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, Period, StockItemId, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, EcommerceSection, EcommerceSupply, RegistrationType, ReservedGroup, Voucher,
    VoucherMode,
};
use s23_fixture::{
    COMPANY, IGST, KA_BUYER, SALES, gstin_of, invoice, items, note_of, ok, party, widget,
};
use time::macros::date;

const UNREGISTERED_MH: LedgerId = LedgerId(50);
const OPERATOR_A: LedgerId = LedgerId(51);
const OPERATOR_B: LedgerId = LedgerId(52);
const STAY: StockItemId = StockItemId(2);

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

/// The shared company with an unregistered buyer in Maharashtra, two operators and a service item
/// (SAC 9985).
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    let mut buyer = party(
        UNREGISTERED_MH,
        "Walk-in Buyer",
        ReservedGroup::SundryDebtors,
        "27RSTUV3456W1Z",
        27,
    );
    let details = buyer.party.as_mut().unwrap();
    details.registration = RegistrationType::Unregistered;
    details.gstin = None;
    ok(api.execute(Command::CreateLedger(buyer)));
    for (id, name, first14) in [
        (OPERATOR_A, "Marketplace A", "29QRSTU4321V1Z"),
        (OPERATOR_B, "Marketplace B", "27WXYZA8765B1Z"),
    ] {
        let mut op = party(id, name, ReservedGroup::SundryDebtors, first14, 29);
        op.party.as_mut().unwrap().ecommerce_operator = Some(gstin_of(first14));
        ok(api.execute(Command::CreateLedger(op)));
    }
    let mut stay = widget();
    stay.id = STAY;
    "Room stay".clone_into(&mut stay.name);
    stay.hsn = Some(ledgerly_core::Hsn::parse("9985").unwrap());
    ok(api.execute(Command::CreateStockItem(stay)));
    (dir, api)
}

/// Posts a sale or note `v` as voucher `id`, number `number`, dated `on`, with its GST block.
fn post(api: &mut Api, id: u64, number: &str, on: time::Date, mut v: Voucher) {
    v.id = VoucherId(id);
    v.date = on;
    v.number = Some(number.to_owned().into());
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(v)));
}

fn through(operator: LedgerId, section: EcommerceSection) -> EcommerceSupply {
    EcommerceSupply { operator, section }
}

/// A sale of `amount` paise to `buyer` (place of supply `pos`), of the service when `service`.
fn sale(
    buyer: LedgerId,
    pos: u8,
    amount: i64,
    service: bool,
    via: Option<EcommerceSupply>,
) -> Voucher {
    let mut v = Voucher {
        inventory_lines: items(1, amount, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            buyer,
            Some(pos),
            Vec::new(),
        )
    };
    if service {
        v.inventory_lines[0].item = STAY;
    }
    v.rare.ecommerce = via;
    v
}

/// A credit note of `amount` paise on the service sale `reference`, to the Maharashtra buyer.
fn service_note(amount: i64, reference: &str) -> Voucher {
    let mut v = note_of(
        BaseVoucherKind::CreditNote,
        UNREGISTERED_MH,
        Some(27),
        1,
        amount,
    );
    v.inventory_lines[0].item = STAY;
    v.reference = Some(reference.to_owned().into());
    v
}

/// The books of the next two tests: S/1 (service, s.9(5) through A), S/2 (goods, s.52 through B)
/// and S/3 (goods, no operator), all on 5 Nov 2026.
fn three_sales() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = file();
    let nov = date!(2026 - 11 - 05);
    post(
        &mut api,
        1,
        "S/1",
        nov,
        sale(
            UNREGISTERED_MH,
            27,
            800_000,
            true,
            Some(through(OPERATOR_A, EcommerceSection::Pays95)),
        ),
    );
    post(
        &mut api,
        2,
        "S/2",
        nov,
        sale(
            KA_BUYER,
            29,
            1_000_000,
            false,
            Some(through(OPERATOR_B, EcommerceSection::Collects52)),
        ),
    );
    post(
        &mut api,
        3,
        "S/3",
        nov,
        sale(UNREGISTERED_MH, 27, 500_000, false, None),
    );
    (dir, api)
}

#[test]
fn the_three_kinds_of_sale_land_in_their_own_tables_and_the_two_returns_agree() {
    // derived: S/1 a service of 8,000.00 (800,000 paise) to an unregistered buyer in Maharashtra
    // through A under s.9(5): IGST 144,000. S/2 goods of 10,000.00 to a registered buyer in
    // Karnataka through B under s.52: CGST 90,000 + SGST 90,000. S/3 goods of 5,000.00 to the
    // Maharashtra buyer, no operator: IGST 90,000.
    // GSTR-1: 14(a) has B's one row (1,000,000), 14(b) has A's (800,000); Table 4 holds S/2 only
    // and Table 7 S/3 only; neither holds S/1.
    // GSTR-3B: 3.1(a) = S/2 + S/3 = 1,500,000 with IGST 90,000, CGST 90,000, SGST 90,000;
    // 3.1.1(ii) = S/1 = 800,000 with IGST 144,000; 3.2 holds S/3 only.
    let (_dir, api) = three_sales();
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, november()));
    assert!(ret.is_complete());
    let t = &ret.ecommerce;
    assert_eq!(t.collects_52.len(), 1);
    assert_eq!(t.collects_52[0].net_value, Paise::new(1_000_000));
    assert_eq!(t.collects_52[0].central, Paise::new(90_000));
    assert_eq!(t.collects_52[0].state_ut, Paise::new(90_000));
    assert_eq!(t.pays_95.len(), 1);
    assert_eq!(t.pays_95[0].net_value, Paise::new(800_000));
    assert_eq!(t.pays_95[0].integrated, Paise::new(144_000));
    assert_eq!(t.pays_95[0].operator, gstin_of("29QRSTU4321V1Z"));
    let sections = ret.sections().unwrap();
    assert_eq!(
        sections.iter().find(|s| s.code == "14(a)").unwrap().taxable,
        Some(Paise::new(1_000_000))
    );
    assert_eq!(
        sections.iter().find(|s| s.code == "14(b)").unwrap().taxable,
        Some(Paise::new(800_000))
    );
    let table_4: i64 = ret
        .gstr1
        .b2b
        .iter()
        .flat_map(|p| &p.invoices)
        .flat_map(|i| &i.items)
        .map(|l| l.taxable.get())
        .sum();
    let table_7: i64 = ret.gstr1.b2cs.iter().map(|l| l.line.taxable.get()).sum();
    assert_eq!((table_4, table_7), (1_000_000, 500_000));
}

#[test]
fn the_three_kinds_of_sale_land_in_3_1_a_and_3_1_1_ii_and_the_returns_agree() {
    // derived: the same three sales (see above). GSTR-3B: 3.1(a) = S/2 + S/3 = 1,500,000 with IGST
    // 90,000, CGST 90,000, SGST 90,000; 3.1.1(ii) = S/1 = 800,000 with IGST 144,000; 3.2 holds S/3
    // only. Each agrees with GSTR-1: 3.1(a) with Tables 4 and 7, 3.1.1(ii) with 14(b).
    let (_dir, api) = three_sales();
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, november()));

    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::new(1_500_000));
    assert_eq!(w.outward_tax.integrated, Paise::new(90_000));
    assert_eq!(w.outward_tax.central, Paise::new(90_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(90_000));
    let Outcome::Value(pays) = &w.ecommerce_pays else {
        panic!("3.1.1(ii) was not worked out");
    };
    assert_eq!(pays.taxable_value, Paise::new(800_000));
    assert_eq!(pays.tax.integrated, Paise::new(144_000));
    let Outcome::Value(rows) = &w.inter_state_supplies else {
        panic!("3.2 was not worked out");
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].taxable_value, Paise::new(500_000));
    // GSTR-1 against GSTR-3B: 3.1(a) with Tables 4, 5 and 7, and 3.1.1(ii) with 14(b)
    let Outcome::Value(a) = ret.taxable_vs_gstr3b(&w).unwrap() else {
        panic!("3.1(a) was not compared");
    };
    assert!(a.agrees(), "{a:?}");
    let Outcome::Value(b) = ret.operator_pays_vs_gstr3b(&w).unwrap() else {
        panic!("3.1.1(ii) was not compared");
    };
    assert!(b.agrees(), "{b:?}");

    // the file has no layout for Table 14, so it is refused, saying why
    match api.gstr1_json(&gstin, november()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("Table 14"), "{}", u.reason),
        Outcome::Value(json) => panic!("expected Unsupported, got {json}"),
    }
}

#[test]
fn a_return_in_a_later_month_is_netted_and_one_with_no_sale_to_net_is_below_zero() {
    // derived: October S/1 a service of 8,000.00 through A under s.9(5): IGST 144,000. November
    // S/2 of 4,000.00 through A (IGST 72,000) and CN/1 of 1,000.00 on S/1 (IGST 18,000): 14(b)
    // and 3.1.1(ii) of November are 400,000 - 100,000 = 300,000 with IGST 54,000, and the note is
    // not in 3.1(a), which is nil. October's own 14(b) is 800,000.
    let (_dir, mut api) = file();
    let via = Some(through(OPERATOR_A, EcommerceSection::Pays95));
    post(
        &mut api,
        1,
        "S/1",
        date!(2026 - 10 - 05),
        sale(UNREGISTERED_MH, 27, 800_000, true, via),
    );
    post(
        &mut api,
        2,
        "S/2",
        date!(2026 - 11 - 05),
        sale(UNREGISTERED_MH, 27, 400_000, true, via),
    );
    post(
        &mut api,
        3,
        "CN/1",
        date!(2026 - 11 - 12),
        service_note(100_000, "S/1"),
    );
    let gstin = gstin_of(COMPANY);
    let oct = ok(api.gstr1(&gstin, october()));
    assert_eq!(oct.ecommerce.pays_95[0].net_value, Paise::new(800_000));
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.ecommerce.pays_95.len(), 1);
    assert_eq!(nov.ecommerce.pays_95[0].net_value, Paise::new(300_000));
    assert_eq!(nov.ecommerce.pays_95[0].integrated, Paise::new(54_000));
    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    let Outcome::Value(pays) = &w.ecommerce_pays else {
        panic!("3.1.1(ii) was not worked out");
    };
    assert_eq!(pays.taxable_value, Paise::new(300_000));
    assert_eq!(pays.tax.integrated, Paise::new(54_000));
    let Outcome::Value(agree) = nov.operator_pays_vs_gstr3b(&w).unwrap() else {
        panic!("3.1.1(ii) was not compared");
    };
    assert!(agree.agrees(), "{agree:?}");

    // a month with the return and no sale: the row and 3.1.1(ii) are 0 - 100,000 = -100,000 with
    // IGST -18,000 (round s111, sources in ledgerly-gst `s99_ecommerce_gstr1.rs`; before they were
    // read the row was refused), and the two agree
    let (_dir, mut api) = file();
    post(
        &mut api,
        1,
        "S/1",
        date!(2026 - 10 - 05),
        sale(UNREGISTERED_MH, 27, 800_000, true, via),
    );
    post(
        &mut api,
        2,
        "S/3",
        date!(2026 - 11 - 06),
        sale(UNREGISTERED_MH, 27, 500_000, false, None),
    );
    post(
        &mut api,
        3,
        "CN/1",
        date!(2026 - 11 - 12),
        service_note(100_000, "S/1"),
    );
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.ecommerce.pays_95.len(), 1);
    assert_eq!(nov.ecommerce.pays_95[0].net_value, Paise::new(-100_000));
    assert_eq!(nov.ecommerce.pays_95[0].integrated, Paise::new(-18_000));
    assert_eq!(nov.ecommerce.issues.len(), 0);
    assert!(nov.is_complete());
    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::new(500_000));
    let Outcome::Value(agree) = nov.operator_pays_vs_gstr3b(&w).unwrap() else {
        panic!("3.1.1(ii) was not compared");
    };
    assert_eq!(agree.gstr3b, Paise::new(-100_000));
    assert!(agree.agrees(), "{agree:?}");
}

#[test]
fn a_company_with_no_operator_gets_the_returns_it_got_before() {
    // derived: S/1 goods of 5,000.00 to the Maharashtra buyer, IGST 90,000: Table 7 and 3.1(a)
    // hold 500,000 and 90,000; Table 14 and 3.1.1(ii) are empty, no row 14 is shown, and the
    // JSON file is written.
    let (_dir, mut api) = file();
    post(
        &mut api,
        1,
        "S/1",
        date!(2026 - 11 - 05),
        sale(UNREGISTERED_MH, 27, 500_000, false, None),
    );
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, november()));
    assert_eq!(ret.ecommerce, ledgerly_gst::gstr1::EcoTables::default());
    assert!(
        ret.sections()
            .unwrap()
            .iter()
            .all(|s| !s.code.starts_with("14"))
    );
    let w = ok(api.gstr3b(&gstin, november()));
    assert_eq!(w.outward_taxable_value, Paise::new(500_000));
    assert_eq!(w.outward_tax.integrated, Paise::new(90_000));
    assert_eq!(
        w.ecommerce_pays,
        Outcome::Value(ledgerly_api::EcommercePays::default())
    );
    assert!(matches!(
        api.gstr1_json(&gstin, november()).unwrap(),
        Outcome::Value(_)
    ));
}

/// What voucher `id` posts to `ledger`: debits less credits, in paise.
fn net_debit(api: &Api, id: u64, ledger: LedgerId) -> i64 {
    let books = ok(api.books());
    let v = books.vouchers.get(&VoucherId(id)).unwrap();
    v.ledger_lines
        .iter()
        .filter(|l| l.ledger == ledger)
        .map(|l| match l.amount.side {
            DrCr::Dr => l.amount.amount.get(),
            DrCr::Cr => -l.amount.amount.get(),
        })
        .sum()
}

/// Debits less credits of the whole voucher: nil when it balances.
fn imbalance(api: &Api, id: u64) -> i64 {
    let books = ok(api.books());
    let v = books.vouchers.get(&VoucherId(id)).unwrap();
    v.ledger_lines
        .iter()
        .map(|l| match l.amount.side {
            DrCr::Dr => l.amount.amount.get(),
            DrCr::Cr => -l.amount.amount.get(),
        })
        .sum()
}

#[test]
fn a_section_9_5_sale_posts_no_output_tax_and_a_section_52_sale_still_does() {
    // derived: Circular 167/23/2021-GST (read 2026-12-20) says the invoice of a supply under s.9(5)
    // "will be issued by ECO", so the seller's voucher charges no tax, as a purchase under reverse
    // charge does. S/1 is a service of 8,000.00 (800,000 paise) through A under s.9(5): the buyer
    // is debited 800,000 and IGST is untouched (0); the voucher balances. CN/1 of 100,000 on it
    // credits the buyer 100,000 and posts no IGST. S/2, the same sale under s.52, charges IGST
    // 144,000: the buyer is debited 944,000 and IGST is credited 144,000. GSTR-1 14(b) still
    // shows the worked tax, 144,000 less 18,000 for the note.
    let (_dir, mut api) = file();
    let nov = date!(2026 - 11 - 05);
    let pays = Some(through(OPERATOR_A, EcommerceSection::Pays95));
    post(
        &mut api,
        1,
        "S/1",
        nov,
        sale(UNREGISTERED_MH, 27, 800_000, true, pays),
    );
    post(
        &mut api,
        2,
        "S/2",
        nov,
        sale(
            UNREGISTERED_MH,
            27,
            800_000,
            true,
            Some(through(OPERATOR_B, EcommerceSection::Collects52)),
        ),
    );
    post(
        &mut api,
        3,
        "CN/1",
        date!(2026 - 11 - 12),
        service_note(100_000, "S/1"),
    );
    assert_eq!(net_debit(&api, 1, IGST), 0);
    assert_eq!(net_debit(&api, 1, UNREGISTERED_MH), 800_000);
    assert_eq!(imbalance(&api, 1), 0);
    assert_eq!(net_debit(&api, 3, IGST), 0);
    assert_eq!(net_debit(&api, 3, UNREGISTERED_MH), -100_000);
    assert_eq!(imbalance(&api, 3), 0);
    assert_eq!(net_debit(&api, 2, IGST), -144_000);
    assert_eq!(net_debit(&api, 2, UNREGISTERED_MH), 944_000);
    assert_eq!(imbalance(&api, 2), 0);
    let gstin = gstin_of(COMPANY);
    let ret = ok(api.gstr1(&gstin, november()));
    assert!(ret.is_complete());
    assert_eq!(ret.ecommerce.pays_95[0].net_value, Paise::new(700_000));
    assert_eq!(ret.ecommerce.pays_95[0].integrated, Paise::new(126_000));
    let w = ok(api.gstr3b(&gstin, november()));
    // only S/2's IGST of 144,000 is the seller's output tax
    assert_eq!(w.outward_tax.integrated, Paise::new(144_000));
}

#[test]
fn an_e_invoice_names_the_operator_under_section_52_and_is_refused_under_section_9_5() {
    // derived: S/2 of the three sales went through Marketplace B, which collects tax at source:
    // the e-invoice schema's TranDtls.EcmGstin is the operator's GSTIN. S/1 is a sale on which the
    // operator pays the tax, whose invoice the operator issues (Circular 167/23/2021-GST, answer
    // 10), so the seller has none to make.
    let (_dir, api) = three_sales();
    let json = ok(api.einvoice_json(VoucherId(2)));
    assert!(json.contains("EcmGstin"), "{json}");
    assert!(json.contains(gstin_of("27WXYZA8765B1Z").as_str()), "{json}");
    match api.einvoice_json(VoucherId(1)).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("9(5)"), "{}", u.reason),
        Outcome::Value(json) => panic!("expected Unsupported, got {json}"),
    }
}
