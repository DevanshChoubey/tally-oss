//! S23: the country list a party's address picks from, and the code each name has.
//!
//! Provenance: observed. The e-invoice system's Country Codes master
//! (<https://einvoice1.gst.gov.in/Others/MasterCodes>, read 2026-11-29) has 250 rows; it lists
//! "United States of America" as US, "United Arab Emirates" as AE, "India" as IN and "KOSOVO" as
//! XK (its last row), and has no row named "United States".

use ledgerly_model::country::{COUNTRIES, country_code, is_listed_country};

// provenance: observed (module docs).
#[test]
fn the_list_has_the_masters_rows_and_codes() {
    assert_eq!(COUNTRIES.len(), 250);
    assert_eq!(COUNTRIES[0], ("AD", "Andorra"));
    assert_eq!(COUNTRIES[249], ("XK", "KOSOVO"));
    assert_eq!(country_code("United States of America"), Some("US"));
    assert_eq!(country_code("United Arab Emirates"), Some("AE"));
}

// provenance: observed (module docs): a listed name matches whatever its letter case and the
// spaces around it; a name the list does not hold has no code.
#[test]
fn only_a_listed_name_has_a_code() {
    assert_eq!(country_code("  india "), Some("IN"));
    assert_eq!(country_code("United States"), None);
    assert_eq!(country_code("US"), None);
    assert!(!is_listed_country(""));
    assert!(is_listed_country("Kosovo"));
}

// provenance: derived: each code is two capital letters, as the e-invoice schema's CntCode is,
// and no code or name appears twice.
#[test]
fn codes_are_two_capital_letters_and_unique() {
    let mut codes: Vec<&str> = COUNTRIES.iter().map(|(c, _)| *c).collect();
    assert!(
        codes
            .iter()
            .all(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_uppercase()))
    );
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), 250);
    let mut names: Vec<String> = COUNTRIES.iter().map(|(_, n)| n.to_lowercase()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 250);
}
