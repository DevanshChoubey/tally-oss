//! Round s112: a bill with item rows becomes an item invoice.
//!
//! Provenance (`derived`): 100 lamps at 60.00 are 6,000.00; 40.00 metres of cable at 125.00 less
//! 20 per cent are 5,000.00 - 1,000.00 = 4,000.00; together 10,000.00, with CGST 900.00 and SGST
//! 900.00 at 18 per cent within one State (CGST Act s.9), 11,800.00 in all.
//!
//! The reader does not return item rows yet, so the rows are added to a draft it read, as a stored
//! draft would hold them.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s112_fixture;

use ledgerly_api::{
    Accepted, AiFeature, Api, BillEdits, Command, DraftDiscount, DraftEdits, DraftItem, NewAiDraft,
    Proposal, SourceRef, Transcribed, VoucherDraft,
};
use ledgerly_core::{Decimal, EventSeq, LedgerId, Outcome, Paise, Qty, Rate};
use ledgerly_model::{Godown, VoucherMode};
use s112_fixture::*;

fn t<T>(value: T) -> Transcribed<T> {
    Transcribed {
        value,
        source: SourceRef::Typed { start: 0, end: 0 },
        confidence_permille: 940,
    }
}

fn row(name: &str, qty: (i64, u32), unit: &str, rate: i64, amount: i64) -> DraftItem {
    DraftItem {
        name: t(name.to_owned()),
        qty: Some(t(Qty(Decimal::new(qty.0, qty.1)))),
        rate: Some(t(Rate(Decimal::from(rate)))),
        amount: Some(t(Paise::new(amount))),
        hsn: None,
        unit: Some(t(unit.to_owned())),
        gst_rate: Some(t(Rate(Decimal::from(18)))),
        discount: None,
        stock_item: None,
    }
}

fn lamps() -> DraftItem {
    DraftItem {
        stock_item: Some(LAMP),
        ..row("LED Lamp 9W", (100, 0), "PCS", 60, 600_000)
    }
}

fn cable() -> DraftItem {
    DraftItem {
        stock_item: Some(CABLE),
        discount: Some(t(DraftDiscount::Percent(Rate(Decimal::from(20))))),
        ..row("Copper Cable", (4_000, 2), "mtr.", 125, 400_000)
    }
}

/// The local bill with `items` in it, stored as a draft.
fn drafted(api: &mut Api, items: Vec<DraftItem>) -> (EventSeq, VoucherDraft) {
    let gstin = format!("GSTIN: {}", gstin_of(LOCAL_GSTIN));
    let (first, read) = read_bill(
        api,
        &[
            "Supplier: Tungabhadra Electricals",
            &gstin,
            "Invoice No: TE/130",
            "Date: 17/11/2026",
            "Taxable Value 10,000.00",
            "CGST @ 9% 900.00",
            "SGST @ 9% 900.00",
            "Total 11,800.00",
        ],
    );
    api.reject_ai_draft(first, None).unwrap();
    let seen = u32::try_from(items.len()).unwrap();
    let draft = VoucherDraft {
        items,
        item_rows_seen: Some(seen),
        ..read
    };
    (store(api, &draft), draft)
}

fn store(api: &mut Api, draft: &VoucherDraft) -> EventSeq {
    api.record_ai_draft(NewAiDraft {
        feature: AiFeature::BillReading,
        provider: "Test provider".to_owned(),
        model_version: "1".to_owned(),
        prompt_template_version: "ocr/1".to_owned(),
        input_label: "bill.png".to_owned(),
        input_hash: "00".to_owned(),
        proposal: Proposal::VoucherDraft(Box::new(draft.clone())),
        confidence_permille: 940,
    })
    .unwrap()
}

fn by_items(bill: BillEdits) -> DraftEdits {
    DraftEdits {
        place_of_supply: Some(state(29)),
        bill: BillEdits {
            account: Some(PURCHASES),
            ..bill
        },
        ..DraftEdits::default()
    }
}

#[test]
fn item_rows_post_an_item_invoice_with_stock_and_tax() {
    let (_dir, mut api) = books(true);
    let (id, _) = drafted(&mut api, vec![lamps(), cable()]);
    let Outcome::Value(Accepted::Posted(v)) = api
        .accept_ai_draft(id, &by_items(BillEdits::default()))
        .unwrap()
    else {
        panic!("not posted")
    };
    assert_eq!(v.mode, VoucherMode::ItemInvoice);
    assert_eq!(
        lines_of(&v),
        vec![
            (LOCAL, cr(1_180_000)),
            (PURCHASES, dr(1_000_000)),
            (CGST, dr(90_000)),
            (SGST, dr(90_000)),
        ]
    );
    let stock: Vec<_> = v
        .inventory_lines
        .iter()
        .map(|l| (l.item, l.qty.0, l.unit, l.amount, l.discount_percent))
        .collect();
    assert_eq!(
        stock,
        vec![
            (LAMP, Decimal::from(100), PCS, Paise::new(600_000), None),
            (
                CABLE,
                Decimal::from(40),
                MTR,
                Paise::new(400_000),
                Some(Rate(Decimal::from(20)))
            ),
        ]
    );
    assert_eq!(ok(api.books()).stock_moves.len(), 2);
}

#[test]
fn a_row_that_matched_no_item_is_chosen_and_no_row_is_dropped() {
    let (_dir, mut api) = books(true);
    let unknown = DraftItem {
        stock_item: None,
        ..cable()
    };
    let (_, draft) = drafted(&mut api, vec![lamps(), unknown]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "items[1].item");
    assert!(reason.contains("Copper Cable"), "{reason}");
    let chosen = BillEdits {
        items: vec![(1, CABLE)],
        ..BillEdits::default()
    };
    let check = api.check_bill(&draft, &by_items(chosen)).unwrap();
    assert_eq!(voucher_of(&check.outcome).inventory_lines.len(), 2);

    // A row the reader saw and could not read is said, not left out.
    let short = VoucherDraft {
        item_rows_seen: Some(3),
        ..drafted(&mut api, vec![lamps(), cable()]).1
    };
    let check = api
        .check_bill(&short, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "items");
    assert!(reason.contains('3') && reason.contains('2'), "{reason}");
}

#[test]
fn the_purchase_ledger_of_the_items_is_asked_for() {
    let (_dir, mut api) = books(true);
    let (_, draft) = drafted(&mut api, vec![lamps(), cable()]);
    let edits = DraftEdits {
        place_of_supply: Some(state(29)),
        ..DraftEdits::default()
    };
    let check = api.check_bill(&draft, &edits).unwrap();
    assert_eq!(blocked(&check).0, "account");
}

#[test]
fn a_quantity_in_another_unit_is_refused_and_one_with_no_unit_is_asked_about() {
    let (_dir, mut api) = books(true);
    let boxes = DraftItem {
        unit: Some(t("Box".to_owned())),
        ..lamps()
    };
    let (_, draft) = drafted(&mut api, vec![boxes, cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "items[0].unit");
    assert!(reason.contains("Box") && reason.contains("pcs"), "{reason}");
    // Saying "the unit was checked" does not turn boxes into pieces.
    let checked = BillEdits {
        units_checked: vec![0],
        ..BillEdits::default()
    };
    let check = api.check_bill(&draft, &by_items(checked.clone())).unwrap();
    assert_eq!(blocked(&check).0, "items[0].unit");

    let bare = DraftItem {
        unit: None,
        ..lamps()
    };
    let (_, draft) = drafted(&mut api, vec![bare, cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    assert_eq!(blocked(&check).0, "items[0].unit");
    let check = api.check_bill(&draft, &by_items(checked)).unwrap();
    voucher_of(&check.outcome);
}

#[test]
fn a_row_whose_amount_is_not_its_quantity_by_rate_blocks_with_both() {
    // derived: 100 x 60.00 = 6,000.00; the row prints 6,100.00.
    let (_dir, mut api) = books(true);
    let wrong = DraftItem {
        amount: Some(t(Paise::new(610_000))),
        ..lamps()
    };
    let (_, draft) = drafted(&mut api, vec![wrong, cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "items[0].amount");
    assert!(
        reason.contains("6,100.00") && reason.contains("6,000.00"),
        "{reason}"
    );
}

#[test]
fn a_discount_in_rupees_is_taken_off_and_not_turned_into_a_percentage() {
    // derived: 40.00 x 125.00 = 5,000.00 less 1,000.00 = 4,000.00, the amount printed.
    let (_dir, mut api) = books(true);
    let less = DraftItem {
        discount: Some(t(DraftDiscount::Amount(Paise::new(100_000)))),
        ..cable()
    };
    let (_, draft) = drafted(&mut api, vec![lamps(), less]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let line = &voucher_of(&check.outcome).inventory_lines[1];
    assert_eq!(line.amount, Paise::new(400_000));
    assert_eq!(line.discount_percent, None);
}

#[test]
fn a_printed_rate_that_is_not_the_items_blocks_and_a_printed_hsn_is_only_noted() {
    let (_dir, mut api) = books(true);
    let twelve = DraftItem {
        gst_rate: Some(t(Rate(Decimal::from(12)))),
        ..lamps()
    };
    let (_, draft) = drafted(&mut api, vec![twelve, cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "items[0].gst_rate");
    assert!(reason.contains("12%") && reason.contains("18%"), "{reason}");

    let codes = |hsn: &str| DraftItem {
        hsn: Some(t(hsn.to_owned())),
        ..lamps()
    };
    // The first four digits of the item's 940511 agree with it; 8539 is another heading.
    let (_, draft) = drafted(&mut api, vec![codes("9405"), cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    assert!(check.notes.is_empty(), "{:?}", check.notes);
    let (_, draft) = drafted(&mut api, vec![codes("8539"), cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    voucher_of(&check.outcome);
    assert_eq!(check.notes.len(), 1);
    assert!(check.notes[0].contains("8539") && check.notes[0].contains("940511"));
}

#[test]
fn items_that_do_not_add_up_to_the_printed_taxable_value_block() {
    // derived: the lamps alone are 6,000.00 and the bill prints 10,000.00.
    let (_dir, mut api) = books(true);
    let (_, draft) = drafted(&mut api, vec![lamps()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "taxable_value");
    assert!(
        reason.contains("10,000.00") && reason.contains("6,000.00"),
        "{reason}"
    );
}

#[test]
fn several_godowns_send_the_bill_to_the_purchase_form() {
    let (_dir, mut api) = books(true);
    ok(api.execute(Command::CreateGodown(Godown {
        id: ledgerly_core::GodownId(9),
        name: "Hosur Road".to_owned(),
        parent: None,
        tally: None,
        gst_place: None,
    })));
    let (_, draft) = drafted(&mut api, vec![lamps(), cable()]);
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "items[0].godown");
    assert!(reason.contains("purchase form"), "{reason}");
}

#[test]
fn the_person_may_enter_the_value_on_a_ledger_and_keep_the_rows_out_of_stock() {
    let (_dir, mut api) = books(true);
    let (id, _) = drafted(&mut api, vec![lamps(), cable()]);
    let edits = DraftEdits {
        place_of_supply: Some(state(29)),
        line_ledgers: vec![(0, PURCHASES)],
        bill: BillEdits {
            by_ledger: true,
            ..BillEdits::default()
        },
        ..DraftEdits::default()
    };
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &edits).unwrap() else {
        panic!("not posted")
    };
    assert_eq!(v.mode, VoucherMode::AccountingInvoice);
    assert_eq!(v.inventory_lines.len(), 0);
    assert_eq!(ok(api.books()).stock_moves.len(), 0);
}

#[test]
fn a_company_without_gst_takes_the_items_with_no_tax() {
    // derived: no tax, so the bill is 6,000.00 + 4,000.00 = 10,000.00.
    let (_dir, mut api) = books(false);
    let (first, read) = read_bill(
        &mut api,
        &[
            "Supplier: Tungabhadra Electricals",
            "Invoice No: TE/131",
            "Date: 17/11/2026",
            "Taxable Value 10,000.00",
            "Total 10,000.00",
        ],
    );
    api.reject_ai_draft(first, None).unwrap();
    let plain = |row: DraftItem| DraftItem {
        gst_rate: None,
        ..row
    };
    let draft = VoucherDraft {
        items: vec![plain(lamps()), plain(cable())],
        item_rows_seen: Some(2),
        ..read
    };
    let id = store(&mut api, &draft);
    let edits = DraftEdits {
        place_of_supply: None,
        ..by_items(BillEdits::default())
    };
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &edits).unwrap() else {
        panic!("not posted")
    };
    assert_eq!(
        lines_of(&v),
        vec![(LOCAL, cr(1_000_000)), (PURCHASES, dr(1_000_000))]
    );
    assert_eq!(v.inventory_lines.len(), 2);
}

// ---- the place of supply and the round-off as printed ------------------------------------------

#[test]
fn a_printed_place_of_supply_counts_once_it_is_confirmed() {
    use ledgerly_api::DraftField;
    let (_dir, mut api) = books(true);
    let draft = VoucherDraft {
        place_of_supply: Some(t("Karnataka (29)".to_owned())),
        ..drafted(&mut api, vec![lamps(), cable()]).1
    };
    let silent = DraftEdits {
        place_of_supply: None,
        ..by_items(BillEdits::default())
    };
    let check = api.check_bill(&draft, &silent).unwrap();
    assert_eq!(blocked(&check).0, "place_of_supply");
    let confirmed = DraftEdits {
        confirmed: vec![DraftField::PlaceOfSupply],
        ..silent
    };
    let check = api.check_bill(&draft, &confirmed).unwrap();
    assert_eq!(voucher_of(&check.outcome).place_of_supply, Some(state(29)));
    // A code and a name of two States name none.
    let two = VoucherDraft {
        place_of_supply: Some(t("Karnataka (27)".to_owned())),
        ..draft
    };
    let check = api.check_bill(&two, &confirmed).unwrap();
    assert_eq!(blocked(&check).0, "place_of_supply");
}

#[test]
fn a_printed_round_off_has_to_be_the_engines() {
    // derived: 11,800.00 is whole rupees, so its round-off is nil; the bill prints 0.40.
    let (_dir, mut api) = books(true);
    let draft = VoucherDraft {
        round_off: Some(t(Paise::new(40))),
        ..drafted(&mut api, vec![lamps(), cable()]).1
    };
    let check = api
        .check_bill(&draft, &by_items(BillEdits::default()))
        .unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "round_off");
    assert!(reason.contains("0.4"), "{reason}");
}

// ---- tax at source -------------------------------------------------------------------------------

/// Turns TDS on: the supplier is a firm, Purchases is for contract work, and `payable` is the ledger
/// the tax is owed on.
fn deduct_for_contractors(api: &mut Api, payable: LedgerId) {
    use ledgerly_api::tds::TaxKind;
    use ledgerly_api::tds::masters::{
        DeductorDetails, DeductorIncomeTax, GovernmentDetails, TdsLedgerRole,
    };
    use ledgerly_api::tds::rules::{
        DeducteeType, DeductorOffice, DeductorStatus, NonResidentAnswers, PayeeAge, TdsNature,
    };
    use ledgerly_core::Pan;
    use ledgerly_model::TaxLedgerKind;
    use std::collections::BTreeMap;
    ok(api.execute(Command::CreateLedger(tax(
        payable,
        "TDS Payable",
        TaxLedgerKind::Tds,
    ))));
    let mut local = ok(api.books()).masters.ledgers[&LOCAL].clone();
    local.party.as_mut().unwrap().pan = Some(Pan::parse("LMNOP9012Q").unwrap());
    ok(api.execute(Command::AlterLedger(local)));
    let details = DeductorDetails {
        tan: "BLRF12345C".to_owned(),
        status: DeductorStatus::NotIndividualHuf,
        office: DeductorOffice::Other,
        responsible_name: "Fictional Person".to_owned(),
        responsible_designation: "Director".to_owned(),
        buyer_years: BTreeMap::new(),
        bank: false,
        government_challan: None,
        government: GovernmentDetails::default(),
        seller_years: BTreeMap::new(),
        statement: Box::default(),
        income_tax: DeductorIncomeTax::default(),
    };
    ok(api.set_deductor_details(TaxKind::Tds, Some(&details)));
    for (ledger, role) in [
        (
            LOCAL,
            TdsLedgerRole::Deductee {
                deductee: DeducteeType::Firm,
                certificates: Vec::new(),
                age: PayeeAge::NotRecorded,
                non_filer_years: BTreeMap::new(),
                non_resident: NonResidentAnswers::default(),
            },
        ),
        (
            PURCHASES,
            TdsLedgerRole::Expense {
                nature: TdsNature::Contractor,
            },
        ),
        (payable, TdsLedgerRole::Duty { nature: None }),
    ] {
        ok(api.set_tds_ledger_role(ledger, Some(&role)));
    }
}

#[test]
fn tax_is_deducted_at_source_as_on_a_typed_purchase() {
    // derived: work contracted to a firm is above 30,000.00 on one bill, so 2 per cent is deducted
    // (Income-tax Act 2025 s.393(1), table row on contractors; 1961 Act s.194C). It is worked on the
    // value without the GST shown apart (CBDT Circular 23/2017): 1,000 lamps at 60.00 = 60,000.00,
    // so 1,200.00. GST is 5,400.00 + 5,400.00 and the bill 70,800.00; the supplier is owed
    // 70,800.00 - 1,200.00 = 69,600.00, which is what the bill reference is for.
    let payable = LedgerId(50);
    let (_dir, mut api) = books(true);
    deduct_for_contractors(&mut api, payable);
    let (first, read) = read_bill(
        &mut api,
        &[
            "Supplier: Tungabhadra Electricals",
            "Invoice No: TE/140",
            "Date: 17/11/2026",
            "Taxable Value 60,000.00",
            "CGST @ 9% 5,400.00",
            "SGST @ 9% 5,400.00",
            "Total 70,800.00",
        ],
    );
    api.reject_ai_draft(first, None).unwrap();
    let draft = VoucherDraft {
        items: vec![DraftItem {
            stock_item: Some(LAMP),
            ..row("LED Lamp 9W", (1_000, 0), "PCS", 60, 6_000_000)
        }],
        ..read
    };
    let id = store(&mut api, &draft);
    let edits = by_items(BillEdits::default());
    let check = api.check_bill(&draft, &edits).unwrap();
    assert_eq!(
        check.tax_at_source,
        vec![("TDS Payable".to_owned(), Paise::new(120_000))]
    );
    assert_eq!(check.bill.unwrap().amount, Paise::new(6_960_000));
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &edits).unwrap() else {
        panic!("not posted")
    };
    let lines = lines_of(&v);
    assert!(lines.contains(&(LOCAL, cr(6_960_000))), "{lines:?}");
    assert!(lines.contains(&(payable, cr(120_000))), "{lines:?}");
}
