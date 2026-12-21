//! Round s110: the company's own GSTIN on an imported voucher.
//!
//! Provenance: `derived`. `CMPGSTIN` is a String field of the Voucher object (row 129 of
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21), beside
//! `PartyGSTIN` of the other party (row 139). A voucher belongs to one registration (CGST Act
//! s.25(4)), so one of the company's own is recorded and any other is only reported. The company,
//! its file and its GSTINs are fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, ImportSummary, VoucherBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Gstin, Outcome, StateCode};
use ledgerly_model::{
    Address, Company, EntityKind, Features, GstRegistration, NegativeStockPolicy, Voucher,
};
use time::OffsetDateTime;
use time::macros::date;

const KARNATAKA: &str = "29ABCDE1234F1ZW";
const MAHARASHTRA: &str = "27ABCDE1234F1Z0";
/// A GSTIN that is not the company's.
const TAMIL_NADU: &str = "33ABCDE1234F1Z7";

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// A new company registered as `own`.
fn company(own: &[&str]) -> (tempfile::TempDir, Api) {
    let registrations = own.iter().map(|text| GstRegistration {
        gstin: gstin(text),
        state: gstin(text).state().unwrap(),
        effective_from: date!(2026 - 04 - 01),
        composition: false,
        type_changes: Vec::new(),
    });
    let company = Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Two States Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: registrations.collect(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            // GST needs a GSTIN (`Features::validate`).
            gst: !own.is_empty(),
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 12 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = Api::create(&dir.path().join("company.ledgerly"), &company, clock).unwrap();
    (dir, api)
}

/// A receipt of 500.00 in cash from a customer, with `tag` as its own GSTIN.
fn receipt(tag: Option<&str>) -> String {
    let tag = tag.map_or_else(String::new, |t| {
        format!("<CMPGSTIN TYPE=\"String\">{t}</CMPGSTIN>")
    });
    format!(
        "<VOUCHER VCHTYPE=\"Receipt\" ACTION=\"Create\"><GUID>v-1</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>Receipt</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>R1</VOUCHERNUMBER><PARTYLEDGERNAME>Buyer</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         {tag}<LEDGERENTRIES.LIST><LEDGERNAME>Buyer</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>500.00</AMOUNT></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Till</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-500.00</AMOUNT></LEDGERENTRIES.LIST>\
         </VOUCHER>"
    )
}

/// Writes the source's books with that receipt into `dir`.
fn source(dir: &tempfile::TempDir, tag: Option<&str>) -> std::path::PathBuf {
    let ledger = |name: &str, parent: &str| {
        format!(
            "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
             <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
        )
    };
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}{}\
         <VOUCHERTYPE NAME=\"Receipt\"><GUID>vt-r</GUID><ALTERID>1</ALTERID><NAME>Receipt</NAME>\
         </VOUCHERTYPE></TALLYMESSAGE><TALLYMESSAGE>{}</TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        ledger("Buyer", "Sundry Debtors"),
        ledger("Till", "Cash-in-Hand"),
        receipt(tag)
    );
    let path = dir.path().join("books.xml");
    std::fs::write(&path, xml).unwrap();
    path
}

/// Pulls the books with that receipt: a first import, or a pull again.
fn pull(dir: &tempfile::TempDir, api: &mut Api, tag: Option<&str>) -> ImportSummary {
    let path = source(dir, tag);
    let prepared = ok(api.prepare_tally_export_file(&path));
    ok(api.commit_prepared_import(prepared))
}

/// The one voucher of the books.
fn held(api: &Api) -> Voucher {
    let books = ok(api.books());
    assert_eq!(books.vouchers.len(), 1);
    books.vouchers.values().next().unwrap().clone()
}

/// The warnings that name `gstin`.
fn naming(summary: &ImportSummary, gstin: &str) -> Vec<String> {
    let all = summary.warnings.iter();
    all.filter(|w| w.contains(gstin)).cloned().collect()
}

#[test]
fn a_gstin_of_the_company_is_recorded_from_the_source() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    let said = pull(&dir, &mut api, Some(MAHARASHTRA));
    let v = held(&api);
    assert_eq!(v.rare.gst_registration, Some(gstin(MAHARASHTRA)));
    assert!(!v.rare.extra.contains_key("CMPGSTIN"));
    assert_eq!(naming(&said, MAHARASHTRA), Vec::<String>::new());
}

#[test]
fn another_gstin_is_reported_and_not_recorded() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    let said = pull(&dir, &mut api, Some(TAMIL_NADU));
    assert_eq!(held(&api).rare.gst_registration, None);
    assert_eq!(naming(&said, TAMIL_NADU).len(), 1, "{said}");
}

#[test]
fn a_company_with_one_gstin_records_nothing() {
    let (dir, mut api) = company(&[KARNATAKA]);
    let said = pull(&dir, &mut api, Some(KARNATAKA));
    assert_eq!(held(&api).rare.gst_registration, None);
    assert_eq!(naming(&said, KARNATAKA), Vec::<String>::new());
}

#[test]
fn a_pull_again_fills_a_missing_gstin_and_never_changes_one() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    pull(&dir, &mut api, None);
    assert_eq!(held(&api).rare.gst_registration, None);
    pull(&dir, &mut api, Some(MAHARASHTRA));
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(MAHARASHTRA)));

    // The user records Karnataka. A source that gives none, or the other one, leaves it.
    let mut v = held(&api);
    v.rare.gst_registration = Some(gstin(KARNATAKA));
    ok(api.execute(Command::AlterVoucher(v)));
    pull(&dir, &mut api, None);
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(KARNATAKA)));
    let said = pull(&dir, &mut api, Some(MAHARASHTRA));
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(KARNATAKA)));
    assert_eq!(naming(&said, MAHARASHTRA).len(), 1, "{said}");
}

// derived: the file export writes what the import reads, so the GSTIN comes back with the voucher;
// and a file overwriting the voucher keeps the GSTIN the user recorded since.
#[test]
fn a_file_carries_the_gstin_and_an_overwrite_keeps_the_users() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    pull(&dir, &mut api, Some(MAHARASHTRA));
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let files = ok(api.export_tally_xml(&out));
    let text = std::fs::read_to_string(&files.vouchers_path).unwrap();
    assert!(
        text.contains(&format!("<CMPGSTIN>{MAHARASHTRA}</CMPGSTIN>")),
        "{text}"
    );

    let mut v = held(&api);
    v.rare.gst_registration = Some(gstin(KARNATAKA));
    ok(api.execute(Command::AlterVoucher(v)));
    let over = XmlImport::Transactions(VoucherBehaviour {
        overwrite_same_guid: true,
    });
    let said = ok(api.import_tally_xml_file(over, &files.vouchers_path));
    assert_eq!((said.created, said.errors), (0, 0), "{said}");
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(KARNATAKA)));
    let noted = said
        .warnings
        .iter()
        .filter(|w| w.note.contains(MAHARASHTRA));
    assert_eq!(noted.count(), 1, "{said}");
}

// derived: the books were pulled before the company had its GSTIN, so the voucher holds the
// source's tag. Once Karnataka is entered, the company's only GSTIN, the voucher belongs to it with
// nothing recorded, so a pull again of the same source has nothing to change: a lock on the period
// (31 May covers 10 May) stops nothing and the voucher is as it was.
#[test]
fn a_gstin_entered_after_the_first_pull_changes_no_voucher() {
    let (dir, mut api) = company(&[]);
    pull(&dir, &mut api, Some(KARNATAKA));
    let before = held(&api);
    assert!(before.rare.extra.contains_key("CMPGSTIN"));
    let mut own = ok(api.books()).company.clone();
    own.features.gst = true;
    own.registrations = vec![GstRegistration {
        gstin: gstin(KARNATAKA),
        state: gstin(KARNATAKA).state().unwrap(),
        effective_from: date!(2026 - 04 - 01),
        composition: false,
        type_changes: Vec::new(),
    }];
    ok(api.alter_company(&own));
    ok(api.execute(Command::LockPeriod(date!(2026 - 05 - 31))));
    let said = pull(&dir, &mut api, Some(KARNATAKA));
    assert_eq!(held(&api), before);
    assert_eq!(naming(&said, KARNATAKA), Vec::<String>::new());
}

// derived: a sale carries GST (CGST Act s.7), so in a company with two GSTINs it is one of theirs
// (s.25(4)). The source does not say whose: the import says that one voucher is without. In a
// company with one GSTIN every sale is its own, and nothing is said.
#[test]
fn a_pull_says_how_many_vouchers_name_no_gstin() {
    let sale = |dir: &tempfile::TempDir| {
        let path = source(dir, None);
        let xml = std::fs::read_to_string(&path)
            .unwrap()
            .replace("Receipt", "Sales")
            .replace("Till", "Goods sold")
            .replace("Cash-in-Hand", "Sales Accounts")
            // The buyer is debited and the sales ledger credited.
            .replace(
                "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>500.00",
                "<D><A>-500.00",
            )
            .replace(
                "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-500.00",
                "<C><A>500.00",
            )
            .replace("<D><A>", "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>")
            .replace("<C><A>", "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>");
        std::fs::write(&path, xml).unwrap();
        path
    };
    for (own, said) in [(&[KARNATAKA, MAHARASHTRA][..], 1), (&[KARNATAKA][..], 0)] {
        let (dir, mut api) = company(own);
        let prepared = ok(api.prepare_tally_export_file(&sale(&dir)));
        let summary = ok(api.commit_prepared_import(prepared));
        assert_eq!(held(&api).rare.gst_registration, None);
        assert_eq!(
            naming(&summary, "1 voucher(s) of this import").len(),
            said,
            "{summary}"
        );
    }
}
