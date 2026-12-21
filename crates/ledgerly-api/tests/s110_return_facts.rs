//! Round s110: the day the annual return was furnished and whether the company pays tax as an
//! e-commerce operator are recorded per GSTIN as audited settings, and the returns read them.
//!
//! Provenance: derived by hand beside each case. CGST Act s.16(4): credit is taken by 30 November
//! after the invoice's financial year or the furnishing of its annual return, whichever is earlier
//! (<https://cbic-gst.gov.in/pdf/circular-237-31-2024-GST.pdf>, read 2026-12-21); credit past that
//! is in GSTR-3B 4(D)(2) (Circular 170/02/2022-GST para 4.3 F). GSTR-9 row 4G1 is "[E-commerce
//! operator to report]" (notification 12/2024-Central Tax para 39, read 2026-12-21). Tax is 18
//! percent within Karnataka, 9 percent a head.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ledgerly_api::{Api, Command, GstFiling, RegistrationCancellation};
use ledgerly_core::{Clock, Date, EventSeq, FinancialYear, Outcome, Paise, Period};
use ledgerly_gst::gstr3b::{Gstr3bTaxAmounts, ItcTable4};
use ledgerly_gst::gstr9::{Gstr9Amounts, Table4Row};
use ledgerly_model::{
    BaseVoucherKind, ReservedGroup, TaxLedgerKind, Unit, UnitKind, Voucher, VoucherMode,
};
use ledgerly_store::{Event, SqliteStore, Store};
use s23_fixture::{
    CGST, COMPANY, PURCHASE, SGST, SUPPLIER, SUPPLIER_GSTIN, UNIT, classify_purchases, company,
    gstin_of, invoice, items, ok, party, plain, save_note, tax, widget,
};
use time::macros::{date, datetime};

/// The financial year of the shared company's books, 2026-27.
fn year() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

/// The shared company's purchase side, on a machine whose clock says 31 December 2027.
fn file(dir: &Path) -> (PathBuf, Api) {
    let path = dir.join("company.ledgerly");
    let clock = Clock::Fixed(datetime!(2027 - 12 - 31 12:00 UTC));
    let mut api = Api::create(&path, &company(), clock).unwrap();
    for l in [
        party(
            SUPPLIER,
            "Supplier",
            ReservedGroup::SundryCreditors,
            SUPPLIER_GSTIN,
            29,
        ),
        plain(PURCHASE, "Purchases", ReservedGroup::PurchaseAccounts),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    ok(api.execute(Command::CreateUnit(Unit {
        id: UNIT,
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    })));
    ok(api.execute(Command::CreateStockItem(widget())));
    classify_purchases(&mut api);
    (path, api)
}

#[test]
fn a_company_starts_with_nothing_recorded() {
    // derived: no event, so no answer: a file written before this round reads the same way.
    let dir = tempfile::tempdir().unwrap();
    let (_, api) = file(dir.path());
    let gstin = gstin_of(COMPANY);
    assert_eq!(api.annual_returns(&gstin).unwrap(), BTreeMap::new());
    assert_eq!(api.pays_as_operator(&gstin).unwrap(), None);
}

#[test]
fn an_annual_return_is_recorded_changed_and_removed_in_the_audit_log() {
    // derived: three real changes (recorded, corrected, removed) and one repeat that changes
    // nothing: three `SettingChanged` events under the key of the GSTIN and year, the first from
    // nothing and the last to nothing. The GSTR-1 amendments read the same record.
    let dir = tempfile::tempdir().unwrap();
    let (path, mut api) = file(dir.path());
    let gstin = gstin_of(COMPANY);
    let first = date!(2027 - 11 - 10);
    let corrected = date!(2027 - 11 - 12);
    ok(api.set_annual_return(&gstin, year(), Some(first)));
    ok(api.set_annual_return(&gstin, year(), Some(first)));
    ok(api.set_annual_return(&gstin, year(), Some(corrected)));
    drop(api);
    let mut api = Api::open(&path).unwrap();
    assert_eq!(
        api.annual_returns(&gstin).unwrap(),
        BTreeMap::from([(2026, corrected)])
    );
    assert_eq!(
        api.annual_returns_filed(&gstin).unwrap(),
        BTreeMap::from([(2026, corrected)])
    );
    ok(api.set_annual_return(&gstin, year(), None));
    assert_eq!(api.annual_returns(&gstin).unwrap(), BTreeMap::new());
    drop(api);
    let key = format!("gstr9.filed.{}.2026", gstin.as_str());
    let changes: Vec<(String, String)> = SqliteStore::open(&path)
        .unwrap()
        .events(EventSeq(1), 1000)
        .unwrap()
        .into_iter()
        .filter_map(|record| {
            if let Event::SettingChanged {
                key: k,
                before,
                after,
            } = record.event
            {
                (k == key).then_some((before, after))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(changes.len(), 3);
    assert_eq!(changes.first().unwrap().0, "");
    assert_eq!(changes.last().unwrap().1, "");
}

#[test]
fn a_day_the_return_cannot_have_been_furnished_and_another_gstin_are_refused() {
    // derived: 31 March 2027 is inside 2026-27; 2 January 2028 is after the day in India
    // when the clock says noon of 31 December in UTC; the
    // supplier's GSTIN is not the company's. None of them records anything.
    let dir = tempfile::tempdir().unwrap();
    let (_, mut api) = file(dir.path());
    let gstin = gstin_of(COMPANY);
    let supplier = gstin_of(SUPPLIER_GSTIN);
    for (who, day) in [
        (&gstin, date!(2027 - 03 - 31)),
        (&gstin, date!(2028 - 01 - 02)),
        (&supplier, date!(2027 - 11 - 10)),
    ] {
        assert!(api.set_annual_return(who, year(), Some(day)).is_err());
        assert_eq!(api.annual_returns(who).unwrap(), BTreeMap::new());
    }
    assert!(api.set_pays_as_operator(&supplier, Some(true)).is_err());
}

#[test]
fn the_answer_about_the_operator_reaches_gstr_9() {
    // derived: with nothing recorded 4G1 is refused; the company says no, so 4G1 is nil, and 4H
    // of a year with no vouchers is nil too.
    let dir = tempfile::tempdir().unwrap();
    let (_, mut api) = file(dir.path());
    let gstin = gstin_of(COMPANY);
    let today = date!(2027 - 12 - 31);
    let before = ok(api.gstr9(&gstin, year(), today));
    assert!(matches!(
        before.row4(Table4Row::G1),
        Some(Outcome::Unsupported(_))
    ));
    ok(api.set_pays_as_operator(&gstin, Some(false)));
    let after = ok(api.gstr9(&gstin, year(), today));
    let nil = Outcome::Value(Gstr9Amounts::default());
    assert_eq!(after.row4(Table4Row::G1), Some(&nil));
    assert_eq!(after.row4(Table4Row::H), Some(&nil));
}

fn october() -> Period {
    Period::new(date!(2027 - 10 - 01), date!(2027 - 10 - 31)).unwrap()
}

/// The supplier's invoice of 10 March 2027 of 100,000 paise, entered on `on`.
fn march_bill(on: Date) -> Voucher {
    let mut bill = invoice(
        BaseVoucherKind::Purchase,
        VoucherMode::ItemInvoice,
        SUPPLIER,
        Some(29),
        Vec::new(),
    );
    bill.inventory_lines = items(1, 100_000, PURCHASE).into();
    bill.date = on;
    bill.reference = Some("SUP-7".into());
    bill.reference_date = Some(date!(2027 - 03 - 10));
    bill
}

fn nine_each() -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        central: Paise::new(9_000),
        state_ut: Paise::new(9_000),
        ..Gstr3bTaxAmounts::default()
    }
}

fn table_4(api: &Api, period: Period) -> ItcTable4 {
    match ok(api.gstr3b(&gstin_of(COMPANY), period)).itc_table_4 {
        Outcome::Value(t) => t,
        Outcome::Unsupported(u) => panic!("table 4 is Unsupported: {u:?}"),
    }
}

#[test]
fn an_annual_return_moves_a_bill_entered_after_it_to_4d2() {
    // derived: the supplier's invoice of 10 March 2027 (2026-27) of 100,000 paise, CGST = SGST =
    // 9,000, entered on 15 October 2027, monthly returns. Without an annual return the limit is 30
    // November 2027 and the October return is due by 24 November: 4(A)(5) is 9,000 a head. With
    // the annual return of 2026-27 furnished on 5 October 2027 the bill was entered after the last
    // day: 4(A)(5) nil and 4(D)(2) 9,000 a head.
    let dir = tempfile::tempdir().unwrap();
    let (_, mut api) = file(dir.path());
    ok(api.set_gst_filing(GstFiling::Monthly));
    save_note(&mut api, "P-1", march_bill(date!(2027 - 10 - 15)));

    let before = table_4(&api, october());
    assert_eq!(before.all_other, nine_each());
    assert_eq!(before.ineligible_other, Gstr3bTaxAmounts::default());

    ok(api.set_annual_return(&gstin_of(COMPANY), year(), Some(date!(2027 - 10 - 05))));
    let after = table_4(&api, october());
    assert_eq!(after.all_other, Gstr3bTaxAmounts::default());
    assert_eq!(after.ineligible_other, nine_each());
}

#[test]
fn a_restored_registration_gives_the_bill_back_its_credit() {
    // derived: the same invoice entered on 5 November 2027 is in the November return, furnished in
    // December: late, 4(D)(2) 9,000 a head, and the entry's own figure has no eligible credit.
    // The registration was cancelled on 15 September 2027 with effect from 1 September and
    // restored on 20 December 2027: thirty days are 11 to 31 December and 19 more, 19 January
    // 2028. November is wholly within the cancelled days and its return is due by then (s.16(6);
    // Rule 23(1)): 4(A)(5) 9,000 a head, 4(D)(2) nil. The entry leaves the figure to GSTR-3B.
    let dir = tempfile::tempdir().unwrap();
    let (_, mut api) = file(dir.path());
    let gstin = gstin_of(COMPANY);
    ok(api.set_gst_filing(GstFiling::Monthly));
    let bill = march_bill(date!(2027 - 11 - 05));
    save_note(&mut api, "P-1", bill.clone());
    let november = Period::new(date!(2027 - 11 - 01), date!(2027 - 11 - 30)).unwrap();
    let before = table_4(&api, november);
    assert_eq!(before.all_other, Gstr3bTaxAmounts::default());
    assert_eq!(before.ineligible_other, nine_each());
    let Some(Outcome::Value(draft)) = ok(api.invoice_gst(&bill)).eligible_itc else {
        panic!("a figure for the draft");
    };
    assert_eq!(draft.eligible, Paise::ZERO);

    let restored = RegistrationCancellation {
        ordered_on: date!(2027 - 09 - 15),
        effective_from: date!(2027 - 09 - 01),
        revoked_on: Some(date!(2027 - 12 - 20)),
    };
    ok(api.set_registration_cancellations(&gstin, &[restored]));
    let after = table_4(&api, november);
    assert_eq!(after.all_other, nine_each());
    assert_eq!(after.ineligible_other, Gstr3bTaxAmounts::default());
    assert!(matches!(
        ok(api.invoice_gst(&bill)).eligible_itc,
        Some(Outcome::Unsupported(_))
    ));
}
