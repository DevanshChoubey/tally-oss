//! Round s30, UX review F-25: changing the open company's details.
//!
//! Provenance: `derived` from the rules in `company_details.rs` (the product's company FAQ,
//! <https://help.tallysolutions.com/company-faq-tally/>, read 2026-12-05) and the sample company:
//! Maharashtra, inventory and GST on, with stock items and GST invoices.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::Api;
use ledgerly_core::{Clock, Outcome, StateCode};
use ledgerly_model::Company;
use time::{Duration, OffsetDateTime};

fn sample(stem: &str) -> (PathBuf, Api) {
    let path =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s30_company_{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    (path, api)
}

fn company(api: &Api) -> Company {
    api.books().unwrap().value().unwrap().company.clone()
}

fn refused(api: &mut Api, change: impl Fn(&mut Company)) -> String {
    let before = company(api);
    let mut new = before.clone();
    change(&mut new);
    let Outcome::Unsupported(u) = api.alter_company(&new).unwrap() else {
        panic!("the change was taken");
    };
    assert_eq!(company(api), before, "nothing is written");
    u.reason
}

#[test]
fn a_change_is_kept_in_the_file_and_in_the_audit_trail() {
    let (path, mut api) = sample("kept");
    let mut new = company(&api);
    new.name = "Godavari Pumps".to_owned();
    new.address.pincode = Some("411001".to_owned());
    assert!(matches!(
        api.alter_company(&new).unwrap(),
        Outcome::Value(())
    ));
    assert_eq!(company(&api), new);
    drop(api);
    let api = Api::open(&path).unwrap();
    assert_eq!(company(&api), new, "read back from the file");
    assert!(
        api.rebuild_check().unwrap().is_match(),
        "the file still checks"
    );
}

#[test]
fn what_the_books_rest_on_does_not_change() {
    let (_, mut api) = sample("refused");
    let why = refused(&mut api, |c| c.name = "  ".to_owned());
    assert!(why.contains("name"), "{why}");
    let why = refused(&mut api, |c| c.fy_start += Duration::days(1));
    assert!(why.contains("financial year"), "{why}");
    let why = refused(&mut api, |c| c.books_begin += Duration::days(1));
    assert!(why.contains("opening balance"), "{why}");
    let why = refused(&mut api, |c| c.state = StateCode::new(24).unwrap());
    assert!(why.contains("GST"), "{why}");
    let why = refused(&mut api, |c| c.registrations[0].composition = true);
    assert!(why.contains("registration type"), "{why}");
    let why = refused(&mut api, |c| c.features.inventory = false);
    assert!(why.contains("stock items"), "{why}");
    let why = refused(&mut api, |c| c.features.gst = false);
    assert!(why.contains("GST"), "{why}");
}
