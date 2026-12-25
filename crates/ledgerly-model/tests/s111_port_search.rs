//! S111: ports searched by code or name in the Port Codes master.
//!
//! provenance: observed: the e-invoice system's Port Codes master as transcribed in
//! `ledgerly_model::port` (einvoice1.gst.gov.in/Others/MasterCodes, read 2026-12-07): INABG1 is
//! "Alibag" and INAGR5 "FPO AGRA"; INAGR4, INAGR5 and INAGR6 are the first codes that start with
//! INAGR, in the list's order.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_model::port::ports_matching;

#[test]
fn a_port_is_found_by_the_start_of_its_code_or_by_its_name() {
    let codes: Vec<&str> = ports_matching("inagr", 3).iter().map(|(c, _)| *c).collect();
    assert_eq!(codes, ["INAGR4", "INAGR5", "INAGR6"]);
    assert_eq!(
        ports_matching("alibag", 5).first(),
        Some(&("INABG1", "Alibag"))
    );
    // Every word has to be in the name.
    assert!(ports_matching("fpo agra", 50).contains(&("INAGR5", "FPO AGRA")));
    assert!(!ports_matching("fpo agra", 50).contains(&("INAGR4", "Agra")));
}

#[test]
fn blank_text_finds_nothing_and_the_limit_holds() {
    assert_eq!(ports_matching("  ", 50), Vec::new());
    assert_eq!(ports_matching("in", 7).len(), 7);
}
