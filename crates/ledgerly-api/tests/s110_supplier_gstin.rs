//! Round s110: an imported purchase whose source gives a supplier's GSTIN that the party ledger
//! does not have is imported, and the import says so.
//!
//! Provenance: `derived`. The GSTR-2B reconciliation looks a supplier's documents up by the GSTIN
//! of the party ledger, so a purchase whose supplier has another GSTIN leaves a portal row with
//! nothing to match. The books cannot tell which of the two is right, so nothing is refused. The
//! company, its ledgers and the GSTINs are fictional; each purchase is of Rs 100.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_api::{Api, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode, gstin_check_character};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn gstin(first14: &str) -> String {
    format!("{first14}{}", gstin_check_character(first14).unwrap())
}

fn import(api: &mut Api, dir: &Path, what: XmlImport, body: &str) -> FileImportSummary {
    let path = dir.join("import.xml");
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>{body}</TALLYMESSAGE>\
             </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    match api.import_tally_xml_file(what, &path) {
        Ok(Outcome::Value(s)) => s,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// A voucher of `kind` with `party`; a purchase credits it with Rs 100, a debit note debits it.
fn voucher(kind: &str, guid: &str, party: &str, tag: &str) -> String {
    let (first, second) = if kind == "Purchase" {
        (("No", "100.00"), ("Yes", "-100.00"))
    } else {
        (("Yes", "-100.00"), ("No", "100.00"))
    };
    let line = |ledger: &str, (positive, amount): (&str, &str)| {
        format!(
            "<LEDGERENTRIES.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
             <ISDEEMEDPOSITIVE>{positive}</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT>\
             </LEDGERENTRIES.LIST>"
        )
    };
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{guid}</GUID><DATE>20260601</DATE>\
         <VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME><VOUCHERNUMBER>{guid}</VOUCHERNUMBER>\
         <PARTYLEDGERNAME>{party}</PARTYLEDGERNAME><PARTYGSTIN>{tag}</PARTYGSTIN>{}{}</VOUCHER>",
        line(party, first),
        line("Goods Bought", second),
    )
}

// derived: five vouchers. The first gives the ledger's own GSTIN, in small letters, and is not
// named. The second gives another, the third and the fourth (a purchase return) are of a supplier
// whose ledger has none: each is named with the GSTIN given, and the second with the ledger's too.
// The fifth gives "URP", which is no GSTIN. All five are imported.
#[test]
fn a_purchase_with_another_gstin_than_its_ledgers_is_imported_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let mut api = Api::create(&dir.path().join("s.ledgerly"), &company(), clock).unwrap();
    let (own, other) = (gstin("29FGHIJ5678K1Z"), gstin("27RSTUV3456W1Z"));
    let masters = format!(
        "<LEDGER><NAME>Reg Supplier</NAME><PARENT>Sundry Creditors</PARENT>\
         <ISBILLWISEON>No</ISBILLWISEON><LEDSTATENAME>Karnataka</LEDSTATENAME>\
         <COUNTRYNAME>India</COUNTRYNAME><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>\
         <PARTYGSTIN>{own}</PARTYGSTIN></LEDGER>\
         <LEDGER><NAME>Plain Supplier</NAME><PARENT>Sundry Creditors</PARENT>\
         <ISBILLWISEON>No</ISBILLWISEON></LEDGER>\
         <LEDGER><NAME>Goods Bought</NAME><PARENT>Purchase Accounts</PARENT></LEDGER>"
    );
    let made = import(
        &mut api,
        dir.path(),
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &masters,
    );
    assert_eq!((made.created, made.errors), (3, 0), "{made}");
    let body = [
        voucher("Purchase", "P-1", "Reg Supplier", &own.to_lowercase()),
        voucher("Purchase", "P-2", "Reg Supplier", &other),
        voucher("Purchase", "P-3", "Plain Supplier", &other),
        voucher("Debit Note", "P-4", "Plain Supplier", &other),
        voucher("Purchase", "P-5", "Plain Supplier", "URP"),
    ]
    .concat();
    let s = import(
        &mut api,
        dir.path(),
        XmlImport::default_transactions(),
        &body,
    );
    assert_eq!((s.created, s.errors), (5, 0), "{s}");
    let named: Vec<(&str, &str)> = s
        .warnings
        .iter()
        .filter(|n| n.note.contains("the supplier's GSTIN"))
        .map(|n| (n.object.as_str(), n.note.as_str()))
        .collect();
    assert_eq!(named.len(), 3, "{:?}", s.warnings);
    for ((object, note), number) in named.iter().zip(["P-2", "P-3", "P-4"]) {
        assert!(object.contains(number), "{object}");
        assert!(note.contains(&other), "{note}");
    }
    assert!(named[0].1.contains(&own), "{}", named[0].1);
    assert!(named[1].1.contains("no GSTIN"), "{}", named[1].1);
}
