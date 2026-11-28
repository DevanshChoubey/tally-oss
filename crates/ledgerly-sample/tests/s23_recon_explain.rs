//! Round s23: the assistant explains a 2B value difference (coordinator decision 2026-11-27).
//! The provider names one cause from a fixed list and nothing else; the engine keeps it only when
//! it fits the row's own figures. The explanation keeps no amount: what is shown with it is
//! recomputed from the books and the 2B file each time, and an explanation whose row no longer
//! differs, or whose cause no longer fits, is stale. Accepting it posts nothing.
//!
//! Provenance (derived, hand arithmetic). The sample's G2, Nilgiri Steel Traders NST/1145
//! (supplier 29ZZZZZ0002Z1ZK, as `s11_recon` writes it): 2B taxable 1,02,500.00 and IGST
//! 18,450.00 against PB/0144's 1,00,000.00 and 18,000.00 (the mock's `G2B` and the seed), so 2B is
//! higher by 2,500.00 taxable, 450.00 tax and 2,950.00 in total. Higher on both fits
//! `line_missing_from_voucher` and `cannot_tell` only (`DifferenceCause::fits`, its written rule).
//! G1 Kaveri KP/2231 matches PB/0141, so it has nothing to explain.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap, panic and index"
)]

use ledgerly_api::{
    AiActivityKind, AiFeature, AiGate, AiTier, Api, DifferenceCause, ExplainRead, ExplanationView,
    FIXED_ANSWERS_NAME, FixedAnswers, NewAiDraft, Proposal, ReconExplanation,
};
use ledgerly_core::{CancelToken, Clock, EventSeq, Gstin, Outcome, Paise, Period};
use time::OffsetDateTime;
use time::macros::date;

const NILGIRI: &str = "29ZZZZZ0002Z1ZK";

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn rupees(n: i64) -> Paise {
    Paise::new(n * 100)
}

/// The sample company with an assistant tier and the test provider answering `cause`.
fn company(cause: Option<DifferenceCause>) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let provider = match cause {
        Some(cause) => FixedAnswers::new().with_difference_cause(cause),
        None => FixedAnswers::new(),
    };
    api.attach_assistant(Box::new(provider));
    match api.set_ai_tier(AiTier::Local).unwrap() {
        Outcome::Value(()) => {}
        Outcome::Unsupported(u) => panic!("tier: {u:?}"),
    }
    (dir, api)
}

fn explain(api: &mut Api, doc: &str, supplier: &str) -> ExplainRead {
    api.explain_2b_difference(&gstin(), november(), supplier, doc, &CancelToken::new())
        .unwrap()
}

fn explanation_kinds(api: &Api) -> Vec<AiActivityKind> {
    api.ai_activity()
        .unwrap()
        .into_iter()
        .filter(|e| e.activity.feature == AiFeature::Gstr2bExplanation)
        .map(|e| e.activity.kind)
        .collect()
}

#[test]
fn nilgiri_is_explained_and_its_figures_are_the_engines() {
    let (_d, mut api) = company(Some(DifferenceCause::LineMissingFromVoucher));
    let ExplainRead::Drafted { id, explanation } = explain(&mut api, "NST/1145", NILGIRI) else {
        panic!("drafted");
    };
    assert_eq!(explanation.cause, DifferenceCause::LineMissingFromVoucher);
    assert_eq!(explanation.doc_number, "NST/1145");
    // The draft waits, with no confidence (the provider gives none).
    let draft = api.ai_draft(id).unwrap();
    assert_eq!(draft.feature, AiFeature::Gstr2bExplanation);
    assert!(matches!(draft.proposal, Proposal::ReconExplanation(_)));
    let ExplanationView::Current(figures) = api.explanation_view(&explanation).unwrap() else {
        panic!("current");
    };
    assert_eq!(figures.supplier_name, "Nilgiri Steel Traders");
    assert_eq!(figures.voucher_number.as_deref(), Some("PB/0144"));
    assert_eq!(figures.gaps.taxable, rupees(2_500));
    assert_eq!(figures.gaps.tax, rupees(450));
    assert_eq!(figures.gaps.total, rupees(2_950));
    assert_eq!(figures.portal.total, Some(rupees(120_950)));
    assert_eq!(figures.books.total, Some(rupees(118_000)));
    assert_eq!(figures.cause, DifferenceCause::LineMissingFromVoucher);
}

#[test]
fn a_cause_that_does_not_fit_the_figures_is_refused_and_logged() {
    let (_d, mut api) = company(Some(DifferenceCause::TaxEnteredDifferently));
    let read = explain(&mut api, "NST/1145", NILGIRI);
    let ExplainRead::Failed(reason) = read else {
        panic!("failed: {read:?}");
    };
    assert!(reason.contains("does not fit"), "{reason}");
    assert!(
        api.ai_drafts()
            .unwrap()
            .iter()
            .all(|d| d.feature != AiFeature::Gstr2bExplanation)
    );
    let kinds = explanation_kinds(&api);
    assert_eq!(kinds.len(), 1);
    assert!(
        matches!(&kinds[0], AiActivityKind::ReadFailed { reason } if reason.contains("does not fit"))
    );
}

#[test]
fn a_row_that_does_not_differ_is_not_sent_and_nothing_is_logged() {
    let (_d, mut api) = company(Some(DifferenceCause::CannotTell));
    let read = explain(&mut api, "KP/2231", "29ZZZZZ0001Z1ZL");
    assert!(matches!(read, ExplainRead::NotExplainable(_)), "{read:?}");
    let read = explain(&mut api, "NO/SUCH", NILGIRI);
    assert!(matches!(read, ExplainRead::NotExplainable(_)), "{read:?}");
    assert_eq!(explanation_kinds(&api), Vec::new());
}

#[test]
fn the_feature_switched_off_refuses_before_anything_runs() {
    let (_d, mut api) = company(Some(DifferenceCause::CannotTell));
    api.set_ai_feature(AiFeature::Gstr2bExplanation, false)
        .unwrap();
    let read = explain(&mut api, "NST/1145", NILGIRI);
    assert!(
        matches!(read, ExplainRead::Refused(AiGate::FeatureOff)),
        "{read:?}"
    );
    assert_eq!(explanation_kinds(&api), Vec::new());
}

#[test]
fn a_cancel_before_the_answer_keeps_nothing() {
    let (_d, mut api) = company(Some(DifferenceCause::CannotTell));
    let cancel = CancelToken::new();
    cancel.cancel();
    let read = api
        .explain_2b_difference(&gstin(), november(), NILGIRI, "NST/1145", &cancel)
        .unwrap();
    assert!(matches!(read, ExplainRead::Cancelled), "{read:?}");
    assert!(
        api.ai_drafts()
            .unwrap()
            .iter()
            .all(|d| d.feature != AiFeature::Gstr2bExplanation)
    );
}

fn stored(api: &mut Api, doc: &str, supplier: &str, cause: DifferenceCause) -> ReconExplanation {
    let explanation = ReconExplanation {
        gstin: gstin().as_str().to_owned(),
        period: november(),
        supplier_gstin: supplier.to_owned(),
        doc_number: doc.to_owned(),
        cause,
    };
    api.record_ai_draft(NewAiDraft {
        feature: AiFeature::Gstr2bExplanation,
        provider: FIXED_ANSWERS_NAME.to_owned(),
        model_version: "s21-1".to_owned(),
        prompt_template_version: "cloud-2b-explain-v1".to_owned(),
        input_label: format!("{supplier} {doc}"),
        input_hash: "0".repeat(64),
        proposal: Proposal::ReconExplanation(explanation.clone()),
        confidence_permille: 0,
    })
    .unwrap();
    explanation
}

#[test]
fn an_explanation_whose_row_matches_or_whose_cause_no_longer_fits_is_stale() {
    let (_d, mut api) = company(None);
    let matched = stored(
        &mut api,
        "KP/2231",
        "29ZZZZZ0001Z1ZL",
        DifferenceCause::CannotTell,
    );
    assert!(matches!(
        api.explanation_view(&matched).unwrap(),
        ExplanationView::Stale(_)
    ));
    let unfit = stored(
        &mut api,
        "NST/1145",
        NILGIRI,
        DifferenceCause::TaxEnteredDifferently,
    );
    assert!(matches!(
        api.explanation_view(&unfit).unwrap(),
        ExplanationView::Stale(_)
    ));
}

#[test]
fn accepting_posts_nothing_and_logs_the_decision() {
    let (_d, mut api) = company(Some(DifferenceCause::LineMissingFromVoucher));
    let before = match api.books().unwrap() {
        Outcome::Value(b) => b.vouchers.len(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let ExplainRead::Drafted { id, .. } = explain(&mut api, "NST/1145", NILGIRI) else {
        panic!("drafted");
    };
    assert!(matches!(
        api.accept_2b_explanation(id).unwrap(),
        Outcome::Value(())
    ));
    let after = match api.books().unwrap() {
        Outcome::Value(b) => b.vouchers.len(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(before, after);
    assert!(api.ai_draft(id).is_err(), "the draft is decided");
    let kinds = explanation_kinds(&api);
    assert!(kinds.iter().any(|k| matches!(
        k,
        AiActivityKind::DraftAccepted { draft, voucher: None, .. } if *draft == id
    )));
}

#[test]
fn a_stale_explanation_cannot_be_accepted_and_a_voucher_draft_is_not_an_explanation() {
    let (_d, mut api) = company(None);
    let _ = stored(
        &mut api,
        "KP/2231",
        "29ZZZZZ0001Z1ZL",
        DifferenceCause::CannotTell,
    );
    let id = api
        .ai_drafts()
        .unwrap()
        .iter()
        .find(|d| d.feature == AiFeature::Gstr2bExplanation)
        .unwrap()
        .id;
    assert!(matches!(
        api.accept_2b_explanation(id).unwrap(),
        Outcome::Unsupported(_)
    ));
    assert!(api.ai_draft(id).is_ok(), "the draft stays open");
    let missing: EventSeq = EventSeq(u64::MAX);
    assert!(api.accept_2b_explanation(missing).is_err());
}
