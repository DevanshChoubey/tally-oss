//! The company switch (F3) lists every company file in the data folder and the companies opened
//! lately from elsewhere, A to Z (S23, mock `start.switch`).
//!
//! Source (read 2026-11-28): the product's company selection lists the companies in its data
//! folder, the data path being set in its configuration
//! (<https://help.tallysolutions.com/tally-prime/set-up-tally-prime/set-up-tallyprime-auto-login-language-multiple-addresses/>,
//! and the older Select Company page). An encrypted file cannot be read without its password, so
//! it shows its file name (our own choice).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::Api;
use ledgerly_app::recent::{RecentCompany, switch_list};
use ledgerly_core::{Clock, CompanyId, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use std::path::Path;
use time::OffsetDateTime;
use time::macros::date;

fn company(name: &str, kind: EntityKind, state: u8) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: name.to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(state).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: kind,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

fn make(path: &Path, name: &str, kind: EntityKind, state: u8) {
    drop(Api::create(path, &company(name, kind, state), clock()).unwrap());
}

fn recent(path: &Path, name: &str) -> RecentCompany {
    RecentCompany {
        path: path.to_path_buf(),
        name: name.to_owned(),
        detail: "Partnership firm · Maharashtra".to_owned(),
        financial_year: "2026-27".to_owned(),
        last_opened: "21 Nov 2026".to_owned(),
    }
}

#[test]
fn the_switch_lists_the_data_folder_and_the_recent_companies_a_to_z() {
    let data = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let godavari = data.path().join("godavari.ledgerly");
    make(
        &godavari,
        "Godavari Drip & Pump Works",
        EntityKind::Partnership,
        27,
    );
    make(
        &data.path().join("kaveri.ledgerly"),
        "Kaveri Valley Traders",
        EntityKind::Company,
        29,
    );
    let narmada = data.path().join("narmada-agro.ledgerly");
    let mut api = Api::create(
        &narmada,
        &company("Narmada Agro", EntityKind::Company, 23),
        clock(),
    )
    .unwrap();
    drop(api.encrypt_company("vault-pass").unwrap());
    drop(api);
    std::fs::write(data.path().join("broken.ledgerly"), b"not a company").unwrap();
    std::fs::write(data.path().join("notes.txt"), b"not listed").unwrap();
    let zeta = elsewhere.path().join("zeta.ledgerly");
    make(&zeta, "Zeta Exports", EntityKind::Llp, 24);

    let list = switch_list(
        Some(data.path()),
        vec![
            recent(&zeta, "Zeta Exports"),
            recent(&godavari, "Godavari Drip & Pump Works"),
        ],
    );
    let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
    // A to Z without regard to case; the recent entry for a file in the folder is listed once.
    assert_eq!(
        names,
        [
            "broken",
            "Godavari Drip & Pump Works",
            "Kaveri Valley Traders",
            "narmada-agro",
            "Zeta Exports"
        ]
    );
    // A recent entry keeps what it recorded.
    assert_eq!(list[1].last_opened, "21 Nov 2026");
    // A company read from the folder: its name, kind and state, never opened here.
    assert_eq!(list[2].detail, "Company · Karnataka");
    assert_eq!(list[2].financial_year, "2026-27");
    assert_eq!(list[2].last_opened, "Not opened yet");
    // An encrypted file shows its file name until it is unlocked.
    assert_eq!(
        list[3].detail,
        "Encrypted: the name shows once it is unlocked"
    );
    assert_eq!(list[3].financial_year, "");
    assert_eq!(list[3].path, narmada);
    // A file that is not a company file says so.
    assert_eq!(list[0].detail, "This file could not be read as a company.");

    // Reading the folder changed nothing in it.
    assert!(ledgerly_api::is_vault_file(&narmada).unwrap());
    assert_eq!(
        std::fs::read(data.path().join("broken.ledgerly")).unwrap(),
        b"not a company"
    );
}

#[test]
fn with_no_data_folder_the_switch_lists_the_recent_companies() {
    let elsewhere = tempfile::tempdir().unwrap();
    let a = elsewhere.path().join("a.ledgerly");
    let b = elsewhere.path().join("b.ledgerly");
    let list = switch_list(None, vec![recent(&b, "beta"), recent(&a, "Alpha")]);
    let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "beta"]);
    let missing = elsewhere.path().join("no-such-folder");
    let none = switch_list(Some(&missing), Vec::new());
    assert!(none.is_empty(), "a missing folder listed {none:?}");
}

/// derived: two rows with one name differ only by their files, so each names its own; two files
/// with one file name differ only by folder, so each names its whole path. A name listed once is
/// left as it was.
#[test]
fn companies_with_one_name_are_told_apart_by_file_then_folder() {
    let here = std::path::Path::new("here");
    let there = std::path::Path::new("there");
    let detail = recent(here, "x").detail;
    let list = switch_list(
        None,
        vec![
            recent(&here.join("books.ledgerly"), "Alpha"),
            recent(&here.join("books-restored.ledgerly"), "ALPHA"),
            recent(&here.join("b.ledgerly"), "Beta"),
            recent(&there.join("b.ledgerly"), "Beta"),
            recent(&here.join("c.ledgerly"), "Gamma"),
        ],
    );
    let details: Vec<String> = list.into_iter().map(|c| c.detail).collect();
    assert_eq!(
        details,
        [
            format!("books.ledgerly · {detail}"),
            format!("books-restored.ledgerly · {detail}"),
            format!("{} · {detail}", here.join("b.ledgerly").display()),
            format!("{} · {detail}", there.join("b.ledgerly").display()),
            detail,
        ]
    );
}
