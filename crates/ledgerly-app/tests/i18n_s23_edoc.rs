//! Round s23: every word of the e-Invoice card, its forms and the e-Invoice report screen (the
//! `edoc.*` and `einvoice.*` keys) has a Hindi entry that differs from the English one and keeps
//! its `{name}` placeholders.
//!
//! provenance: derived: the rule is the i18n module's (a missing key renders as the key itself);
//! the keys are read from the English file, so a new one cannot be left out.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests may unwrap; a failure is a test failure"
)]

use ledgerly_app::i18n::Catalog;

fn placeholders(text: &str) -> Vec<String> {
    let mut found: Vec<String> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split('}').next().map(str::to_owned))
        .collect();
    found.sort();
    found
}

/// The `edoc.*` and `einvoice.*` keys of the English file.
fn keys() -> Vec<String> {
    let en = include_str!("../assets/i18n/en.toml");
    en.lines()
        .filter_map(|l| l.strip_prefix('"'))
        .filter_map(|l| l.split('"').next())
        .filter(|k| k.starts_with("edoc.") || k.starts_with("einvoice."))
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_e_invoice_word_is_translated_with_its_placeholders() {
    let keys = keys();
    assert!(keys.len() > 150, "only {} keys found", keys.len());
    let catalog = Catalog::builtin().unwrap();
    let (en, hi) = (catalog.tr("en"), catalog.tr("hi"));
    for key in &keys {
        let (english, hindi) = (en.t(key), hi.t(key));
        assert_ne!(english, hindi, "{key} is not translated");
        assert!(!hindi.contains('⟦'), "{key} has no Hindi entry");
        assert_eq!(placeholders(&english), placeholders(&hindi), "{key}");
    }
}
