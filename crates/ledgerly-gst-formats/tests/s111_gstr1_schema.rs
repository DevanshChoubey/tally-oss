//! GSTR-1 and GSTR-1A JSON against the schema GSTN publishes (round s111).
//!
//! Provenance: `derived` from the request schemas on GSTN's developer portal (public pages, no
//! sign-in), <https://developer.gst.gov.in/apiportal/taxpayer/returns>, read 2026-12-25:
//! "GSTR1 - Save GSTR1 data", v4.1 (4 February 2025, Table 12 in two lists) and v4.0
//! (7 July 2023, one list), and "GSTR1A - Save GSTR1A data" v1.1. The portal's current versions
//! (v5.0, v2.0) list no schema that can be opened. The rules are written out here by hand; the
//! schema files are not in the repository. The JSON this file builds was also run through a JSON
//! Schema validator with the downloaded files on 2026-12-25.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Decimal, Gstin, Hsn, Paise, Period, Qty, Rate, StateCode, Uin};
use ledgerly_gst_formats::FormatError;
use ledgerly_gst_formats::gstr1::{
    B2bInvoice, B2bInvoiceType, B2bParty, B2baInvoice, B2baParty, B2clGroup, B2clInvoice, B2csKind,
    B2csRow, CdnrNote, CdnrParty, CdnurNote, CdnurType, DocIssue, DocRange, DocType, ExpGroup,
    ExpInvoice, ExpItem, Gstr1, Gstr1a, HsnRow, ItemTax, LineItem, NilRow, NilSupplyKind, NoteKind,
    RecipientId, gstr1_to_json, gstr1_to_json_with_hsn_tabs, gstr1a_to_json,
};
use serde_json::Value;
use time::macros::date;

fn rs(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

/// Invented GSTINs with valid check digits.
const SUPPLIER: &str = "29ABCDE1234F1ZW";
const BUYER: &str = "07AAACL0000A1ZP";

fn igst(rate: i64, taxable: i64, tax: i64) -> LineItem {
    LineItem {
        rate: Rate(Decimal::from(rate)),
        taxable: rs(taxable),
        tax: ItemTax::Igst(rs(tax)),
        cess: Paise::ZERO,
    }
}

fn invoice(num: &str, inv_type: B2bInvoiceType, items: Vec<LineItem>, value: i64) -> B2bInvoice {
    B2bInvoice {
        num: num.into(),
        date: date!(2026 - 11 - 05),
        value: rs(value),
        pos: state(7),
        reverse_charge: false,
        inv_type,
        items,
    }
}

fn hsn(code: &str, uqc: &str, qty: Decimal, taxable: i64, tax: i64) -> HsnRow {
    HsnRow {
        hsn: Hsn::parse(code).unwrap(),
        description: "Pumps for liquids, whether or not fitted with a measuring device".into(),
        uqc: uqc.into(),
        qty: Qty(qty),
        value: rs(taxable + tax),
        taxable: rs(taxable),
        rate: Rate(Decimal::from(18)),
        igst: rs(tax),
        cgst: Paise::ZERO,
        sgst: Paise::ZERO,
        cess: Paise::ZERO,
    }
}

#[allow(clippy::too_many_lines, reason = "one block for each table")]
fn full() -> Gstr1 {
    Gstr1 {
        gstin: Gstin::parse(SUPPLIER).unwrap(),
        period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
        aggregate_turnover: None,
        current_turnover: None,
        b2b: vec![
            B2bParty {
                ctin: Gstin::parse(BUYER).unwrap().into(),
                invoices: vec![
                    invoice(
                        "INV/001",
                        B2bInvoiceType::Regular,
                        vec![igst(18, 10_000, 1_800), igst(5, 2_000, 100)],
                        13_900,
                    ),
                    invoice(
                        "SEZ-1",
                        B2bInvoiceType::SezWithPayment,
                        vec![igst(18, 1_000, 180)],
                        1_180,
                    ),
                    invoice(
                        "SEZ-2",
                        B2bInvoiceType::SezWithoutPayment,
                        vec![igst(18, 1_000, 0)],
                        1_000,
                    ),
                    invoice(
                        "DE-1",
                        B2bInvoiceType::DeemedExport,
                        vec![igst(18, 1_000, 180)],
                        1_180,
                    ),
                ],
            },
            B2bParty {
                // The UIN of the schema's own pattern shape, invented.
                ctin: RecipientId::Uin(Uin::parse("0717UNO00157UNO").unwrap()),
                invoices: vec![invoice(
                    "U-1",
                    B2bInvoiceType::Regular,
                    vec![igst(18, 100, 18)],
                    118,
                )],
            },
        ],
        b2cl: vec![B2clGroup {
            pos: state(7),
            invoices: vec![B2clInvoice {
                num: "L-1".into(),
                date: date!(2026 - 11 - 06),
                value: rs(118_000),
                items: vec![igst(18, 100_000, 18_000)],
            }],
        }],
        b2cs: vec![
            B2csRow {
                intra_state: true,
                kind: B2csKind::Other,
                pos: state(29),
                line: LineItem {
                    rate: Rate(Decimal::from(18)),
                    taxable: rs(-500),
                    tax: ItemTax::CgstSgst {
                        cgst: rs(-45),
                        sgst: rs(-45),
                    },
                    cess: Paise::ZERO,
                },
            },
            B2csRow {
                intra_state: false,
                // The 14th character of an e-commerce operator's registration for tax collected
                // at source is C (schema definition `etin`).
                kind: B2csKind::Ecommerce {
                    etin: Gstin::parse("24AAACB1111C1C4").unwrap(),
                },
                pos: state(7),
                line: igst(18, 1_000, 180),
            },
        ],
        cdnr: vec![CdnrParty {
            ctin: Gstin::parse(BUYER).unwrap().into(),
            notes: vec![CdnrNote {
                kind: NoteKind::Credit,
                num: "CN/1".into(),
                date: date!(2026 - 11 - 08),
                value: rs(1_180),
                pos: state(7),
                reverse_charge: false,
                inv_type: B2bInvoiceType::Regular,
                items: vec![igst(18, 1_000, 180)],
            }],
        }],
        cdnur: vec![
            cdnur(CdnurType::B2cl { pos: state(7) }, "CN/2", 180),
            cdnur(CdnurType::ExportWithPayment, "CN/3", 180),
            cdnur(CdnurType::ExportWithoutPayment, "DN/4", 0),
        ],
        exp: vec![
            ExpGroup {
                with_payment: true,
                invoices: vec![export("EX-1", 18, 180, Some("1234567"))],
            },
            ExpGroup {
                with_payment: false,
                invoices: vec![export("EX-2", 0, 0, None)],
            },
        ],
        nil: vec![
            NilRow {
                kind: NilSupplyKind::InterB2b,
                nil_rated: rs(10),
                exempt: rs(20),
                non_gst: Paise::ZERO,
            },
            NilRow {
                kind: NilSupplyKind::IntraB2c,
                nil_rated: rs(-10),
                exempt: Paise::ZERO,
                non_gst: rs(3),
            },
        ],
        hsn: vec![
            hsn("8413", "NOS", Decimal::from(2), 10_000, 1_800),
            hsn("998314", "NA", Decimal::ZERO, 1_000, 180),
        ],
        doc_issue: vec![DocIssue {
            doc_type: DocType::OutwardInvoice,
            ranges: vec![DocRange {
                from: "INV/001".into(),
                to: "INV/020".into(),
                total: 20,
                cancelled: 1,
            }],
        }],
    }
}

fn cdnur(ur_type: CdnurType, num: &str, tax: i64) -> CdnurNote {
    CdnurNote {
        ur_type,
        kind: NoteKind::Credit,
        num: num.into(),
        date: date!(2026 - 11 - 09),
        value: rs(1_000 + tax),
        items: vec![igst(18, 1_000, tax)],
    }
}

fn export(num: &str, rate: i64, tax: i64, bill: Option<&str>) -> ExpInvoice {
    ExpInvoice {
        num: num.into(),
        date: date!(2026 - 11 - 10),
        value: rs(1_000 + tax),
        port_code: bill.map(|_| "INMAA1".to_owned()),
        shipping_bill: bill.map(|b| (b.to_owned(), date!(2026 - 11 - 11))),
        items: vec![ExpItem {
            rate: Rate(Decimal::from(rate)),
            taxable: rs(1_000),
            igst: rs(tax),
            cess: Paise::ZERO,
        }],
    }
}

fn amended() -> Gstr1a {
    Gstr1a {
        gstin: Gstin::parse(SUPPLIER).unwrap(),
        period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
        b2ba: vec![B2baParty {
            ctin: Gstin::parse(BUYER).unwrap().into(),
            invoices: vec![B2baInvoice {
                original_num: "INV/001".into(),
                original_date: date!(2026 - 11 - 05),
                amended: invoice(
                    "INV/001A",
                    B2bInvoiceType::Regular,
                    vec![igst(18, 9_000, 1_620)],
                    10_620,
                ),
            }],
        }],
    }
}

fn parsed(json: &str) -> Value {
    serde_json::from_str(json).unwrap()
}

fn keys(v: &Value) -> Vec<&str> {
    let mut k: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    k.sort_unstable();
    k
}

fn refused(r: &Gstr1, path: &str) {
    match gstr1_to_json(r) {
        Err(FormatError::Field { field, .. }) => assert_eq!(field, path),
        other => panic!("{path}: expected a field error, got {other:?}"),
    }
}

/// Table 12. An entry with a rate (`rt`) may hold `val` only as 0, and the portal's sample
/// request has none; `qty` is a multiple of 0.01, below zero allowed (as are the amounts).
#[test]
fn table_12_entries_hold_what_the_schema_allows() {
    let r = full();
    // 1.235 KGS returned: two decimals, half away from zero: -1.24.
    let b2c = [hsn("8424", "KGS", Decimal::new(-1_235, 3), -100, -18)];
    let text = gstr1_to_json_with_hsn_tabs(&r, &r.hsn, &b2c).unwrap();
    let new = parsed(&text);
    let old = parsed(&gstr1_to_json(&r).unwrap());
    for list in ["/hsn/hsn_b2b", "/hsn/hsn_b2c"] {
        for row in new.pointer(list).unwrap().as_array().unwrap() {
            assert_eq!(
                keys(row),
                [
                    "camt", "csamt", "desc", "hsn_sc", "iamt", "num", "qty", "rt", "samt", "txval",
                    "uqc"
                ],
                "{list}"
            );
        }
    }
    assert!(old.pointer("/hsn/data/0/val").is_none());
    assert!(
        text.contains(r#""qty":-1.24,"txval":-100.00,"iamt":-18.00,"#),
        "{text}"
    );
}

/// The section and attribute names of the request schema, for one entry of each table.
#[test]
fn every_section_uses_the_schema_names() {
    let v = parsed(&gstr1_to_json(&full()).unwrap());
    let at = |p: &str| keys(v.pointer(p).unwrap());
    assert_eq!(
        at("/b2b/0/inv/0"),
        ["idt", "inum", "inv_typ", "itms", "pos", "rchrg", "val"]
    );
    assert_eq!(at("/b2b/0/inv/0/itms/0/itm_det"), ["iamt", "rt", "txval"]);
    assert_eq!(at("/b2cl/0/inv/0"), ["idt", "inum", "itms", "val"]);
    assert_eq!(
        at("/b2cs/0"),
        ["camt", "pos", "rt", "samt", "sply_ty", "txval", "typ"]
    );
    assert_eq!(
        at("/b2cs/1"),
        ["etin", "iamt", "pos", "rt", "sply_ty", "txval", "typ"]
    );
    assert_eq!(
        at("/cdnr/0/nt/0"),
        [
            "inv_typ", "itms", "nt_dt", "nt_num", "ntty", "pos", "rchrg", "val"
        ]
    );
    assert_eq!(
        at("/cdnur/0"),
        ["itms", "nt_dt", "nt_num", "ntty", "pos", "typ", "val"]
    );
    // "not required: pos" for EXPWP and EXPWOP.
    assert_eq!(
        at("/cdnur/1"),
        ["itms", "nt_dt", "nt_num", "ntty", "typ", "val"]
    );
    assert_eq!(
        at("/exp/0/inv/0"),
        ["idt", "inum", "itms", "sbdt", "sbnum", "sbpcode", "val"]
    );
    assert_eq!(
        at("/nil/inv/0"),
        ["expt_amt", "ngsup_amt", "nil_amt", "sply_ty"]
    );
    assert_eq!(
        at("/doc_issue/doc_det/0/docs/0"),
        ["cancel", "from", "net_issue", "num", "to", "totnum"]
    );
    let a = parsed(&gstr1a_to_json(&amended()).unwrap());
    assert_eq!(
        keys(a.pointer("/b2ba/0/inv/0").unwrap()),
        [
            "idt", "inum", "inv_typ", "itms", "oidt", "oinum", "pos", "rchrg", "val"
        ]
    );
}

/// Definition `inum`: `^(?=.{1,16}$)([/\-0]*[a-zA-Z0-9/\-]*[a-zA-Z1-9]+[a-zA-Z0-9/\-]*)$`.
#[test]
fn a_document_number_the_schema_refuses_is_refused() {
    for bad in [
        "INV 1",
        "INV,1",
        "INV^1",
        "बिल-1",
        "A\n1",
        "0",
        "0-0/0",
        "INV_1",
    ] {
        let mut r = full();
        r.b2cl[0].invoices[0].num = bad.into();
        refused(&r, "b2cl[0].inv[0].inum");
        let mut r = full();
        r.doc_issue[0].ranges[0].to = bad.into();
        refused(&r, "doc_issue.doc_det[0].docs[0].to");
    }
    for good in ["0012", "/A", "-1", "A/B-12"] {
        let mut r = full();
        r.b2cl[0].invoices[0].num = good.into();
        gstr1_to_json(&r).unwrap();
    }
}

/// Definitions `etin` (14th character C), `sbnum` (3 to 7 digits) and `sbpcode` (letters and
/// digits, 1 to 6).
#[test]
fn an_operator_or_shipping_bill_the_schema_refuses_is_refused() {
    let mut r = full();
    r.b2cs[1].kind = B2csKind::Ecommerce {
        etin: Gstin::parse(BUYER).unwrap(),
    };
    refused(&r, "b2cs[1].etin");
    for bad in ["12", "12345678", "SB1234", ""] {
        let mut r = full();
        r.exp[0].invoices[0].shipping_bill = Some((bad.into(), date!(2026 - 11 - 11)));
        refused(&r, "exp[0].inv[0].sbnum");
    }
    for bad in ["IN-MA", ""] {
        let mut r = full();
        r.exp[0].invoices[0].port_code = Some(bad.into());
        refused(&r, "exp[0].inv[0].sbpcode");
    }
}

/// Definitions `totalValue`, `txval` and `nonEmptyCost` have a minimum of 0; `txvalue` (Table 7),
/// `nonEmptyNil` (Table 8) and `hsnamt` do not.
#[test]
fn an_invoice_or_note_below_zero_is_refused() {
    let mut r = full();
    r.b2b[0].invoices[0].items[1] = igst(5, -2_000, -100);
    refused(&r, "b2b[0].inv[0].itms[1].itm_det.txval");
    let mut r = full();
    r.cdnr[0].notes[0].value = rs(-1_180);
    refused(&r, "cdnr[0].nt[0].val");
    let mut r = full();
    r.exp[0].invoices[0].items[0].igst = rs(-1);
    refused(&r, "exp[0].inv[0].itms[0].iamt");
}
