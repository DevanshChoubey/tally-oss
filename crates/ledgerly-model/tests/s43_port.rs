//! Round s43: the port codes an export invoice names, and their ports.
//!
//! Provenance: observed. The e-invoice system's Port Codes master
//! (<https://einvoice1.gst.gov.in/Others/MasterCodes>, read 2026-12-07) has 1,063 rows; its first
//! row is INABG1 "Alibag", its last INVRM6 "ICD VARNAMA, DISTRICT - VADODARA, GUJARAT-391243",
//! and it lists INMAA1 as "Chennai (Ex Madras)" and INNSA1 as "Jawaharlal Nehru (Nh".

use ledgerly_model::port::{PORTS, port_name};

// provenance: observed (module docs).
#[test]
fn the_list_has_the_masters_rows() {
    assert_eq!(PORTS.len(), 1063);
    assert_eq!(PORTS[0], ("INABG1", "Alibag"));
    assert_eq!(
        PORTS[1062],
        ("INVRM6", "ICD VARNAMA, DISTRICT - VADODARA, GUJARAT-391243")
    );
}

// provenance: observed (module docs): a listed code matches whatever its letter case and the
// spaces around it; a code the list does not hold has no name.
#[test]
fn only_a_listed_code_has_a_name() {
    assert_eq!(port_name(" inmaa1 "), Some("Chennai (Ex Madras)"));
    assert_eq!(port_name("INNSA1"), Some("Jawaharlal Nehru (Nh"));
    assert_eq!(port_name("INZZZ9"), None);
    assert_eq!(port_name(""), None);
}

// provenance: derived: each code is six capital letters or digits (the GSTR-1 data capture page's
// "Port Code of 6 characters", read 2026-12-06) and no code appears twice.
#[test]
fn codes_are_six_characters_and_unique() {
    let mut codes: Vec<&str> = PORTS.iter().map(|(c, _)| *c).collect();
    assert!(codes.iter().all(|c| {
        c.len() == 6
            && c.chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit())
    }));
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), 1063);
}
