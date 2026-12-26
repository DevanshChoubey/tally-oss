//! Round s112: a supplier's bill the assistant read becomes the purchase a person would have typed.
//!
//! Provenance (`derived`), the same arithmetic throughout: 10,000.00 at 18 per cent is 900.00 CGST
//! and 900.00 SGST when supplier and place of supply share a State (CGST Act s.9), or 1,800.00
//! IGST when they do not (IGST Act s.5, s.7); the bill is 11,800.00. The invoice value is rounded to
//! the rupee with the difference on its own line (CGST Act s.170). No expected value is taken from
//! the engine's output.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s112_fixture;

use ledgerly_api::{
    Accepted, AiActivityKind, BillEdits, BillRead, Command, DraftEdits, ReconState,
};
use ledgerly_core::{CancelToken, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BillRefKind, RegistrationType, TaxLedgerKind};
use s112_fixture::*;
use time::macros::date;

fn local_bill() -> Vec<String> {
    vec![
        "Supplier: Tungabhadra Electricals".to_owned(),
        format!("GSTIN: {}", gstin_of(LOCAL_GSTIN)),
        "Invoice No: TE/118".to_owned(),
        "Date: 17/11/2026".to_owned(),
        "Taxable Value 10,000.00".to_owned(),
        "CGST @ 9% 900.00".to_owned(),
        "SGST @ 9% 900.00".to_owned(),
        "Total Tax 1,800.00".to_owned(),
        "Total 11,800.00".to_owned(),
    ]
}

fn delhi_bill() -> Vec<String> {
    vec![
        "Supplier: Yamuna Lights".to_owned(),
        format!("GSTIN: {}", gstin_of(DELHI_GSTIN)),
        "Invoice No: YL-204".to_owned(),
        "Date: 17/11/2026".to_owned(),
        "Taxable Value 10,000.00".to_owned(),
        "IGST @ 18% 1,800.00".to_owned(),
        "Total 11,800.00".to_owned(),
    ]
}

fn read(
    api: &mut ledgerly_api::Api,
    bill: &[String],
) -> (ledgerly_core::EventSeq, ledgerly_api::VoucherDraft) {
    let lines: Vec<&str> = bill.iter().map(String::as_str).collect();
    read_bill(api, &lines)
}

fn untaxed(supplier: &str, gstin: Option<&str>, number: &str) -> Vec<String> {
    let mut bill = vec![format!("Supplier: {supplier}")];
    bill.extend(gstin.map(|g| format!("GSTIN: {}", gstin_of(g))));
    bill.extend([
        format!("Invoice No: {number}"),
        "Date: 17/11/2026".to_owned(),
        "Taxable Value 10,000.00".to_owned(),
        "Total 10,000.00".to_owned(),
    ]);
    bill
}

// ---- who supplies, and where ------------------------------------------------------------------

#[test]
fn a_local_bill_posts_cgst_and_sgst_with_one_new_ref() {
    // derived: 10,000.00 + 900.00 + 900.00 = 11,800.00. The supplier gives 30 days, counted from
    // the voucher's day as on the purchase form: 17 November + 30 days = 17 December 2026.
    let (_dir, mut api) = books(true);
    let (id, draft) = read(&mut api, &local_bill());
    let edits = given(29, PURCHASES);
    let check = api.check_bill(&draft, &edits).unwrap();
    let bill = check.bill.clone().unwrap();
    assert_eq!(bill.name, "TE/118");
    assert_eq!(bill.amount, Paise::new(1_180_000));
    assert_eq!(bill.due, Some(date!(2026 - 12 - 17)));
    assert!(check.figures.iter().all(|f| !f.differs()), "{check:?}");
    // Shown only: nothing is in the books before Accept.
    assert_eq!(ok(api.books()).vouchers.len(), 0);

    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &edits).unwrap() else {
        panic!("not posted")
    };
    assert_eq!(
        lines_of(&v),
        vec![
            (LOCAL, cr(1_180_000)),
            (PURCHASES, dr(1_000_000)),
            (CGST, dr(90_000)),
            (SGST, dr(90_000)),
        ]
    );
    assert_eq!(v.reference.as_deref(), Some("TE/118"));
    assert_eq!(v.reference_date, Some(date!(2026 - 11 - 17)));
    assert_eq!(v.place_of_supply, Some(state(29)));
    let bills = &v.ledger_lines[0].bills;
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].kind, BillRefKind::New);
    assert_eq!(bills[0].name, "TE/118");
    assert_eq!(bills[0].credit_days, Some(30));
    assert_eq!(bills[0].amount, cr(1_180_000));
    let open = ok(api.open_bills(LOCAL, date!(2026 - 11 - 30)));
    assert_eq!(open.len(), 1);
    // The accept logs what the person gave.
    let logged = api.ai_activity().unwrap();
    let edits_logged = logged.iter().find_map(|e| match &e.activity.kind {
        AiActivityKind::DraftAccepted {
            human_edits_json, ..
        } => human_edits_json.clone(),
        AiActivityKind::DraftStored { .. }
        | AiActivityKind::DraftRejected { .. }
        | AiActivityKind::Answered { .. }
        | AiActivityKind::ReadFailed { .. }
        | AiActivityKind::CloudConsent { .. }
        | AiActivityKind::NotRun { .. } => None,
    });
    assert!(edits_logged.unwrap().contains("place_of_supply"));
}

#[test]
fn a_bill_from_another_state_posts_igst() {
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &delhi_bill());
    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    assert_eq!(
        lines_of(&v),
        vec![
            (DELHI, cr(1_180_000)),
            (PURCHASES, dr(1_000_000)),
            (IGST, dr(180_000)),
        ]
    );
}

#[test]
fn the_place_of_supply_is_asked_and_never_guessed() {
    let (_dir, mut api) = books(true);
    let (_, draft) = read(&mut api, &delhi_bill());
    let edits = DraftEdits {
        place_of_supply: None,
        ..given(29, PURCHASES)
    };
    let check = api.check_bill(&draft, &edits).unwrap();
    assert_eq!(blocked(&check).0, "place_of_supply");
}

#[test]
fn a_place_of_supply_that_makes_the_printed_tax_wrong_blocks_with_both_figures() {
    // derived: a supply from Delhi with its place in Delhi (code 07) is within one State: CGST
    // 900.00 and SGST 900.00, no IGST. The bill prints IGST 1,800.00.
    let (_dir, mut api) = books(true);
    let (_, draft) = read(&mut api, &delhi_bill());
    let check = api.check_bill(&draft, &given(7, PURCHASES)).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "lines.cgst");
    assert!(
        reason.contains("not read") && reason.contains("900"),
        "{reason}"
    );
    let igst = check
        .figures
        .iter()
        .find(|f| f.field == "lines.igst")
        .unwrap();
    assert_eq!(igst.printed, Some(Paise::new(180_000)));
    assert_eq!(igst.engine, Paise::ZERO);
}

#[test]
fn a_composition_suppliers_bill_of_supply_posts_with_no_tax_and_no_credit() {
    // derived: CGST Act s.10(4) (no tax collected) and s.31(3)(c) (a bill of supply): the value is
    // 10,000.00 and nothing goes to a tax ledger.
    let (_dir, mut api) = books(true);
    let (id, _) = read(
        &mut api,
        &untaxed("Kabini Stores", Some(COMPOSITION_GSTIN), "KS/7"),
    );
    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    assert_eq!(
        lines_of(&v),
        vec![(COMPOSITION, cr(1_000_000)), (PURCHASES, dr(1_000_000))]
    );
}

#[test]
fn a_composition_supplier_that_prints_tax_is_blocked_with_both_figures() {
    // derived: s.10(4) again: the engine's CGST is nil and the bill prints 900.00.
    let (_dir, mut api) = books(true);
    let mut bill = local_bill();
    bill[0] = "Supplier: Kabini Stores".to_owned();
    bill[1] = format!("GSTIN: {}", gstin_of(COMPOSITION_GSTIN));
    let (_, draft) = read(&mut api, &bill);
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "lines.cgst");
    assert!(
        reason.contains("900") && reason.contains("computes 0"),
        "{reason}"
    );
}

#[test]
fn an_unregistered_suppliers_bill_posts_with_no_tax() {
    // derived: only a registered person may collect tax (CGST Act s.32(1)); the lamps are in no
    // class notified under s.9(3), so the company owes none either.
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &untaxed("Arkavathi Repairs", None, "31"));
    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    assert_eq!(
        lines_of(&v),
        vec![(UNREGISTERED, cr(1_000_000)), (PURCHASES, dr(1_000_000))]
    );
}

#[test]
fn a_gstin_on_the_bill_of_a_supplier_the_ledger_calls_unregistered_blocks() {
    // derived: a GSTIN is given to a registered person (CGST Act s.25), so the bill and the ledger
    // contradict each other, and posting as unregistered would drop the credit.
    let (_dir, mut api) = books(true);
    let (_, draft) = read(
        &mut api,
        &untaxed("Arkavathi Repairs", Some(DELHI_GSTIN), "31"),
    );
    // The name and the GSTIN match two ledgers, so the person chooses the supplier.
    let edits = also(
        given(29, PURCHASES),
        BillEdits {
            party: Some(UNREGISTERED),
            ..BillEdits::default()
        },
    );
    let check = api.check_bill(&draft, &edits).unwrap();
    assert_eq!(blocked(&check).0, "supplier_gstin");
}

#[test]
fn a_bill_from_an_sez_unit_is_refused_with_its_reason() {
    let (_dir, mut api) = books(true);
    let mut bill = delhi_bill();
    bill[0] = "Supplier: Hemavathi Zone Exports".to_owned();
    bill[1] = format!("GSTIN: {}", gstin_of(SEZ_GSTIN));
    let (_, draft) = read(&mut api, &bill);
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    assert!(unsupported(&check).what.contains("Sez"), "{check:?}");
}

#[test]
fn a_supplier_whose_state_and_gstin_disagree_is_refused() {
    let (_dir, mut api) = books(true);
    ok(api.execute(Command::CreateLedger(supplier(
        DISAGREES,
        "Two States Traders",
        RegistrationType::Regular,
        Some("07WXYZA1234B1Z"),
        27,
        None,
    ))));
    let mut bill = delhi_bill();
    bill[0] = "Supplier: Two States Traders".to_owned();
    bill[1] = format!("GSTIN: {}", gstin_of("07WXYZA1234B1Z"));
    let (_, draft) = read(&mut api, &bill);
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    assert!(unsupported(&check).reason.contains("differ"), "{check:?}");
}

// ---- reverse charge ----------------------------------------------------------------------------

#[test]
fn a_bill_without_tax_for_a_notified_supply_says_so_and_does_not_post() {
    // derived: goods transport by road (SAC 996791) to a registered person is notified under CGST
    // Act s.9(3) (Notification 13/2017-CT(R) sl.1) unless the transporter charges the tax. This
    // bill charges none, so the company owes it. With the mark and the date of supply the bill
    // posts at its own value, 10,000.00, and no tax ledger is touched.
    let (_dir, mut api) = books(true);
    let mut bill = untaxed("Tungabhadra Electricals", Some(LOCAL_GSTIN), "LR/9");
    bill[4] = "Taxable Value 10,000.00".to_owned();
    let (id, draft) = read(&mut api, &bill);
    let silent = given(29, FREIGHT);
    let check = api.check_bill(&draft, &silent).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "reverse_charge");
    assert!(reason.contains("reverse charge"), "{reason}");

    let marked = also(
        silent.clone(),
        BillEdits {
            reverse_charge: Some(true),
            ..BillEdits::default()
        },
    );
    let check = api.check_bill(&draft, &marked).unwrap();
    assert_eq!(blocked(&check).0, "supply_date");

    let dated = also(
        silent.clone(),
        BillEdits {
            reverse_charge: Some(true),
            supply_date: Some(date!(2026 - 11 - 17)),
            ..BillEdits::default()
        },
    );
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &dated).unwrap() else {
        panic!("not posted")
    };
    assert!(v.reverse_charge);
    assert_eq!(
        lines_of(&v),
        vec![(LOCAL, cr(1_000_000)), (FREIGHT, dr(1_000_000))]
    );
}

#[test]
fn a_bill_without_tax_that_is_not_reverse_charge_differs_from_the_engine() {
    // derived: the person says reverse charge does not apply, so the registered transporter owed
    // 5 per cent: 250.00 CGST (2.5%) and as much SGST. The bill prints none.
    let (_dir, mut api) = books(true);
    let (_, draft) = read(
        &mut api,
        &untaxed("Tungabhadra Electricals", Some(LOCAL_GSTIN), "LR/9"),
    );
    let edits = also(
        given(29, FREIGHT),
        BillEdits {
            reverse_charge: Some(false),
            ..BillEdits::default()
        },
    );
    let check = api.check_bill(&draft, &edits).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "lines.cgst");
    assert!(reason.contains("250"), "{reason}");
}

// ---- the company's side --------------------------------------------------------------------------

#[test]
fn a_company_with_several_gstins_is_asked_which_one_the_bill_is_made_out_to() {
    let mut company = company(true);
    company.registrations.push(registration(COMPANY_MH, 27));
    let (_dir, mut api) = books_of(&company);
    let (id, draft) = read(&mut api, &local_bill());
    let open = given(29, PURCHASES);
    let check = api.check_bill(&draft, &open).unwrap();
    assert_eq!(blocked(&check).0, "registration");
    let answered = also(
        open,
        BillEdits {
            registration: Some(gstin_of(COMPANY)),
            ..BillEdits::default()
        },
    );
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &answered).unwrap() else {
        panic!("not posted")
    };
    assert_eq!(v.rare.gst_registration, Some(gstin_of(COMPANY)));
}

#[test]
fn a_bill_dated_before_the_books_is_entered_on_a_day_in_them_and_keeps_its_date() {
    // derived: the books begin on 1 April 2026 and the bill is of 28 March 2026.
    let (_dir, mut api) = books(true);
    let mut bill = local_bill();
    bill[3] = "Date: 28/03/2026".to_owned();
    let (id, draft) = read(&mut api, &bill);
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "date");
    assert!(reason.contains("2026-04-01"), "{reason}");
    let later = DraftEdits {
        date: Some(date!(2026 - 04 - 02)),
        ..given(29, PURCHASES)
    };
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &later).unwrap() else {
        panic!("not posted")
    };
    assert_eq!(v.date, date!(2026 - 04 - 02));
    assert_eq!(v.reference_date, Some(date!(2026 - 03 - 28)));
}

#[test]
fn a_bill_dated_in_a_locked_period_is_blocked_on_its_date() {
    let (_dir, mut api) = books(true);
    ok(api.execute(Command::LockPeriod(date!(2026 - 11 - 17))));
    let (_, draft) = read(&mut api, &local_bill());
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "date");
    assert!(reason.contains("locked"), "{reason}");
}

// ---- the printed figures -------------------------------------------------------------------------

#[test]
fn a_printed_total_or_tax_that_differs_blocks_with_both_figures() {
    // derived: the engine's bill is 11,800.00 and its tax 1,800.00.
    // The reader marks figures that cannot agree with one another, so the person confirms them
    // first; confirmed as printed, they are still not the engine's.
    let looked_at = |draft: &ledgerly_api::VoucherDraft| DraftEdits {
        confirmed: ledgerly_api::needs_review(draft),
        ..given(29, PURCHASES)
    };
    let (_dir, mut api) = books(true);
    let mut bill = local_bill();
    bill[8] = "Total 11,900.00".to_owned();
    let (_, draft) = read(&mut api, &bill);
    assert_ne!(ledgerly_api::needs_review(&draft), []);
    let check = api.check_bill(&draft, &looked_at(&draft)).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "document_total");
    assert!(
        reason.contains("11,900.00") && reason.contains("11,800.00"),
        "{reason}"
    );

    let mut bill = local_bill();
    bill[7] = "Total Tax 1,900.00".to_owned();
    let (_, draft) = read(&mut api, &bill);
    assert_ne!(ledgerly_api::needs_review(&draft), []);
    let check = api.check_bill(&draft, &looked_at(&draft)).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "document_tax");
    assert!(
        reason.contains("1,900.00") && reason.contains("1,800.00"),
        "{reason}"
    );
}

#[test]
fn a_bill_whose_total_was_not_read_is_not_posted_unchecked() {
    let (_dir, mut api) = books(true);
    let mut bill = local_bill();
    bill.truncate(8);
    let (_, draft) = read(&mut api, &bill);
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    assert_eq!(blocked(&check).0, "document_total");
}

#[test]
fn a_rounded_bill_posts_its_round_off_on_its_own_line() {
    // derived: 1,234.50 x 9% = 111.105, which is 111.11 to the paisa, half up, for each head;
    // 1,234.50 + 111.11 + 111.11 = 1,456.72, rounded to 1,457.00, a round-off of 0.28.
    let (_dir, mut api) = books(true);
    let bill = [
        "Supplier: Tungabhadra Electricals",
        "Invoice No: TE/119",
        "Date: 17/11/2026",
        "Taxable Value 1,234.50",
        "CGST @ 9% 111.11",
        "SGST @ 9% 111.11",
        "Total 1,457.00",
    ];
    let (id, _) = read_bill(&mut api, &bill);
    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    assert_eq!(
        lines_of(&v),
        vec![
            (LOCAL, cr(145_700)),
            (PURCHASES, dr(123_450)),
            (CGST, dr(11_111)),
            (SGST, dr(11_111)),
            (ROUND_OFF, dr(28)),
        ]
    );
}

#[test]
fn several_tax_ledgers_of_a_head_are_asked_about_unless_the_reader_matched_one() {
    let (_dir, mut api) = books(true);
    let second = LedgerId(40);
    ok(api.execute(Command::CreateLedger(tax(
        second,
        "Input CGST",
        TaxLedgerKind::Cgst,
    ))));
    let (_, draft) = read(&mut api, &local_bill());
    let open = given(29, PURCHASES);
    let check = api.check_bill(&draft, &open).unwrap();
    assert_eq!(blocked(&check).0, "tax_ledgers");
    assert_eq!(check.tax_questions.len(), 1);
    let picks = BillEdits::default()
        .tax_ledgers
        .answering(&check.tax_questions[0], Some(second));
    let answered = also(
        open,
        BillEdits {
            tax_ledgers: picks,
            ..BillEdits::default()
        },
    );
    let check = api.check_bill(&draft, &answered).unwrap();
    let lines = lines_of(voucher_of(&check.outcome));
    assert!(lines.contains(&(second, dr(90_000))), "{lines:?}");
}

// ---- found by the GSTR-2B match --------------------------------------------------------------------

#[test]
fn an_accepted_bill_is_found_by_the_2b_match() {
    // derived: the file holds the supplier's own TE/118 of 17 November with the same 10,000.00,
    // 900.00 and 900.00, so number, supplier and tax agree and the pair is exact.
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &local_bill());
    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    let json = format!(
        r#"{{"data":{{"gstin":"{company}","rtnprd":"112026","version":"1.0","gendt":"14-12-2026",
"chksum":"x","docdata":{{"b2b":[{{"ctin":"{ctin}","trdnm":"Tungabhadra Electricals","supprd":"112026",
"inv":[{{"inum":"TE/118","typ":"R","dt":"17-11-2026","val":11800,"pos":"29","rev":"N",
"itcavl":"Y","items":[{{"num":1,"rt":18,"txval":10000,"igst":0,"cgst":900,"sgst":900,"cess":0}}]}}]}}]}}}}}}"#,
        company = gstin_of(COMPANY),
        ctin = gstin_of(LOCAL_GSTIN),
    );
    let november = Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let company = gstin_of(COMPANY);
    ok(api.import_gstr2b(&company, november, "2b.json", &json));
    let rec = ok(api.gstr2b_reconciliation(&company, november));
    assert_eq!(rec.rows.len(), 1);
    assert_eq!(rec.rows[0].voucher, Some(v.id));
    assert_eq!(rec.rows[0].state, ReconState::Matched);
}

// ---- the same bill twice -----------------------------------------------------------------------------

#[test]
fn the_same_invoice_number_from_the_same_supplier_blocks_until_it_is_said_to_be_another() {
    // The second copy prints the number as "TE-118": the same letters and digits.
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &local_bill());
    let edits = given(29, PURCHASES);
    let Outcome::Value(Accepted::Posted(first)) = api.accept_ai_draft(id, &edits).unwrap() else {
        panic!("not posted")
    };
    let mut copy = local_bill();
    copy[2] = "Invoice No: TE-118".to_owned();
    let (again, draft) = read(&mut api, &copy);
    let check = api.check_bill(&draft, &edits).unwrap();
    let (field, reason) = blocked(&check);
    assert_eq!(field, "duplicate");
    let number = first.number.as_deref().unwrap();
    assert!(reason.contains(number), "{reason}");
    assert_eq!(check.same_bill[0].voucher, first.id);
    assert!(matches!(
        api.accept_ai_draft(again, &edits).unwrap(),
        Outcome::Value(Accepted::Blocked { .. })
    ));
    assert_eq!(ok(api.books()).vouchers.len(), 1);

    let another = also(
        edits,
        BillEdits {
            other_bills: vec![first.id],
            ..BillEdits::default()
        },
    );
    assert!(matches!(
        api.accept_ai_draft(again, &another).unwrap(),
        Outcome::Value(Accepted::Posted(_))
    ));
}

#[test]
fn another_ledger_with_the_same_gstin_is_the_same_supplier() {
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &local_bill());
    let edits = given(29, PURCHASES);
    assert!(matches!(
        api.accept_ai_draft(id, &edits).unwrap(),
        Outcome::Value(Accepted::Posted(_))
    ));
    ok(api.execute(Command::CreateLedger(supplier(
        LOCAL_AGAIN,
        "Tungabhadra Electricals (Hubli)",
        RegistrationType::Regular,
        Some(LOCAL_GSTIN),
        29,
        None,
    ))));
    let (_, draft) = read(&mut api, &local_bill()[1..]);
    let other_ledger = also(
        edits,
        BillEdits {
            party: Some(LOCAL_AGAIN),
            ..BillEdits::default()
        },
    );
    let check = api.check_bill(&draft, &other_ledger).unwrap();
    assert_eq!(blocked(&check).0, "duplicate", "{check:?}");
}

#[test]
fn the_same_number_in_another_financial_year_is_another_bill() {
    // derived: 28 March 2026 is in the year 2025-26 and 17 November 2026 in 2026-27.
    let (_dir, mut api) = books(true);
    let mut old = local_bill();
    old[3] = "Date: 28/03/2026".to_owned();
    let (id, _) = read(&mut api, &old);
    let edits = DraftEdits {
        date: Some(date!(2026 - 04 - 02)),
        ..given(29, PURCHASES)
    };
    assert!(matches!(
        api.accept_ai_draft(id, &edits).unwrap(),
        Outcome::Value(Accepted::Posted(_))
    ));
    let (_, draft) = read(&mut api, &local_bill());
    let check = api.check_bill(&draft, &given(29, PURCHASES)).unwrap();
    assert!(check.same_bill.is_empty(), "{check:?}");
}

#[test]
fn the_same_file_read_again_says_where_its_draft_or_voucher_is() {
    // The file is known by its SHA-256, whatever its name.
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &local_bill());
    let lines = local_bill();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (bytes, _) = image_of(&lines);
    let cancel = CancelToken::new();
    let again = api.read_bill_photo(&bytes, "copy.png", &cancel).unwrap();
    let BillRead::ReadBefore(earlier) = again else {
        panic!("{again:?}")
    };
    assert_eq!(earlier.draft, id);
    assert_eq!(earlier.label, "bill.png");
    assert_eq!(earlier.voucher, None);
    assert_eq!(api.ai_activity().unwrap().len(), 1, "nothing ran");

    let Outcome::Value(Accepted::Posted(v)) =
        api.accept_ai_draft(id, &given(29, PURCHASES)).unwrap()
    else {
        panic!("not posted")
    };
    let again = api.read_bill_photo(&bytes, "copy.png", &cancel).unwrap();
    let BillRead::ReadBefore(earlier) = again else {
        panic!("{again:?}")
    };
    assert_eq!(earlier.voucher.unwrap().voucher, v.id);
    // The person may still read it again.
    let second = api.read_bill_again(&bytes, "copy.png", &cancel).unwrap();
    assert!(matches!(second, BillRead::Drafted { .. }), "{second:?}");
}

#[test]
fn a_file_whose_draft_was_rejected_is_read_again_without_a_question() {
    let (_dir, mut api) = books(true);
    let (id, _) = read(&mut api, &local_bill());
    api.reject_ai_draft(id, None).unwrap();
    // `read` fails the test on anything but a new draft.
    let (second, _) = read(&mut api, &local_bill());
    assert_ne!(id, second);
}

// ---- a company without GST ------------------------------------------------------------------------------

#[test]
fn a_company_without_gst_gets_the_bill_reference_and_the_duplicate_check_too() {
    // derived: no tax, so the bill is its lines: 10,000.00. 17 November + 30 days = 17 December.
    let (_dir, mut api) = books(false);
    let bill = untaxed("Tungabhadra Electricals", None, "TE/120");
    let (id, draft) = read(&mut api, &bill);
    let edits = DraftEdits {
        line_ledgers: vec![(0, PURCHASES)],
        ..DraftEdits::default()
    };
    let check = api.check_bill(&draft, &edits).unwrap();
    let proposed = check.bill.unwrap();
    assert_eq!(proposed.name, "TE/120");
    assert_eq!(proposed.amount, Paise::new(1_000_000));
    assert_eq!(proposed.due, Some(date!(2026 - 12 - 17)));
    let Outcome::Value(Accepted::Posted(v)) = api.accept_ai_draft(id, &edits).unwrap() else {
        panic!("not posted")
    };
    assert_eq!(v.id, VoucherId(1));
    assert_eq!(v.reference_date, Some(date!(2026 - 11 - 17)));
    let mut copy = bill;
    copy.push("Thank you".to_owned());
    let (_, draft) = read(&mut api, &copy);
    let check = api.check_bill(&draft, &edits).unwrap();
    assert_eq!(blocked(&check).0, "duplicate");
}

// ---- a charge the draft has no place for --------------------------------------------------------

/// derived: the lamps are 10,000.00 and the tax on them 900.00 + 900.00, so the engine makes
/// 11,800.00. The bill adds freight of 500.00 and prints 12,300.00.
#[test]
fn a_bill_with_freight_of_its_own_is_never_accepted_without_it() {
    let (_dir, mut api) = books(true);
    let (id, draft) = read_bill(
        &mut api,
        &[
            "Supplier: Tungabhadra Electricals",
            "Invoice No: TE/150",
            "Date: 17/11/2026",
            "Taxable Value 10,000.00",
            "Freight Charges 500.00",
            "CGST @ 9% 900.00",
            "SGST @ 9% 900.00",
            "Total 12,300.00",
        ],
    );
    let edits = DraftEdits {
        confirmed: ledgerly_api::needs_review(&draft),
        ..given(29, PURCHASES)
    };
    let check = api.check_bill(&draft, &edits).unwrap();
    let (_, reason) = blocked(&check);
    assert!(
        reason.contains("12,300.00") && reason.contains("11,800.00"),
        "{reason}"
    );
    let _ = api.accept_ai_draft(id, &edits).unwrap();
    assert_eq!(ok(api.books()).vouchers.len(), 0);
}

/// The company's clock says 21 November 2026. A date with a two-digit year is read by it and waits
/// for the person, and so does a date after that day.
#[test]
fn the_companys_clock_reads_a_short_year_and_doubts_a_day_to_come() {
    use ledgerly_api::{DraftField, needs_review};
    for (printed, day) in [
        ("17/11/26", date!(2026 - 11 - 17)),
        ("25/11/2026", date!(2026 - 11 - 25)),
    ] {
        let (_dir, mut api) = books(true);
        let mut bill = local_bill();
        let at = bill.iter().position(|l| l.starts_with("Date")).unwrap();
        bill[at] = format!("Date: {printed}");
        let (_, draft) = read(&mut api, &bill);
        assert_eq!(draft.date.as_ref().unwrap().value, day);
        assert!(
            needs_review(&draft).contains(&DraftField::Date),
            "{printed}"
        );
    }
}
