//! S23: a printable integrity certificate from the audit-chain verifier (gap report blocker 7, CA
//! workflow).
//!
//! Provenance. `derived`: the certificate prints what [`ledgerly_api::VerifyReport`] holds and
//! nothing else, so every expected line is the verifier's own result for a file built here: a
//! fresh company is one event (the company), and a voucher adds one more. No figure in the books
//! is printed.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, PageItem, print_integrity_certificate, verify_file};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Certified Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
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

fn texts(doc: &ledgerly_api::PrintedDocument) -> Vec<String> {
    doc.pages
        .iter()
        .flat_map(|p| &p.items)
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

#[test]
fn a_verified_file_prints_a_certificate_with_the_verifiers_result() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("certified.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = match Api::create_company(&path, &company(), clock).unwrap() {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    drop(api);
    let report = verify_file(&path).unwrap();
    assert!(report.is_ok());
    let doc =
        print_integrity_certificate(&report, "certified.ledgerly", date!(2026 - 11 - 27)).unwrap();
    assert!(doc.pdf.starts_with(b"%PDF"));
    let t = texts(&doc);
    assert!(
        t.iter().any(|s| s == "Audit Chain Integrity Certificate"),
        "{t:?}"
    );
    assert!(t.iter().any(|s| s.contains("certified.ledgerly")), "{t:?}");
    assert!(t.iter().any(|s| s.contains("27-11-2026")), "{t:?}");
    assert!(t.iter().any(|s| s == "PASS"), "{t:?}");
    let head = hex(&report.head.unwrap().1);
    // The 64-digit head hash is printed whole, possibly split over lines of its cell.
    let joined: String = t.concat().split_whitespace().collect();
    assert!(joined.contains(&head), "{t:?}");
    assert_eq!(
        t.iter()
            .position(|s| s == "Events checked")
            .map(|n| t[n + 1].clone()),
        Some(report.events_checked.to_string())
    );
}

#[test]
fn a_broken_chain_prints_fail_and_each_problem() {
    let report = ledgerly_api::VerifyReport {
        events_checked: 3,
        head: None,
        problems: vec![ledgerly_api::ChainProblem::Gap {
            missing_from: ledgerly_core::EventSeq(2),
            missing_to: ledgerly_core::EventSeq(3),
        }],
        checkpoints: Vec::new(),
    };
    let doc =
        print_integrity_certificate(&report, "broken.ledgerly", date!(2026 - 11 - 27)).unwrap();
    let t = texts(&doc);
    assert!(t.iter().any(|s| s == "FAIL"), "{t:?}");
    let problem = report.problems[0].describe();
    // A long line wraps at spaces, so compare with the spaces taken out.
    let joined: String = t.concat().split_whitespace().collect();
    let wanted: String = problem.split_whitespace().collect();
    assert!(joined.contains(&wanted), "{t:?}");
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").unwrap();
        s
    })
}
