//! Round s110: the print card's copy switches follow what printed until the user chooses.
//!
//! provenance: derived from CGST Rules rule 48(1): one copy is the original, a second the
//! duplicate. Three copies with nothing chosen must not be three originals, so the card asks for no
//! copy by name until a switch is changed.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::CopyLabel;
use ledgerly_app::screens::print_preview::PrintForm;

const ORIGINAL: CopyLabel = CopyLabel::OriginalForRecipient;
const DUPLICATE: CopyLabel = CopyLabel::DuplicateForTransporter;

#[test]
fn the_copies_are_named_only_once_a_switch_is_changed() {
    let mut form = PrintForm::default();
    form.offer_copies(vec![(ORIGINAL, true), (DUPLICATE, false)]);
    assert_eq!(form.to_setup().unwrap().copy_labels, None);
    // Two copies printed, marked by the document: both switches show on and nothing is chosen.
    form.show_marks(&[ORIGINAL, DUPLICATE]);
    assert_eq!(form.copy_labels, [(ORIGINAL, true), (DUPLICATE, true)]);
    assert_eq!(form.to_setup().unwrap().copy_labels, None);
    form.copy_labels[0].1 = false;
    assert_eq!(form.to_setup().unwrap().copy_labels, Some(vec![DUPLICATE]));
    // The user's choice stays when the pages come back, also the choice of no mark at all.
    form.copy_labels[1].1 = false;
    form.show_marks(&[]);
    assert_eq!(form.to_setup().unwrap().copy_labels, Some(Vec::new()));
}
