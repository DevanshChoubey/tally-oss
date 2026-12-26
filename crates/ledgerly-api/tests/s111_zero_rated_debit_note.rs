//! S111: a debit note raised on a customer for an export, a supply to an SEZ or a deemed export,
//! in GSTR-1, GSTR-3B and as an e-invoice.
//!
//! Provenance: `derived`, from the pages read 2026-12-25:
//! * GSTN manual, GSTR-1 Table 9B
//!   (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>):
//!   the registered notes have a Note Type of Debit or Credit (6.7); the unregistered ones are "for
//!   export invoices" too, with the Type exports with or without payment (7.4), the Note Type Debit
//!   or Credit (7.8) and no place of supply for exports (7.9);
//! * GSTR-3B help (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>): 3.1(a) takes "9B
//!   Credit/Debit Notes pertaining to invoices declared in Tables-4, 5, 6C and 15", 3.1(b) those
//!   "pertaining to invoices declared in Table-6A,6B";
//! * the e-invoice supply types SEZWP, SEZWOP, EXPWP, EXPWOP and DEXP and document type DBN, from
//!   the schema page <https://einv-apisandbox.nic.in/version1.03/generate-irn.html> as this
//!   repository read it on 2026-11-27 and 2026-12-21.
//!
//! The working by hand. The Widget is taxed at 18 per cent. The sale INV/0001 of 5 October 2026 is
//! 10 Widgets for 10,000.00. The debit note DN/0001 of 10 November raises the taxable value by
//! 1,000.00: with payment of tax IGST 1,000.00 x 18 / 100 = 180.00 and the note is worth 1,180.00;
//! without payment (bond or LUT) the tax is nil and it is worth 1,000.00. A deemed export in
//! Karnataka is intra-State: CGST 90.00 and SGST 90.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Bucket, Command};
use ledgerly_core::{Decimal, LedgerId, Outcome, Paise, Period, Qty, Rate, VoucherId};
use ledgerly_gst_formats::gstr1::{B2bInvoiceType, CdnurType, ItemTax, LineItem, NoteKind};
use ledgerly_model::{
    Address, BaseVoucherKind, GodownAllocation, InventoryLine, PartyDetails, RegistrationType,
    ReservedGroup, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, ITEM, KA_BUYER, MAIN, SALES, UNIT, company_file, gstin_of, invoice, note_of, ok,
    party, plain, state,
};
use time::macros::date;

const SEZ_UNIT: LedgerId = LedgerId(41);
const ABROAD: LedgerId = LedgerId(42);

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// A company with an SEZ unit in Maharashtra and a buyer in the United States.
fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let mut unit = party(
        SEZ_UNIT,
        "Sez Unit",
        ReservedGroup::SundryDebtors,
        "27ZZZAB1234C1Z",
        27,
    );
    unit.party.as_mut().unwrap().registration = RegistrationType::Sez;
    ok(api.execute(Command::CreateLedger(unit)));
    let abroad = ledgerly_model::Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Overseas,
            gstin: None,
            pan: None,
            state: None,
            address: Address {
                lines: vec!["200 Market Street".to_owned(), "San Francisco".to_owned()],
                pincode: None,
                state: None,
                country: "United States".to_owned(),
            },
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(ABROAD, "Pacific Imports", ReservedGroup::SundryDebtors)
    };
    ok(api.execute(Command::CreateLedger(abroad)));
    (dir, api)
}

/// Posts `draft` as `number` with its engine-built tax, stating the supply `option`.
fn post(api: &mut Api, number: &str, option: &str, mut draft: Voucher) -> Voucher {
    draft
        .rare
        .extra
        .insert("gst_supply_option".to_owned(), option.to_owned());
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(draft))).posted.unwrap()
}

/// The sale INV/0001 to `buyer`, then the note DN/0001 raising it by 1,000.00, each of its option.
fn sale_and_note(
    api: &mut Api,
    buyer: LedgerId,
    pos: Option<u8>,
    (sale_option, note_option): (&str, &str),
) -> Voucher {
    let sale = note_of(BaseVoucherKind::Sales, buyer, pos, 10, 1_000_000);
    let _ = post(api, "INV/0001", sale_option, sale);
    let base = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        buyer,
        pos,
        Vec::new(),
    );
    let mut note = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 11 - 10),
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: vec![InventoryLine {
            refs: ledgerly_model::LineRefs::default(),
            item: ITEM,
            qty: Qty(Decimal::ZERO),
            unit: UNIT,
            rate: Rate(Decimal::ZERO),
            discount_percent: None,
            amount: Paise::new(100_000),
            ledger: Some(SALES),
            godowns: vec![GodownAllocation {
                godown: MAIN,
                batch: None,
                qty: Qty(Decimal::ZERO),
                amount: Paise::new(100_000),
            }],
        }]
        .into(),
        ..base
    };
    note.rare.customer_debit_note = true;
    post(api, "DN/0001", note_option, note)
}

fn row(tax: ItemTax) -> Vec<LineItem> {
    vec![LineItem {
        rate: Rate(Decimal::from(18)),
        taxable: Paise::new(100_000),
        tax,
        cess: Paise::ZERO,
    }]
}

/// `SupTyp`, `Typ`, `Pos` and `TotInvVal` of the note's e-invoice, and its preceding invoice.
fn einvoice(api: &Api, id: VoucherId) -> (String, String, String, String, String) {
    let v: serde_json::Value = serde_json::from_str(&ok(api.einvoice_json(id))).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_owned();
    (
        text(&v["TranDtls"]["SupTyp"]),
        text(&v["DocDtls"]["Typ"]),
        text(&v["BuyerDtls"]["Pos"]),
        v["ValDtls"]["TotInvVal"]
            .to_string()
            .parse::<Decimal>()
            .unwrap()
            .normalize()
            .to_string(),
        text(&v["RefDtls"]["PrecDocDtls"][0]["InvNo"]),
    )
}

// derived (module docs): an export has no place of supply in Table 9B; 3.1(b) takes 1,000.00 with
// IGST 180.00 and 3.1(a) nothing.
#[test]
fn a_note_on_an_export_with_payment_is_a_cdnur_debit_note() {
    let (_dir, mut api) = books();
    let note = sale_and_note(&mut api, ABROAD, None, ("with_payment", "with_payment"));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    assert_eq!(nov.gstr1.cdnur.len(), 1);
    let placed = &nov.gstr1.cdnur[0];
    assert_eq!(placed.ur_type, CdnurType::ExportWithPayment);
    assert_eq!(placed.kind, NoteKind::Debit);
    assert_eq!(placed.value, Paise::new(118_000));
    assert_eq!(placed.items, row(ItemTax::Igst(Paise::new(18_000))));
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.zero_rated_value, Paise::new(100_000));
    assert_eq!(three_b.zero_rated_tax.integrated, Paise::new(18_000));
    assert_eq!(three_b.zero_rated_vouchers, vec![note.id]);
    assert_eq!(three_b.outward_taxable_value, Paise::ZERO);
    let (kind, typ, pos, total, before) = einvoice(&api, note.id);
    assert_eq!((kind.as_str(), typ.as_str()), ("EXPWP", "DBN"));
    assert_eq!((pos.as_str(), before.as_str()), ("96", "INV/0001"));
    assert_eq!(total, "1180");
}

// derived (module docs): under LUT the note carries no tax and is worth 1,000.00.
#[test]
fn a_note_on_an_export_under_lut_carries_no_tax() {
    let (_dir, mut api) = books();
    let note = sale_and_note(&mut api, ABROAD, None, ("under_lut", "under_lut"));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let placed = &nov.gstr1.cdnur[0];
    assert_eq!(placed.ur_type, CdnurType::ExportWithoutPayment);
    assert_eq!(placed.value, Paise::new(100_000));
    assert_eq!(placed.items, row(ItemTax::Igst(Paise::ZERO)));
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.zero_rated_value, Paise::new(100_000));
    assert_eq!(three_b.zero_rated_tax.integrated, Paise::ZERO);
    let (kind, _, _, total, _) = einvoice(&api, note.id);
    assert_eq!((kind.as_str(), total.as_str()), ("EXPWOP", "1000"));
}

// derived (module docs): a CDNR note of its invoice's type, place of supply 27.
#[test]
fn a_note_to_an_sez_unit_is_a_cdnr_debit_note_of_its_invoices_type() {
    let (_dir, mut api) = books();
    let options = ("with_payment", "with_payment");
    let note = sale_and_note(&mut api, SEZ_UNIT, Some(27), options);
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let placed = &nov.gstr1.cdnr[0].notes[0];
    assert_eq!(placed.inv_type, B2bInvoiceType::SezWithPayment);
    assert_eq!(placed.kind, NoteKind::Debit);
    assert_eq!(placed.pos, state(27));
    assert_eq!(placed.value, Paise::new(118_000));
    assert_eq!(placed.items, row(ItemTax::Igst(Paise::new(18_000))));
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.zero_rated_value, Paise::new(100_000));
    assert_eq!(three_b.zero_rated_tax.integrated, Paise::new(18_000));
    let (kind, typ, pos, _, _) = einvoice(&api, note.id);
    assert_eq!(
        (kind.as_str(), typ.as_str(), pos.as_str()),
        ("SEZWP", "DBN", "27")
    );
}

// derived (module docs): a deemed export's invoice is in Table 6C, so its note adds to 3.1(a).
// The sale itself is DEXP too: before this round both were written as B2B.
#[test]
fn a_note_on_a_deemed_export_adds_to_the_taxable_supplies() {
    let (_dir, mut api) = books();
    let options = ("deemed_export", "deemed_export");
    let note = sale_and_note(&mut api, KA_BUYER, Some(29), options);
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let placed = &nov.gstr1.cdnr[0].notes[0];
    assert_eq!(placed.inv_type, B2bInvoiceType::DeemedExport);
    assert_eq!(
        placed.items,
        row(ItemTax::CgstSgst {
            cgst: Paise::new(9_000),
            sgst: Paise::new(9_000),
        })
    );
    let three_b = ok(api.gstr3b(&gstin, november()));
    assert_eq!(three_b.outward_taxable_value, Paise::new(100_000));
    assert_eq!(three_b.outward_tax.central, Paise::new(9_000));
    assert_eq!(three_b.zero_rated_value, Paise::ZERO);
    assert_eq!(einvoice(&api, note.id).0, "DEXP");
    let sale = ok(api.einvoice_voucher("INV", "INV/0001"));
    let json = ok(api.einvoice_json(sale));
    assert!(json.contains(r#""SupTyp":"DEXP""#), "{json}");
}

// derived: the invoice paid IGST and the note is marked under LUT: a note has the nature of its
// invoice, so GSTR-1 holds it back, GSTR-3B shows no figure, and no e-invoice is written.
#[test]
fn a_note_of_another_nature_than_its_invoice_is_refused_naming_the_note() {
    let (_dir, mut api) = books();
    let note = sale_and_note(&mut api, ABROAD, None, ("with_payment", "under_lut"));
    let gstin = gstin_of(COMPANY);
    let nov = ok(api.gstr1(&gstin, november()));
    let entry = nov.buckets.iter().find(|b| b.voucher == note.id).unwrap();
    assert_eq!(entry.bucket, Bucket::NeedsCorrection);
    let reason = entry.reason.clone().unwrap_or_default();
    assert!(
        reason.contains(
            "debit note DN/0001: it is on an export without payment of IGST but its invoice is an \
             export with payment of IGST"
        ),
        "{reason}"
    );
    match api.gstr3b(&gstin, november()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("DN/0001"), "{u:?}"),
        Outcome::Value(_) => panic!("expected a refusal in GSTR-3B"),
    }
    match api.einvoice_json(note.id).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("DN/0001"), "{u:?}"),
        Outcome::Value(json) => panic!("{json}"),
    }
}
