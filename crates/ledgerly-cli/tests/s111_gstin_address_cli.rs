//! Round s111: `ledgerly gstin` keeps the address of a further GSTIN.
//!
//! Provenance: `derived`. CGST Rules, rule 46(a): the invoice shows the address of the supplier
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25), who
//! is the registration it is issued under (CGST Act s.25(4)). All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::process::{Command as Process, Output};

use s23_fixture::{COMPANY, company_file, gstin_of};

fn ledgerly(args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{said}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

#[test]
fn an_address_is_given_with_the_gstin_changed_and_cleared() {
    let (dir, api) = company_file();
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let file = file.to_str().unwrap();
    let ka = gstin_of(COMPANY).to_string();
    let mh = gstin_of("27ABCDE1234F1Z").to_string();
    let add = ["gstin", "add", file, "--gstin", &mh, "--from", "2026-05-01"];
    let place = ["--address", "5 Dock Road", "--address", "Mumbai"];
    let pin = ["--pincode", "400069"];
    stdout(&ledgerly(&[&add[..], &place, &pin].concat()));
    let listed = |last: &str| {
        let first = format!("{ka}\tKarnataka\t2026-04-01\tregular\n");
        let expected = format!("{first}{mh}\tMaharashtra\t2026-05-01\tregular{last}\n");
        assert_eq!(stdout(&ledgerly(&["gstin", "list", file])), expected);
    };
    listed("\t5 Dock Road, Mumbai, 400069");

    let address = |gstin: &str, rest: &[&str]| {
        ledgerly(&[&["gstin", "address", file, "--gstin", gstin][..], rest].concat())
    };
    let moved = address(&mh, &["--address", "9 Fort Road", "--address", "Pune"]);
    assert_eq!(stdout(&moved), format!("address\t{mh}\n"));
    listed("\t9 Fort Road, Pune");
    stdout(&address(&mh, &["--clear"]));
    listed("");

    // The first GSTIN's address is the company's own; an address without a line is none.
    let refused = address(&ka, &place);
    let said = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert_eq!(refused.status.code(), Some(2), "{said}");
    assert!(said.contains("company details"), "{said}");
    assert_ne!(address(&mh, &pin).status.code(), Some(0));
}
