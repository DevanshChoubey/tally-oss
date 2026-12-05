//! Round s29, UX review F-27: the company switch marks the company open now.
//!
//! The review found the open company's row saying "Not opened yet" with nothing marking it. Its
//! recommendation: mark the current company with a check and "Open now".
//!
//! Provenance: behaviour `derived` from that recommendation; the words are en.toml
//! `s29.lit.open_now_cap`.

#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_app::Screen;
use ledgerly_app::recent::RecentCompany;
use ledgerly_app::screens::start::StartScreen;

fn entry(path: &std::path::Path, name: &str) -> RecentCompany {
    RecentCompany {
        path: path.to_path_buf(),
        name: name.to_owned(),
        detail: "Partnership firm · Maharashtra".to_owned(),
        financial_year: "2026-27".to_owned(),
        last_opened: "Not opened yet".to_owned(),
    }
}

#[test]
fn the_open_company_says_open_now_even_when_named_another_way() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.ledgerly");
    let b = dir.path().join("b.ledgerly");
    std::fs::write(&a, b"").unwrap();
    std::fs::write(&b, b"").unwrap();
    // The shell may hold the open file under another spelling of the same path.
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let open = dir.path().join("sub").join("..").join("a.ledgerly");
    let switch = StartScreen::new(
        dir.path().to_path_buf(),
        vec![entry(&a, "A"), entry(&b, "B")],
    )
    .for_switch(Some(&open));
    assert_eq!(switch.last_opened(), ["Open now", "Not opened yet"]);
    assert_eq!(switch.selected(), 1);
}

#[test]
fn with_no_other_company_the_switch_offers_to_create_one() {
    // provenance: derived, the mock's `start.switch-empty` (UX review F-25).
    let dir = tempfile::tempdir().unwrap();
    let switch = StartScreen::new(dir.path().to_path_buf(), Vec::new()).for_switch(None);
    let tr = ledgerly_app::i18n::Tr::default();
    let keys: Vec<String> = switch.keys(&tr).into_iter().map(|k| k.keys).collect();
    assert_eq!(keys, ["", "Ctrl+N", "Ctrl+J", "Esc"]);
}
