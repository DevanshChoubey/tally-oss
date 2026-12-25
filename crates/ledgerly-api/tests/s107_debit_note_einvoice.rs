//! Round s107: the e-invoice of a debit note raised on a customer (document type `DBN`).
//!
//! Provenance: `derived`, from the NIC e-invoice schema page
//! (<https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, read 2026-12-21) and the
//! cancel page (<https://einv-apisandbox.nic.in/version1.03/cancel-irn.html>, read 2026-12-21):
//! * `DocDtls.Typ` is one of INV, CRN, DBN; `RefDtls.PrecDocDtls` holds `InvNo` and `InvDt`
//!   ("Reference of original invoice, if any", "Date of preceding invoice"), dates as dd/mm/yyyy;
//! * every amount and `Qty` have a minimum of 0, so the amounts of a note are positive;
//! * "Quantity and Unit Quantity Code are mandatory for Goods and optional for Services", and the
//!   check of the gross amount against quantity times unit price is withdrawn, so a price-rise
//!   line of a service carries no `Qty` and `Unit`, `UnitPrice` 0 and `TotAmt` equal to the
//!   taxable value, and a price-rise line of goods carries `Qty` 0 (the minimum), its UQC in `Unit`,
//!   `UnitPrice` 0 and the same `TotAmt` (the portal's own acceptance is not observed);
//! * an IRN is cancelled within 24 hours of its generation.
//!
//! The working by hand. The sale `INV/0001` of 5 October 2026 is 10 Widgets for Rs 10,000.00. The
//! debit note `DN/0001` of 10 November 2026 raises the taxable value of the Repair service
//! (HSN 9987, 18 per cent) by Rs 1,000.00: tax 1,000.00 x 18 / 100 = 180.00, so the note is worth
//! 1,180.00. Intra-State (Karnataka, 29) the tax is CGST 90.00 and SGST 90.00; inter-State
//! (Maharashtra, 27) it is IGST 180.00.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, Command, EInvoiceExportResult, EInvoiceSection, EwbTransport, PageItem, PrintedDocument,
    TransMode, VehicleType,
};
use ledgerly_core::{
    Decimal, Hsn, LedgerId, Outcome, Paise, Qty, Rate, SignedAmount, StockItemId, VoucherId,
};
use ledgerly_model::edoc::{IrnCancelReason, IrnSource};
use ledgerly_model::{
    BaseVoucherKind, EcommerceSection, EcommerceSupply, GodownAllocation, InventoryLine,
    PartyDetails, RegistrationType, ReservedGroup, StockItem, Voucher, VoucherMode,
};
use s23_fixture::{
    BUYER_GSTIN, COMPANY, IRN, KA_BUYER, KA_BUYER_GSTIN, MAIN, MH_BUYER, SALES, SUPPLIER, UNIT,
    b64url, company_file, gstin_of, invoice, items, note_of, ok, save_note,
};
use time::macros::{date, datetime};

const SERVICE: StockItemId = StockItemId(2);
const SEZ_BUYER: LedgerId = LedgerId(41);
const OVERSEAS_BUYER: LedgerId = LedgerId(42);

fn repair() -> StockItem {
    StockItem {
        id: SERVICE,
        name: "Repair".to_owned(),
        hsn: Some(Hsn::parse("9987").unwrap()),
        ..s23_fixture::widget()
    }
}

/// A company file with the Repair service and the sale `INV/0001` to `party` in `pos`.
fn filed(party: LedgerId, pos: u8) -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    ok(api.execute(Command::CreateStockItem(repair())));
    save_note(
        &mut api,
        "INV/0001",
        note_of(BaseVoucherKind::Sales, party, Some(pos), 10, 1_000_000),
    );
    (dir, api)
}

/// A price-rise line: no quantity and no rate, an amount only.
fn rise_lines(item: StockItemId, amount: i64) -> Vec<InventoryLine> {
    vec![InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item,
        qty: Qty(Decimal::ZERO),
        unit: UNIT,
        rate: Rate(Decimal::ZERO),
        discount_percent: None,
        amount: Paise::new(amount),
        ledger: Some(SALES),
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::ZERO),
            amount: Paise::new(amount),
        }],
    }]
}

/// A debit note raised on `party`'s invoice `INV/0001` of 5 October, dated 10 November 2026,
/// with `lines`, as voucher 2.
fn note_with(party: LedgerId, pos: u8, lines: Vec<InventoryLine>) -> Voucher {
    let base = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        party,
        Some(pos),
        Vec::new(),
    );
    let mut note = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 11 - 10),
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: lines.into(),
        ..base
    };
    note.rare.customer_debit_note = true;
    note
}

/// The note that raises the Repair service by `amount` paise.
fn rise_note(party: LedgerId, pos: u8, amount: i64) -> Voucher {
    note_with(party, pos, rise_lines(SERVICE, amount))
}

/// Posts `draft` with its engine-built tax as the screen does, and gives the stored voucher.
fn post(api: &mut Api, number: &str, draft: Voucher) -> Voucher {
    let built = ok(api.invoice_gst(&draft));
    let mut v = draft;
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap()
}

fn why<T: std::fmt::Debug>(out: Result<Outcome<T>, ledgerly_api::ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

/// The Repair service's line: no `Qty` and no `Unit`.
const REPAIR: (&str, &str, &str, &str) = ("Repair", "Y", "9987", "");

/// The JSON of the price-rise note: `line` is the item's description, `IsServc`, code and the
/// `Qty` and `Unit` text (empty for a service); `buyer` is the buyer block's name, GSTIN and
/// place of supply, and `tax` the heads (IGST, CGST, SGST) as written.
fn expected(
    line: (&str, &str, &str, &str),
    buyer: (&str, &str, &str),
    tax: (&str, &str, &str),
) -> String {
    let (desc, servc, hsn, qty_unit) = line;
    let (name, gstin, pos) = buyer;
    let (igst, cgst, sgst) = tax;
    let seller = gstin_of(COMPANY);
    format!(
        concat!(
            r#"{{"Version":"1.1","TranDtls":{{"TaxSch":"GST","SupTyp":"B2B","RegRev":"N","IgstOnIntra":"N"}},"#,
            r#""DocDtls":{{"Typ":"DBN","No":"DN/0001","Dt":"10/11/2026"}},"#,
            r#""SellerDtls":{{"Gstin":"{seller}","LglNm":"Test Traders","Addr1":"12 Test Road","Addr2":"Industrial Area","Loc":"Mysuru","Pin":570001,"Stcd":"29"}},"#,
            r#""BuyerDtls":{{"Gstin":"{gstin}","LglNm":"{name}","Pos":"{pos}","Addr1":"7 Buyer Lane","Loc":"Bengaluru","Pin":560001,"Stcd":"{pos}"}},"#,
            r#""ItemList":[{{"SlNo":"1","PrdDesc":"{desc}","IsServc":"{servc}","HsnCd":"{hsn}",{qty_unit}"UnitPrice":0,"TotAmt":1000.00,"AssAmt":1000.00,"GstRt":18,"IgstAmt":{igst},"CgstAmt":{cgst},"SgstAmt":{sgst},"TotItemVal":1180.00}}],"#,
            r#""ValDtls":{{"AssVal":1000.00,"CgstVal":{cgst},"SgstVal":{sgst},"IgstVal":{igst},"RndOffAmt":0.00,"TotInvVal":1180.00}},"#,
            r#""RefDtls":{{"PrecDocDtls":[{{"InvNo":"INV/0001","InvDt":"05/10/2026"}}]}}}}"#,
        ),
        seller = seller.as_str(),
        gstin = gstin,
        name = name,
        pos = pos,
        igst = igst,
        desc = desc,
        servc = servc,
        hsn = hsn,
        qty_unit = qty_unit,
        cgst = cgst,
        sgst = sgst,
    )
}

// derived: intra-State, CGST 1,000.00 x 9 / 100 = 90.00 and SGST 90.00, IGST nil, the item and
// the note 1,180.00; the service line has no Qty and Unit, UnitPrice 0, TotAmt 1,000.00.
#[test]
fn an_intra_state_note_is_the_whole_dbn_json() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let json = ok(api.einvoice_json(note.id));
    let buyer = gstin_of(KA_BUYER_GSTIN);
    assert_eq!(
        json,
        expected(
            REPAIR,
            ("Ka Buyer", buyer.as_str(), "29"),
            ("0.00", "90.00", "90.00")
        )
    );
}

// derived: inter-State, IGST 1,000.00 x 18 / 100 = 180.00, CGST and SGST nil.
#[test]
fn an_inter_state_note_is_the_whole_dbn_json() {
    let (_dir, mut api) = filed(MH_BUYER, 27);
    let note = post(&mut api, "DN/0001", rise_note(MH_BUYER, 27, 100_000));
    let json = ok(api.einvoice_json(note.id));
    let buyer = gstin_of(BUYER_GSTIN);
    assert_eq!(
        json,
        expected(
            REPAIR,
            ("Mh Buyer", buyer.as_str(), "27"),
            ("180.00", "0.00", "0.00")
        )
    );
}

// derived: the price rise of the Widget (HSN 8501, goods) is 1,000.00 taxable at 18 per cent:
// CGST 90.00 and SGST 90.00, item value 1,180.00. Qty and Unit are mandatory for goods and Qty
// has a minimum of 0, so the line is written with Qty 0, the unit code PCS (the unit's UQC),
// UnitPrice 0 and TotAmt 1,000.00.
#[test]
fn a_price_rise_of_goods_is_the_whole_json_with_quantity_zero() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(
        &mut api,
        "DN/0001",
        note_with(KA_BUYER, 29, rise_lines(s23_fixture::ITEM, 100_000)),
    );
    let json = ok(api.einvoice_json(note.id));
    let buyer = gstin_of(KA_BUYER_GSTIN);
    assert_eq!(
        json,
        expected(
            ("Widget", "N", "8501", r#""Qty":0,"Unit":"PCS","#),
            ("Ka Buyer", buyer.as_str(), "29"),
            ("0.00", "90.00", "90.00")
        )
    );
}

// derived: a debit note moves no stock, so a quantity on it is refused when it is saved (the
// validation's words), and the e-invoice never meets one.
#[test]
fn a_quantity_on_the_note_is_refused_at_saving() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let mut draft = note_with(KA_BUYER, 29, items(2, 100_000, SALES));
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some("DN/0001".into());
    let out = api.execute(Command::PostVoucher(draft));
    assert!(format!("{out:?}").contains("moves no stock"), "{out:?}");
}

/// A party ledger `id` of `registration`, with the Karnataka buyer's address.
fn party_of(id: LedgerId, name: &str, registration: RegistrationType, gstin: bool) -> Command {
    let buyer = s23_fixture::party(id, name, ReservedGroup::SundryDebtors, "29FGHIJ5678K1Z", 29);
    let details = PartyDetails {
        registration,
        gstin: if gstin {
            buyer.party.as_ref().and_then(|p| p.gstin.clone())
        } else {
            None
        },
        ..buyer.party.clone().unwrap()
    };
    Command::CreateLedger(ledgerly_model::Ledger {
        party: Some(details),
        ..buyer
    })
}

// derived: no source read settles a debit note on reverse charge or on an e-commerce operator's
// sale, so each is refused naming the note. Round s111: a note to an SEZ unit or to a party outside
// India is built (`s111_zero_rated_debit_note.rs`); here neither party has an invoice INV/0001, so
// GSTR-1's reason, no invoice to raise or no supply option stated, stands, still naming the note.
#[test]
fn the_cases_no_source_settles_are_refused_naming_the_note() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    ok(api.execute(party_of(
        SEZ_BUYER,
        "Sez Buyer",
        RegistrationType::Sez,
        true,
    )));
    ok(api.execute(party_of(
        OVERSEAS_BUYER,
        "Far Buyer",
        RegistrationType::Overseas,
        false,
    )));
    let named = |mut note: Voucher| {
        note.number = Some("DN/0009".into());
        note
    };
    let sez = why(api.einvoice_check(&named(rise_note(SEZ_BUYER, 29, 100_000))));
    assert!(sez.contains("GSTR-1 leaves this debit note out"), "{sez}");
    let abroad = why(api.einvoice_check(&named(rise_note(OVERSEAS_BUYER, 29, 100_000))));
    assert!(
        abroad.contains("GSTR-1 leaves this debit note out"),
        "{abroad}"
    );
    let mut reverse = named(rise_note(KA_BUYER, 29, 100_000));
    reverse.reverse_charge = true;
    let reverse = why(api.einvoice_check(&reverse));
    assert!(
        reverse.contains("debit note DN/0009 is on reverse charge"),
        "{reverse}"
    );
    let mut operator = named(rise_note(KA_BUYER, 29, 100_000));
    operator.rare.ecommerce = Some(EcommerceSupply {
        operator: LedgerId(99),
        section: EcommerceSection::Collects52,
    });
    let operator = why(api.einvoice_check(&operator));
    assert!(
        operator.contains("debit note DN/0009 is on a sale through an e-commerce operator"),
        "{operator}"
    );
}

// derived: the reference date names the invoice's date; a date that is not the saved invoice's
// is refused. An invoice that is not in the books is refused with or without a date: GSTR-1 leaves
// such a note out (CGST Act s.34(4) has the note declared in the return of its month, and its
// table follows from the invoice), so an IRN would be for a document missing from the returns.
// Changed in the review of the round: the dated INV/0077 was written before.
#[test]
fn the_preceding_invoice_comes_from_the_reference_and_its_date() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let mut wrong = rise_note(KA_BUYER, 29, 100_000);
    wrong.number = Some("DN/0009".into());
    wrong.reference_date = Some(date!(2026 - 10 - 06));
    let reason = why(api.einvoice_check(&wrong));
    assert!(
        reason.contains("debit note DN/0009 gives invoice INV/0001 the date 2026-10-06"),
        "{reason}"
    );
    assert!(reason.contains("dated 2026-10-05 in the books"), "{reason}");
    let mut unknown = rise_note(KA_BUYER, 29, 100_000);
    unknown.number = Some("DN/0009".into());
    unknown.reference = Some("INV/0077".into());
    unknown.reference_date = None;
    let reason = why(api.einvoice_check(&unknown));
    assert!(reason.contains("debit note DN/0009"), "{reason}");
    assert!(
        reason.contains("`INV/0077` names no sales invoice of this party"),
        "{reason}"
    );
    let mut older = rise_note(KA_BUYER, 29, 100_000);
    older.reference = Some("INV/0077".into());
    older.reference_date = Some(date!(2026 - 03 - 20));
    let note = post(&mut api, "DN/0001", older);
    let reason = why(api.einvoice_json(note.id));
    assert!(
        reason.contains("`INV/0077` dated 2026-03-20 names no sales invoice of this party"),
        "{reason}"
    );
}

// derived: the invoice has the Widget at 18 per cent. The Repair service is taxed at 5 per cent and
// is not on it, so a note on the service computes 1,000.00 x 5 / 100 = 50.00, which is not a rate of
// its invoice: GSTR-1 leaves it out and no DBN is written.
#[test]
fn a_note_at_a_rate_its_invoice_did_not_have_is_refused() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let mut service = repair();
    for entry in &mut service.gst_history {
        entry.rate_percent = Some(Rate(Decimal::from(5)));
    }
    ok(api.execute(Command::AlterStockItem(service)));
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let reason = why(api.einvoice_json(note.id));
    assert!(
        reason.contains("debit note DN/0001: it is taxed at 5% but its invoice was not"),
        "{reason}"
    );
}

// Round s110. derived: the Widget is taxed at 18 per cent on 5 October 2026, the invoice's day,
// and at 5 per cent from 1 November. The note of 10 November raises "the tax charged in that tax
// invoice" (CGST Act s.34(3)), so it is taxed at the invoice's rate: 1,000.00 x 18 / 100 = 180.00,
// not 50.00, and a DBN is written.
#[test]
fn a_note_after_a_change_of_rate_has_the_rate_of_its_invoice() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let mut widget = s23_fixture::widget();
    widget.gst_history.push(ledgerly_model::GstHistory {
        effective_from: date!(2026 - 11 - 01),
        taxability: ledgerly_model::Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
    });
    ok(api.execute(Command::AlterStockItem(widget)));
    let draft = note_with(KA_BUYER, 29, rise_lines(s23_fixture::ITEM, 100_000));
    let built = ok(api.invoice_gst(&draft));
    assert_eq!(built.breakup.totals.cgst, Paise::new(9_000));
    assert_eq!(built.breakup.totals.sgst, Paise::new(9_000));
    let note = post(&mut api, "DN/0001", draft.clone());
    let _ = ok(api.einvoice_json(note.id));

    // With the invoice's number alone the two rates cannot both be right: its date is asked for.
    let undated = Voucher {
        reference_date: None,
        ..draft
    };
    let reason = why(api.invoice_gst(&undated));
    assert!(reason.contains("2026-10-05"), "{reason}");
}

// derived: the invoice is inter-State (place of supply 27, IGST) and the note is entered at 29
// (CGST and SGST), so the two differ in place of supply and heads and GSTR-1 leaves the note out.
#[test]
fn a_note_with_another_place_of_supply_than_its_invoice_is_refused() {
    let (_dir, mut api) = filed(MH_BUYER, 27);
    let note = post(&mut api, "DN/0001", rise_note(MH_BUYER, 29, 100_000));
    let reason = why(api.einvoice_json(note.id));
    assert!(
        reason.contains("debit note DN/0001: its place of supply or tax heads differ"),
        "{reason}"
    );
}

// derived: a note with no reference names no invoice, and one with a supply date other than its
// date is not declared by its own month (s.34(4)); GSTR-1 leaves both out.
#[test]
fn a_note_with_no_reference_or_another_supply_date_is_refused() {
    let (_dir, api) = filed(KA_BUYER, 29);
    let mut bare = rise_note(KA_BUYER, 29, 100_000);
    bare.reference = None;
    bare.reference_date = None;
    let reason = why(api.einvoice_check(&bare));
    assert!(reason.contains("names no original invoice"), "{reason}");
    let mut supplied = rise_note(KA_BUYER, 29, 100_000);
    supplied.rare.supply_date = Some(date!(2026 - 11 - 09));
    let reason = why(api.einvoice_check(&supplied));
    assert!(
        reason.contains("its supply date differs from its date"),
        "{reason}"
    );
}

/// The `InvNo` and `InvDt` of the first preceding document of `json`.
fn preceding(json: &str) -> (String, String) {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    let doc = &v["RefDtls"]["PrecDocDtls"][0];
    (
        doc["InvNo"].as_str().unwrap().to_owned(),
        doc["InvDt"].as_str().unwrap().to_owned(),
    )
}

/// The books of [`filed`] with a second `INV/0001`, of 1 April 2027: numbers restart each
/// financial year, so both stand.
fn filed_over_two_years() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = filed(KA_BUYER, 29);
    let mut next = note_of(BaseVoucherKind::Sales, KA_BUYER, Some(29), 5, 500_000);
    next.id = VoucherId(2);
    next.date = date!(2027 - 04 - 01);
    save_note(&mut api, "INV/0001", next);
    (dir, api)
}

/// A price-rise note of 10 May 2027 on `INV/0001`, with this reference date.
fn next_year_note(reference_date: Option<time::Date>) -> Voucher {
    let mut note = rise_note(KA_BUYER, 29, 100_000);
    note.id = VoucherId(3);
    note.date = date!(2027 - 05 - 10);
    note.reference_date = reference_date;
    note
}

// derived: of the two invoices INV/0001 the reference date 1 April 2027 picks the later one, whose
// date is written dd/mm/yyyy: 01/04/2027.
#[test]
fn the_reference_date_picks_the_invoice_among_two_years() {
    let (_dir, mut api) = filed_over_two_years();
    let note = post(
        &mut api,
        "DN/0001",
        next_year_note(Some(date!(2027 - 04 - 01))),
    );
    assert_eq!(
        preceding(&ok(api.einvoice_json(note.id))),
        ("INV/0001".to_owned(), "01/04/2027".to_owned())
    );
}

// derived: with no reference date the number INV/0001 names two invoices, so neither is taken; the
// message names the note, the number and the way out. A credit note is asked the same.
#[test]
fn a_number_used_in_two_years_with_no_date_is_refused_by_name() {
    let (_dir, mut api) = filed_over_two_years();
    let note = post(&mut api, "DN/0001", next_year_note(None));
    let reason = why(api.einvoice_json(note.id));
    assert!(reason.contains("debit note DN/0001"), "{reason}");
    assert!(
        reason.contains("`INV/0001` names 2 sales invoices of this party"),
        "{reason}"
    );
    let mut credit = note_of(BaseVoucherKind::CreditNote, KA_BUYER, Some(29), 1, 100_000);
    credit.date = date!(2027 - 05 - 10);
    credit.reference = Some("INV/0001".into());
    let reason = why(api.einvoice_check(&credit));
    assert!(
        reason.contains("INV/0001 names 2 sales invoices of this party"),
        "{reason}"
    );
}

// derived: the number is matched without regard to case, as GSTR-1 does, and written as the
// invoice has it: INV/0001 of 05/10/2026.
#[test]
fn a_reference_in_another_case_finds_the_invoice() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let mut draft = rise_note(KA_BUYER, 29, 100_000);
    draft.reference = Some("inv/0001".into());
    let note = post(&mut api, "DN/0001", draft);
    assert_eq!(
        preceding(&ok(api.einvoice_json(note.id))),
        ("INV/0001".to_owned(), "05/10/2026".to_owned())
    );
}

// derived: no goods move with a debit note, so the bill of another document is not recorded on
// it, alone or in the IRP's answer, and its IRN can still be cancelled inside the 24 hours.
#[test]
fn an_e_way_bill_is_not_recorded_on_a_debit_note() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let mut answer = ledgerly_api::parse_irp_response(&response(&note_qr("DBN"))).unwrap();
    answer.ewb = Some(ledgerly_model::edoc::EwbFromIrp {
        ewb_no: 191_008_688_443,
        generated_at: datetime!(2026-11-10 11:00:00 +05:30),
        valid_until: None,
    });
    let reason = why(api.record_irn(note.id, &answer, IrnSource::ApiResponse));
    assert!(reason.contains("moves no goods"), "{reason}");
    answer.ewb = None;
    ok(api.record_irn(note.id, &answer, IrnSource::ApiResponse));
    let bill = ledgerly_api::EwbAnswer {
        ewb_no: 191_008_688_443,
        generated_at: datetime!(2026-11-10 11:00:00 +05:30),
        valid_until: None,
    };
    let reason = why(api.record_ewb(note.id, &bill));
    assert!(
        reason.contains("debit note DN/0001 moves no goods"),
        "{reason}"
    );
    assert_eq!(ok(api.edoc_status(note.id)).ewb, None);
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-11-11 10:59:00 +05:30),
    ));
    ok(api.record_irn_cancelled(note.id, IrnCancelReason::Duplicate, ""));
}

// derived: the IRN stands on the IRP for a DBN, so the note cannot stop being one while the IRN is
// active; another alteration (the narration) is taken, as for an invoice. Once the IRN is
// cancelled the note can be made a purchase return.
#[test]
fn a_note_with_an_active_irn_stays_raised_on_a_customer() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let answer = ledgerly_api::parse_irp_response(&response(&note_qr("DBN"))).unwrap();
    ok(api.record_irn(note.id, &answer, IrnSource::ApiResponse));
    let mut worded = note.clone();
    worded.narration = "price rise".into();
    ok(api.execute(Command::AlterVoucher(worded.clone())));
    let mut cleared = worded;
    cleared.rare.customer_debit_note = false;
    let reason = why(api.execute(Command::AlterVoucher(cleared.clone())));
    assert!(
        reason.contains("DN/0001 is registered on the IRP as a DBN document"),
        "{reason}"
    );
    assert!(reason.contains(IRN), "{reason}");
    let books = ok(api.books()).clone();
    assert!(
        books
            .vouchers
            .get(&note.id)
            .unwrap()
            .rare
            .customer_debit_note
    );
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-11-11 10:59:00 +05:30),
    ));
    ok(api.record_irn_cancelled(note.id, IrnCancelReason::DataEntryMistake, "Wrong party"));
    // The guard no longer speaks; the engine's own checks of a purchase return are not its part.
    let out = api.execute(Command::AlterVoucher(cleared));
    assert!(
        !format!("{out:?}").contains("registered on the IRP"),
        "{out:?}"
    );
}

// derived: a debit note to a supplier is the purchase-side document, still refused in words.
#[test]
fn a_debit_note_to_a_supplier_is_still_refused() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let mut ret = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::AsVoucher,
        SUPPLIER,
        Some(29),
        vec![
            ledgerly_model::LedgerLine {
                rare: ledgerly_model::LineRare::new(),
                ledger: SUPPLIER,
                amount: SignedAmount::dr(Paise::new(50_000)),
                bills: Vec::new().into(),
                cost: Vec::new().into(),
            },
            ledgerly_model::LedgerLine {
                rare: ledgerly_model::LineRare::new(),
                ledger: s23_fixture::PURCHASE,
                amount: SignedAmount::cr(Paise::new(50_000)),
                bills: Vec::new().into(),
                cost: Vec::new().into(),
            },
        ],
    );
    ret.id = VoucherId(2);
    ret.date = date!(2026 - 10 - 20);
    ret.number = Some("DN/0001".into());
    let id = ok(api.execute(Command::PostVoucher(ret)))
        .posted
        .unwrap()
        .id;
    let reason = why(api.einvoice_json(id));
    assert!(reason.contains("purchase-side document"), "{reason}");
    assert!(reason.contains("not the company's e-invoice"), "{reason}");
}

// derived: no goods move with a debit note, so its e-way bill is refused, as is Part B in its
// e-invoice JSON, in words that name the note.
#[test]
fn an_e_way_bill_for_a_debit_note_is_refused() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let transport = EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: Some(TransMode::Road),
        distance_km: 120,
        doc_no: None,
        doc_date: None,
        vehicle_no: Some("KA01AB1234".to_owned()),
        vehicle_type: Some(VehicleType::Regular),
    };
    let bill = why(api.eway_bill_json(note.id, &transport));
    assert!(bill.contains("debit note DN/0001 moves no goods"), "{bill}");
    let with_part_b = why(api.einvoice_json_with_ewb(note.id, &transport));
    assert!(with_part_b.contains("moves no goods"), "{with_part_b}");
}

/// A signed QR code in the IRP's shape for the note, the signature a stand-in.
fn note_qr(doc_type: &str) -> String {
    let data = format!(
        "{{\"SellerGstin\":\"{}\",\"BuyerGstin\":\"{}\",\"DocNo\":\"DN/0001\",\"DocTyp\":\"{doc_type}\",\
         \"DocDt\":\"10/11/2026\",\"TotInvVal\":1180,\"ItemCnt\":1,\"MainHsnCode\":\"9987\",\
         \"Irn\":\"{IRN}\"}}",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let payload = serde_json::json!({ "data": data, "iss": "NIC" }).to_string();
    format!(
        "{}.{}.c2lnbmF0dXJl",
        b64url(br#"{"alg":"RS256","typ":"JWT"}"#),
        b64url(payload.as_bytes())
    )
}

fn response(signed_qr: &str) -> String {
    format!(
        r#"{{"AckNo":112610000002399,"AckDt":"2026-11-10 11:00:00","Irn":"{IRN}","SignedQRCode":"{signed_qr}","Status":"ACT"}}"#
    )
}

fn texts(doc: &PrintedDocument) -> Vec<String> {
    doc.pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

// derived: the IRP's answer for the note is recorded when its QR code names DBN, DN/0001, the
// date 10/11/2026 and the value 1,180.00; the same code naming INV is refused on DocTyp. The
// note then prints the IRN, the Ack No. and the Ack Date (11:00 IST is as written).
#[test]
fn the_irps_answer_is_recorded_and_printed_on_the_note() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let wrong = ledgerly_api::parse_irp_response(&response(&note_qr("INV"))).unwrap();
    let reason = why(api.record_irn(note.id, &wrong, IrnSource::ApiResponse));
    assert!(reason.contains("DocTyp"), "{reason}");
    let right = ledgerly_api::parse_irp_response(&response(&note_qr("DBN"))).unwrap();
    ok(api.record_irn(note.id, &right, IrnSource::ApiResponse));
    let status = ok(api.edoc_status(note.id));
    let irn = status.irn.unwrap();
    assert_eq!(irn.document.doc_type, "DBN");
    assert_eq!(irn.document.total.get(), 118_000);
    assert_eq!(status.qr_mismatch, Vec::<String>::new());
    let doc = ok(api.print_voucher_document(note.id));
    let t = texts(&doc);
    assert!(t.contains(&format!("IRN: {IRN}")), "{t:?}");
    assert!(t.contains(&"Ack No.: 112610000002399".to_owned()), "{t:?}");
    assert!(
        t.contains(&"Ack Date: 10-Nov-2026 11:00".to_owned()),
        "{t:?}"
    );
}

// derived: a bulk-result row of type DBN is matched to the customer debit note of that number,
// and not to a purchase-side debit note of the same number.
#[test]
fn a_bulk_result_row_of_type_dbn_is_matched_to_the_note() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let csv = format!(
        "Seller GSTIN,Buyer GSTIN,Document Type,Document No.,Document Date,Ack No.,Ack Date,IRN,Status,Signed QR Code\n\
         {},{},DBN,DN/0001,10/11/2026,112610000002399,2026-11-10 11:00:00,{IRN},ACT,{}\n\
         {},{},DBN,DN/0099,10/11/2026,112610000002400,2026-11-10 11:01:00,{IRN},ACT,x.y.z\n",
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
        note_qr("DBN"),
        gstin_of(COMPANY).as_str(),
        gstin_of(KA_BUYER_GSTIN).as_str(),
    );
    let rows = ok(api.import_irp_bulk(&csv));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].result, Ok(note.id));
    assert!(
        rows[1]
            .result
            .as_ref()
            .unwrap_err()
            .contains("no debit note DN/0099")
    );
}

// derived: AckDt 10 Nov 11:00 IST; 23 h 59 min later is inside the 24 hours, so the IRN is
// cancelled; 24 h 1 min later it is outside them, and no credit-note route is advised for a note.
#[test]
fn the_irn_of_a_note_is_cancelled_inside_24_hours_and_not_outside() {
    let (_dir, mut api) = filed(KA_BUYER, 29);
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let answer = ledgerly_api::parse_irp_response(&response(&note_qr("DBN"))).unwrap();
    ok(api.record_irn(note.id, &answer, IrnSource::ApiResponse));
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-11-11 10:59:00 +05:30),
    ));
    let json = ok(api.irn_cancel_json(note.id, IrnCancelReason::DataEntryMistake, "Wrong rate"));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["Irn"], IRN);
    assert_eq!(v["CnlRsn"], "2");
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-11-11 11:01:00 +05:30),
    ));
    let late = why(api.record_irn_cancelled(note.id, IrnCancelReason::Others, "Late"));
    assert!(late.contains("only within 24 hours"), "{late}");
    assert!(!late.contains("credit note"), "{late}");
    api.set_clock(ledgerly_core::Clock::Fixed(
        datetime!(2026-11-11 10:59:00 +05:30),
    ));
    ok(api.record_irn_cancelled(note.id, IrnCancelReason::DataEntryMistake, "Wrong rate"));
    assert!(ok(api.edoc_status(note.id)).irn_cancelled_at.is_some());
}

// derived: the report lists the note as DBN, pending until its IRN is recorded, then generated;
// its JSON goes into the bulk export file of the period.
#[test]
fn the_report_lists_the_note_as_dbn_and_the_export_writes_it() {
    let (dir, mut api) = filed(KA_BUYER, 29);
    ok(api.set_einvoice_applicable_from(Some(date!(2026 - 10 - 01))));
    let note = post(&mut api, "DN/0001", rise_note(KA_BUYER, 29, 100_000));
    let (from, to) = (date!(2026 - 11 - 01), date!(2026 - 11 - 30));
    let report = ok(api.einvoice_report(from, to));
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].doc_type, "DBN");
    assert_eq!(report.rows[0].number, "DN/0001");
    assert_eq!(report.rows[0].section, EInvoiceSection::Pending);
    let folder = dir.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let written = ok(api.export_einvoices(from, to, &[note.id], &folder));
    assert_eq!(written.len(), 1);
    match &written[0].result {
        EInvoiceExportResult::Written(path) => {
            let text = std::fs::read_to_string(path).unwrap();
            assert!(text.contains(r#""Typ":"DBN""#), "{text}");
        }
        other @ EInvoiceExportResult::NotWritten(_) => panic!("{other:?}"),
    }
    let answer = ledgerly_api::parse_irp_response(&response(&note_qr("DBN"))).unwrap();
    ok(api.record_irn(note.id, &answer, IrnSource::ApiResponse));
    let report = ok(api.einvoice_report(from, to));
    assert_eq!(report.rows[0].section, EInvoiceSection::IrnGenerated);
    assert_eq!(report.rows[0].detail, IRN);
}
