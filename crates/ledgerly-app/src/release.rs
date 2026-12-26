//! The release switch for the AI assistant.
//!
//! Ledgerly 1.0.0 ships without the AI assistant (owner decision of 2026-11-26). The AI code stays
//! in the app, behind [`AI_IN_THIS_RELEASE`]. While it is `false`:
//!
//! * every company is shown with AI **Off**, whatever tier its file stores (a file saved by an
//!   older build with the Local tier still opens, and shows Off);
//! * the AI settings screen shows the Local and Cloud choices disabled and tagged "Not in this
//!   release";
//! * the sidebar, the command palette and the search box carry no route to the AI-only screens
//!   (Plain-words entry, Ask your books, bill photo).
//!
//! # One constant per feature
//!
//! Each feature of the assistant has a constant of its own (round s112), so a later release can
//! turn on bill reading alone: set [`BILL_READING`] to `true`. What the features share (the tier,
//! AI and privacy, the review queue's drafts) is there as soon as one of them is, and shows only
//! the features that are. A feature that is off has no route: no palette row or prefix, no sidebar
//! row, no button, no key, and its screen says that the release has no assistant.

use crate::AiTier;
use ledgerly_api::AiFeature;
use std::cell::Cell;

/// Reading a supplier's bill into a draft purchase.
pub const BILL_READING: bool = false;
/// Plain-words entry.
pub const PLAIN_WORDS: bool = false;
/// Ask your books.
pub const ASK: bool = false;
/// The assistant's suggestions for bank lines.
pub const BANK_SUGGESTIONS: bool = false;
/// The assistant's explanations of GSTR-2B mismatches.
pub const GSTR2B_EXPLANATIONS: bool = false;

/// Whether this release includes any of the AI assistant: one of the features above.
pub const AI_IN_THIS_RELEASE: bool =
    BILL_READING || PLAIN_WORDS || ASK || BANK_SUGGESTIONS || GSTR2B_EXPLANATIONS;

/// The features, one bit each ([`bit`]).
type Features = u8;

thread_local! {
    static OVERRIDE: Cell<Option<Features>> = const { Cell::new(None) };
}

const fn bit(feature: AiFeature) -> Features {
    match feature {
        AiFeature::BillReading => 1,
        AiFeature::PlainWords => 2,
        AiFeature::BankSuggestion => 4,
        AiFeature::Ask => 8,
        AiFeature::Gstr2bExplanation => 16,
    }
}

const fn in_this_release(feature: AiFeature) -> bool {
    match feature {
        AiFeature::BillReading => BILL_READING,
        AiFeature::PlainWords => PLAIN_WORDS,
        AiFeature::BankSuggestion => BANK_SUGGESTIONS,
        AiFeature::Ask => ASK,
        AiFeature::Gstr2bExplanation => GSTR2B_EXPLANATIONS,
    }
}

/// Whether `feature` is part of this build, as the UI thread sees it: its constant above, unless
/// the calling thread was given another answer by [`set_ai_enabled`] or [`set_features`].
pub fn has(feature: AiFeature) -> bool {
    OVERRIDE
        .with(Cell::get)
        .map_or_else(|| in_this_release(feature), |on| on & bit(feature) != 0)
}

/// Overrides [`has`] for the calling thread only: exactly these features are part of the build.
pub fn set_features(features: &[AiFeature]) {
    let on = features.iter().fold(0, |on, feature| on | bit(*feature));
    OVERRIDE.with(|cell| cell.set(Some(on)));
}

/// The tier `feature` acts on: [`effective_tier`], and `Off` when the release does not have it.
pub fn tier_for(feature: AiFeature, stored: Option<AiTier>) -> Option<AiTier> {
    if has(feature) {
        stored
    } else {
        Some(AiTier::Off)
    }
}

/// Whether any of the AI assistant is part of this build, as the UI thread sees it.
///
/// This is [`AI_IN_THIS_RELEASE`] unless the calling thread was given another answer by
/// [`set_ai_enabled`] or [`set_features`].
pub fn ai_enabled() -> bool {
    AiFeature::ALL.into_iter().any(has)
}

/// Overrides [`has`] for every feature, for the calling thread only. Tests that exercise the AI
/// screens call this with `true`; the override never reaches other threads, so tests that pin the
/// 1.0.0 screens keep running with the switch off.
pub fn set_ai_enabled(on: bool) {
    set_features(if on { &AiFeature::ALL } else { &[] });
}

/// The tier the UI acts on: what the company file stores when the assistant is part of the release,
/// and `Off` for every company, stored tier or not, when it is not.
pub fn effective_tier(stored: Option<AiTier>) -> Option<AiTier> {
    if ai_enabled() {
        stored
    } else {
        Some(AiTier::Off)
    }
}
