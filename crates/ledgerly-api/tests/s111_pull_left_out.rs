//! Round s111: a pull that leaves a voucher out says that the books are not complete, and the check
//! against the other program's figures still shows what is missing.
//!
//! Provenance: derived, with the working in each test. The file is fictional and hand-written in the
//! import form of <https://help.tallysolutions.com/sample-xml/> (read 2026-12-25); the check reads
//! the closing balances the other program exports as openings
//! (<https://help.tallysolutions.com/export-data-in-tally/>, read 2026-12-07), a debit negative.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::Path;

use ledgerly_api::{Api, ApiError, ImportSummary};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::date;

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn setup() -> (tempfile::TempDir, Api) {
    let company = Company {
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
        negative_stock: NegativeStockPolicy::Allow,
        keyboard_preset: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::from_unix_timestamp(1_793_620_800).unwrap());
    let api = Api::create(&dir.path().join("t.ledgerly"), &company, clock).unwrap();
    (dir, api)
}

fn envelope(body: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{body}\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>"
    )
}

/// The ledgers with the given opening balances (the check's file gives closing ones there).
fn masters(cash: &str, rent: &str) -> String {
    let ledger = |name: &str, parent: &str, opening: &str| {
        format!(
            "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
             <PARENT>{parent}</PARENT><OPENINGBALANCE>{opening}</OPENINGBALANCE></LEDGER>"
        )
    };
    [
        ledger("Cash", "Cash-in-Hand", cash),
        ledger("Rent", "Indirect Expenses", rent),
        "<VOUCHERTYPE NAME=\"Payment\"><GUID>t-pay</GUID><ALTERID>1</ALTERID>\
         <NAME>Payment</NAME></VOUCHERTYPE>"
            .to_owned(),
    ]
    .concat()
}

/// Rent of `rupees` paid in cash; `to` is the ledger it names.
fn payment(number: &str, rupees: u32, to: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Payment\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260502</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED>\
         <ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>{to}</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-{rupees}.00</AMOUNT>\
         </ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>{rupees}.00</AMOUNT>\
         </ALLLEDGERENTRIES.LIST></VOUCHER>"
    )
}

fn pull(dir: &Path, api: &mut Api, vouchers: &[String]) -> ImportSummary {
    let path = dir.join("books.xml");
    let body = [masters("0", "0"), vouchers.concat()].concat();
    std::fs::write(&path, envelope(&body)).unwrap();
    let prepared = ok(api.prepare_tally_export_file(&path));
    let preview = prepared.preview();
    let done = ok(api.commit_prepared_import(prepared));
    assert_eq!(preview.left_out, done.left_out);
    done
}

/// Whether the books agree with the other program's closing balances: cash 300.00 credit, rent
/// 300.00 debit.
fn agrees(dir: &Path, api: &mut Api) -> bool {
    let path = dir.join("closing.xml");
    std::fs::write(&path, envelope(&masters("300.00", "-300.00"))).unwrap();
    ok(api.check_masters_file(&path, date!(2027 - 03 - 31))).is_green()
}

// derived: 100 + 200 = 300 of rent were paid there. The payment of 200 names a ledger that is not in
// the export, so only 100 comes in: the summary starts by saying the books are not complete, names it,
// and the check shows the difference. Corrected and pulled again, both are in and the figures agree.
#[test]
fn a_pull_that_leaves_a_voucher_out_never_reads_as_complete() {
    let (dir, mut api) = setup();
    let s = pull(
        dir.path(),
        &mut api,
        &[payment("P1", 100, "Rent"), payment("P2", 200, "Rnet")],
    );
    assert_eq!(s.left_out.len(), 1);
    let text = s.to_string();
    assert!(
        text.starts_with("NOT COMPLETE: 1 voucher(s) of the other program were left out."),
        "{text}"
    );
    assert!(
        text.contains("Payment voucher P2 dated 2026-05-02: uses ledger 'Rnet'"),
        "{text}"
    );
    assert!(!text.contains("No warnings"), "{text}");
    assert!(!s.rest().contains("P2"), "{}", s.rest());
    assert!(!agrees(dir.path(), &mut api));

    let s = pull(
        dir.path(),
        &mut api,
        &[payment("P1", 100, "Rent"), payment("P2", 200, "Rent")],
    );
    assert!(s.pulled_again);
    assert!(s.left_out.is_empty(), "{s}");
    assert!(!s.to_string().contains("NOT COMPLETE"), "{s}");
    assert_eq!(s.events, 1);
    assert!(agrees(dir.path(), &mut api));
}
