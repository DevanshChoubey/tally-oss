//! Round s110: the e-Invoice card of the recipient's invoice of a reverse-charge purchase offers
//! the IRN's keys and none of the e-way bill's, and its new words are translated.
//!
//! provenance: derived. No source read says how an e-way bill goes with an `RCMDOM` e-invoice, so
//! the card offers none; with no IRN recorded a sales invoice's card offers Alt+N, Alt+S, Alt+B
//! and Alt+W (the mock's `edocKeys`), of which the first two are the IRN's.

use ledgerly_api::EDocStatus;
use ledgerly_app::i18n::Catalog;
use ledgerly_app::screens::report_view::edoc_self_invoice_view;

#[test]
fn the_card_offers_only_the_irns_keys() {
    let view = edoc_self_invoice_view(&EDocStatus::default());
    let keys: Vec<&str> = view.keys.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["Alt+N", "Alt+S"]);
}

#[test]
fn the_new_words_are_in_both_languages() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = Catalog::builtin()?;
    let (en, hi) = (catalog.tr("en"), catalog.tr("hi"));
    for key in ["einvoice.sub_rcm", "edoc.advice.rcm_generated"] {
        assert_ne!(en.t(key), key, "{key} has no English");
        assert_ne!(en.t(key), hi.t(key), "{key} is not translated");
    }
    Ok(())
}
