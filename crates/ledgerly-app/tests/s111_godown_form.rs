//! Round s111: the godown form keeps, sets and clears which GSTIN the stock is under.
//!
//! Provenance: `derived`: the form's answer is what the saved godown records (CGST Act s.25(4),
//! read 2026-12-25: each registration is a distinct person). All data is fictional.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use ledgerly_app::screens::masters::MasterDraft;
use ledgerly_core::Outcome;
use ledgerly_model::{Books, Godown, GodownPlace, MasterSnapshot};
use s23_fixture::{COMPANY, MAIN, company_file, gstin_of, ok};

fn draft(g: &Godown) -> MasterDraft {
    match MasterDraft::from_existing(&MasterSnapshot::Godown(g.clone())) {
        Outcome::Value(d) => d,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

fn built(d: &MasterDraft, books: &Books) -> Godown {
    let MasterSnapshot::Godown(g) = d.build(books, Some(MAIN.0)).unwrap() else {
        panic!("not a godown");
    };
    g
}

#[test]
fn the_form_keeps_sets_and_clears_the_gstin() {
    let (_dir, api) = company_file();
    let mut books = ok(api.books());
    books.company.features.godowns = true;
    let place = Some(GodownPlace::Registration(gstin_of(COMPANY)));
    let stored = books.masters.godowns.get(&MAIN).unwrap().clone();
    assert_eq!(stored.gst_place, None);
    // Opened and saved as it was: nothing is added to a godown that says nothing.
    assert_eq!(built(&draft(&stored), &books), stored);

    let mut form = draft(&stored);
    let MasterDraft::Godown(d) = &mut form else {
        panic!("not a godown form");
    };
    d.gst_place.clone_from(&place);
    let set = built(&form, &books);
    assert_eq!(set.gst_place, place);
    books.masters.godowns.insert(MAIN, set.clone());
    // A rename keeps it.
    let mut form = draft(&set);
    let MasterDraft::Godown(d) = &mut form else {
        panic!("not a godown form");
    };
    d.name = "Hubli Store".to_owned();
    let renamed = built(&form, &books);
    assert_eq!(
        (renamed.name.as_str(), renamed.gst_place),
        ("Hubli Store", place)
    );
}
