//! S86: a voucher worked after a TDS duty ledger is imported.
//!
//! Provenance: `derived` by hand from the Income-tax Act 1961 as amended
//! (incometaxindia.gov.in/income-tax-act, read 2026-11-29, as in `s25_tds_voucher.rs`): s.194C(1)
//! 2% to a payee that is not an individual or HUF, and s.194C(5) no deduction on a sum of Rs
//! 30,000 or less. The duty ledger's type of duty comes from a hand-made file (`TAXTYPE` `TDS`,
//! round s86, spelling `pending` an observed capture); its nature and role are set here, as the
//! import's note says to.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use std::collections::BTreeMap;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{DeducteeType, NonResidentAnswers, PayeeAge, TdsNature};
use ledgerly_api::{MasterBehaviour, XmlImport};
use ledgerly_core::{Outcome, SignedAmount};
use ledgerly_model::TaxLedgerKind;
use s25_tds_fixture as fx;
use time::macros::date;

#[test]
fn a_bill_after_the_import_deducts_into_the_imported_duty_ledger() {
    let (dir, mut api) = fx::bare_file();
    let file = dir.path().join("masters.xml");
    std::fs::write(
        &file,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">\
         <LEDGER Action=\"Create\"><NAME>TDS Imported</NAME><PARENT>Duties &amp; Taxes</PARENT>\
         <TAXTYPE>TDS</TAXTYPE></LEDGER></TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY>\
         </ENVELOPE>",
    )
    .unwrap();
    let summary = match api
        .import_tally_xml_file(XmlImport::Masters(MasterBehaviour::IgnoreDuplicates), &file)
        .unwrap()
    {
        Outcome::Value(s) => s,
        other @ Outcome::Unsupported(_) => panic!("expected an import, got {other:?}"),
    };
    assert_eq!((summary.created, summary.errors), (1, 0), "{summary}");
    let imported = match api.books().unwrap() {
        Outcome::Value(b) => b
            .masters
            .ledgers
            .values()
            .find(|l| l.name == "TDS Imported")
            .unwrap()
            .clone(),
        other @ Outcome::Unsupported(_) => panic!("no books: {other:?}"),
    };
    assert_eq!(imported.tax.map(|t| t.kind), Some(TaxLedgerKind::Tds));

    // The user sets the roles, which the import does not read. A duty role is refused unless the
    // ledger's type of duty is TDS, which the import has now set.
    api.set_deductor_details(TaxKind::Tds, Some(&fx::deductor()))
        .unwrap();
    let roles = [
        (
            fx::BUILDER,
            TdsLedgerRole::Deductee {
                deductee: DeducteeType::Firm,
                certificates: Vec::new(),
                age: PayeeAge::NotRecorded,
                non_filer_years: BTreeMap::from([(2024, false)]),
                non_resident: NonResidentAnswers::default(),
            },
        ),
        (
            fx::CONTRACT,
            TdsLedgerRole::Expense {
                nature: TdsNature::Contractor,
            },
        ),
        (
            imported.id,
            TdsLedgerRole::Duty {
                nature: Some(TdsNature::Contractor),
            },
        ),
    ];
    for (id, role) in roles {
        assert_eq!(
            api.set_tds_ledger_role(id, Some(&role)).unwrap(),
            Outcome::Value(())
        );
    }

    // derived: a bill of Rs 35,000 to a firm for work: 35,000 is above the Rs 30,000 of
    // s.194C(5), and a firm is taxed at 2%, so 35,000 x 2 / 100 = 700.00. The party is credited
    // 35,000 - 700 = 34,300.00 and the imported duty ledger 700.00.
    let v = fx::applied(
        &api,
        fx::journal(1, date!(2025 - 08 - 01), fx::CONTRACT, fx::BUILDER, 35_000),
    );
    assert_eq!(
        fx::amount_on(&v, fx::BUILDER),
        Some(SignedAmount::cr(fx::rs(34_300)))
    );
    assert_eq!(
        fx::amount_on(&v, imported.id),
        Some(SignedAmount::cr(fx::rs(700)))
    );
}
