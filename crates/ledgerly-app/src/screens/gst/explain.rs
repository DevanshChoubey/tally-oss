//! The assistant's explanation of a 2B value difference, on the 2B and IMS tab (mock states
//! `ai.gst.recon-explain` and `ai.gst.recon-explain-asking`; coordinator decision 2026-11-27).
//!
//! X on a record whose value differs asks the assistant, through `Api::explain_2b_difference`, to
//! name one cause from a fixed list. The card then shows `Api::explanation_view`: the engine's
//! figures, recomputed, in sentences that are templates. Nothing the provider wrote is drawn: it
//! returns a cause with no payload, so no number of its own can reach the screen. Ctrl+A records
//! that the person agrees and Alt+D rejects; neither changes the books. Esc closes the card, or
//! stops a question still running, which then keeps nothing.

use egui::{RichText, Ui};
use ledgerly_api::{
    AiGate, Api, DifferenceCause, ExplainRead, ExplanationFigures, ExplanationView,
};
use ledgerly_core::{CancelToken, EventSeq, Gstin, Outcome, Paise, Period};

use super::amount_cell;
use crate::AiTier;
use crate::i18n::{Tr, lit};
use crate::screens::wire::{Done, Latest};
use crate::theme::{SPACE_3, TEXT_BODY, TEXT_META};
use crate::ui::button::{ButtonKind, button};
use crate::ui::chip::chip;
use crate::ui::conf::{Confidence, conf};
use crate::ui::icon::{Icon, icon};
use crate::ui::note::{NoteKind, note};
use crate::ui::prop::{Prop, PropAction};
use crate::ui::prov::{ProvKind, prov};
use crate::ui::{para, tokens};
use crate::worker::ApiWorker;

/// The 2B record an explanation is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Target {
    /// The supplier's GSTIN.
    pub supplier: Gstin,
    /// The supplier's document number.
    pub doc: String,
}

/// What asking brought back from the worker.
#[derive(Debug)]
enum Asked {
    /// A stored explanation and how it stands now.
    Card(EventSeq, ExplanationView),
    /// Why nothing was asked or nothing came of it, in the person's words.
    Said(String),
    /// The person stopped the question; nothing was kept.
    Cancelled,
}

/// The card on show.
#[derive(Debug)]
pub(super) struct Card {
    /// The record it explains.
    pub target: Target,
    /// The stored draft.
    id: EventSeq,
    /// The engine's figures, or why it is stale.
    view: ExplanationView,
}

/// The explanation's state on the screen.
#[derive(Debug, Default)]
pub(super) struct Explain {
    /// A question waiting for the worker.
    want: Option<(Gstin, Period, Target)>,
    /// The record being asked about, while the question runs.
    asking: Option<Target>,
    /// Stops the running question.
    cancel: Option<CancelToken>,
    ask: Latest<Asked>,
    card: Option<Card>,
    /// A decision waiting for the worker: the draft and whether it is accepted.
    decide_want: Option<(EventSeq, bool)>,
    decide: Latest<Result<Outcome<()>, String>>,
    /// What the screen should say next, taken by the screen.
    said: Option<String>,
}

impl Explain {
    /// Asks about `target` of `gstin`'s return for `period` on the next tick.
    pub(super) fn request(&mut self, gstin: Gstin, period: Period, target: Target) {
        self.card = None;
        self.want = Some((gstin, period, target));
    }

    /// Whether a question waits or runs, or a card is on show.
    pub(super) fn is_open(&self) -> bool {
        self.want.is_some() || self.asking.is_some() || self.card.is_some()
    }

    /// Whether a question waits for the worker or runs on it.
    pub(super) fn is_asking(&self) -> bool {
        self.want.is_some() || self.asking.is_some()
    }

    /// The record asked about, while the question runs.
    pub(super) fn asking(&self) -> Option<&Target> {
        self.want
            .as_ref()
            .map(|(_, _, t)| t)
            .or(self.asking.as_ref())
    }

    /// The card on show.
    pub(super) fn card(&self) -> Option<&Card> {
        self.card.as_ref()
    }

    /// Esc: stops a running question (its answer is not kept) or closes the card (the draft
    /// stays open in Review).
    pub(super) fn close(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        if self.is_asking() {
            self.said = Some(lit("Stopped. No explanation was kept."));
        }
        self.want = None;
        self.asking = None;
        self.ask = Latest::default();
        self.card = None;
    }

    /// Accepts (`true`) or rejects the card on show, on the next tick.
    pub(super) fn decide(&mut self, accept: bool) {
        if let Some(card) = &self.card {
            self.decide_want = Some((card.id, accept));
        }
    }

    /// What the screen should say, once.
    pub(super) fn take_said(&mut self) -> Option<String> {
        self.said.take()
    }

    /// Whether the worker has something of the explanation's to finish.
    pub(super) fn is_busy(&self) -> bool {
        self.is_asking() || self.decide_want.is_some() || self.decide.is_pending()
    }

    /// Shows a finished answer or decision, then starts what waits on `worker`.
    pub(super) fn tick(&mut self, worker: Option<&ApiWorker>) {
        match self.ask.poll() {
            Some(Done::Ready(asked)) => {
                let target = self.asking.take();
                self.cancel = None;
                match (asked, target) {
                    (Asked::Card(id, view), Some(target)) => {
                        self.card = Some(Card { target, id, view });
                    }
                    (Asked::Card(..), None) | (Asked::Cancelled, _) => {}
                    (Asked::Said(text), _) => self.said = Some(text),
                }
            }
            Some(Done::Lost) => {
                self.asking = None;
                self.said = Some(lit("The background worker stopped; nothing was asked."));
            }
            None => {}
        }
        match self.decide.poll() {
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                self.said = Some(crate::screens::wire::unsupported_text(&u));
            }
            Some(Done::Ready(Err(e))) => self.said = Some(e),
            Some(Done::Lost) => {
                self.said = Some(lit("The background worker stopped; nothing was recorded."));
            }
            Some(Done::Ready(Ok(Outcome::Value(())))) | None => {}
        }
        let Some(worker) = worker else {
            return;
        };
        if let Some((gstin, period, target)) = self.want.take() {
            let cancel = CancelToken::new();
            self.cancel = Some(cancel.clone());
            let (supplier, doc) = (target.supplier.as_str().to_owned(), target.doc.clone());
            self.asking = Some(target);
            self.ask.start(worker, move |api| {
                ask(api, &gstin, period, &supplier, &doc, &cancel)
            });
        }
        if let Some((id, accept)) = self.decide_want.take() {
            self.card = None;
            self.said = Some(if accept {
                lit("Explanation accepted. Nothing changed in the books.")
            } else {
                lit("Explanation dismissed. Nothing changed.")
            });
            self.decide.start(worker, move |api| {
                if accept {
                    api.accept_2b_explanation(id).map_err(|e| e.to_string())
                } else {
                    api.reject_ai_draft(id, None)
                        .map(Outcome::Value)
                        .map_err(|e| e.to_string())
                }
            });
        }
    }
}

/// Asks, then reads back how the stored explanation stands.
fn ask(
    api: &mut Api,
    gstin: &Gstin,
    period: Period,
    supplier: &str,
    doc: &str,
    cancel: &CancelToken,
) -> Asked {
    match api.explain_2b_difference(gstin, period, supplier, doc, cancel) {
        Ok(ExplainRead::Drafted { id, explanation }) => match api.explanation_view(&explanation) {
            Ok(view) => Asked::Card(id, view),
            Err(e) => Asked::Said(e.to_string()),
        },
        Ok(ExplainRead::Refused(gate)) => Asked::Said(gate_words(&gate)),
        Ok(ExplainRead::NotExplainable(reason)) => Asked::Said(format!(
            "{} {}.",
            lit("Nothing to explain:"),
            crate::i18n::unstopped(&reason)
        )),
        Ok(ExplainRead::Failed(reason)) => Asked::Said(format!(
            "{} {}.",
            lit("The assistant gave no usable cause:"),
            crate::i18n::unstopped(&reason)
        )),
        Ok(ExplainRead::Cancelled) => Asked::Cancelled,
        Err(e) => Asked::Said(e.to_string()),
    }
}

/// Why the gate refused, in the person's words.
fn gate_words(gate: &AiGate) -> String {
    match gate {
        AiGate::NotChosen | AiGate::Off => {
            lit("The assistant is off. Choose it in AI and privacy.")
        }
        AiGate::FeatureOff => lit("2B explanations are switched off in AI and privacy."),
        AiGate::NotInstalled(reason) => {
            format!(
                "{} {}.",
                lit("No local model can run:"),
                crate::i18n::unstopped(reason)
            )
        }
        AiGate::NotConfigured(reason) => {
            format!(
                "{} {}.",
                lit("The cloud provider is not set up:"),
                crate::i18n::unstopped(reason)
            )
        }
        AiGate::Ready(_) => lit("The assistant gave no answer."),
    }
}

/// `p` without its sign, as the sentences state the direction in words.
fn size(p: Paise) -> String {
    amount_cell(Some(Paise::new(p.get().saturating_abs())))
}

/// The voucher named in the sentences.
fn voucher_words(figures: &ExplanationFigures) -> String {
    figures
        .voucher_number
        .clone()
        .unwrap_or_else(|| lit("the purchase voucher"))
}

/// The first sentence: which way the record differs and by how much, every amount the engine's.
pub(super) fn difference_sentence(figures: &ExplanationFigures, tr: &Tr) -> String {
    let g = &figures.gaps;
    let way = |p: Paise| {
        if p.get() > 0 {
            tr.t("gst.explain.higher")
        } else {
            tr.t("gst.explain.lower")
        }
    };
    let part = |key_same: &str, key_by: &str, key_other: &str, gap: Paise| {
        if gap.get() == 0 {
            tr.t(key_same)
        } else if gap.get().signum() == g.total.get().signum() {
            tr.tf(key_by, &[("amount", &size(gap))])
        } else {
            tr.tf(key_other, &[("way", &way(gap)), ("amount", &size(gap))])
        }
    };
    let taxable = part(
        "gst.explain.taxable_same",
        "gst.explain.taxable_by",
        "gst.explain.taxable_other",
        g.taxable,
    );
    let tax = part(
        "gst.explain.tax_same",
        "gst.explain.tax_by",
        "gst.explain.tax_other",
        g.tax,
    );
    if g.total.get() == 0 {
        tr.tf(
            "gst.explain.total_same",
            &[("taxable", &taxable), ("tax", &tax)],
        )
    } else {
        tr.tf(
            "gst.explain.difference",
            &[
                ("way", &way(g.total)),
                ("total", &size(g.total)),
                ("taxable", &taxable),
                ("tax", &tax),
            ],
        )
    }
}

/// The cause sentence, a template per cause.
pub(super) fn cause_sentence(figures: &ExplanationFigures, tr: &Tr) -> String {
    let voucher = voucher_words(figures);
    let key = match figures.cause {
        DifferenceCause::LineMissingFromVoucher => "gst.explain.cause.line_missing_from_voucher",
        DifferenceCause::LineMissingFromInvoice => "gst.explain.cause.line_missing_from_invoice",
        DifferenceCause::TaxEnteredDifferently => "gst.explain.cause.tax_entered_differently",
        DifferenceCause::TaxableEnteredDifferently => {
            "gst.explain.cause.taxable_entered_differently"
        }
        DifferenceCause::CannotTell => "gst.explain.cause.cannot_tell",
    };
    tr.tf(key, &[("voucher", &voucher)])
}

/// Why the cause fits, as the engine checked it.
fn fit_words(cause: DifferenceCause, tr: &Tr) -> String {
    tr.t(match cause {
        DifferenceCause::LineMissingFromVoucher => "gst.explain.fit.line_missing_from_voucher",
        DifferenceCause::LineMissingFromInvoice => "gst.explain.fit.line_missing_from_invoice",
        DifferenceCause::TaxEnteredDifferently => "gst.explain.fit.tax_entered_differently",
        DifferenceCause::TaxableEnteredDifferently => "gst.explain.fit.taxable_entered_differently",
        DifferenceCause::CannotTell => "gst.explain.fit.cannot_tell",
    })
}

/// The side card while the question runs: the record, and Esc to stop.
pub(super) fn draw_asking(ui: &mut Ui, target: &Target, tier: Option<AiTier>, tr: &Tr) {
    let t = tokens(ui);
    crate::ui::card::card(ui, |ui| {
        ui.horizontal(|ui| {
            icon(ui, Icon::Spark, t.ai_ink);
            ui.label(RichText::new(lit("Explaining")).strong());
            let _ = chip(ui, &target.doc);
        });
        ui.add_space(SPACE_3);
        let line = tr.tf(
            "gst.explain.asking",
            &[("place", &place_words(tier)), ("doc", &target.doc)],
        );
        para(ui, &line, TEXT_BODY, t.text_2);
        ui.add_space(SPACE_3);
        para(
            ui,
            &lit("Only which way each figure differs is sent: no amount, name or number."),
            TEXT_META,
            t.text_3,
        );
        ui.add_space(SPACE_3);
        let _ = button(ui, &lit("Stop"), Some("Esc"), ButtonKind::Secondary);
    });
}

/// Where the question goes, in words.
fn place_words(tier: Option<AiTier>) -> String {
    match tier {
        Some(AiTier::Cloud) => lit("Your cloud provider"),
        Some(AiTier::Local | AiTier::Off) | None => lit("This computer"),
    }
}

/// The proposal card. Returns the action taken this frame.
pub(super) fn draw_card(
    ui: &mut Ui,
    card: &Card,
    tier: Option<AiTier>,
    keys_free: bool,
    tr: &Tr,
) -> Option<PropAction> {
    let why = lit("Low: the assistant gives no confidence");
    let (accept, reject) = (lit("Accept"), lit("Reject"));
    let stale = match &card.view {
        ExplanationView::Stale(reason) => Some(tr.tf("gst.explain.stale", &[("reason", reason)])),
        ExplanationView::Current(_) => None,
    };
    let edit = String::new();
    Prop::new(&why)
        .labels(&accept, &edit, &reject)
        .without_edit()
        .accept(stale.is_none(), stale.as_deref())
        .handles_keys(keys_free)
        .show(
            ui,
            |ui| {
                ui.label(RichText::new(lit("Explanation")).strong());
                ui.label(RichText::new(lit("suggested by the 2B assistant")).size(TEXT_META));
                ui.end_row();
                let _ = chip(
                    ui,
                    &tr.tf("gst.explain.record", &[("doc", &card.target.doc)]),
                );
                if let ExplanationView::Current(f) = &card.view
                    && let Some(number) = &f.voucher_number
                {
                    let _ = chip(ui, number);
                }
                // A row of its own, as the mock's head: chips do not wrap inside a row, so four
                // on one row would widen the card past its column.
                ui.end_row();
                let _ = chip(ui, &place_words(tier));
                let _ = conf(ui, Confidence::Low, tr);
            },
            |ui| body(ui, card, tr),
            |ui| checks(ui, card, tr),
        )
}

fn body(ui: &mut Ui, card: &Card, tr: &Tr) {
    let t = tokens(ui);
    match &card.view {
        ExplanationView::Current(f) => {
            para(ui, &difference_sentence(f, tr), TEXT_BODY, t.text);
            ui.add_space(SPACE_3);
            para(ui, &cause_sentence(f, tr), TEXT_BODY, t.text);
            ui.add_space(SPACE_3);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(lit(
                        "The cause is the assistant's, chosen from a fixed list; the figures are the engine's and the sentences are templates.",
                    ))
                    .size(TEXT_META)
                    .color(t.text_3),
                );
                let _ = prov(ui, ProvKind::Engine);
            });
        }
        ExplanationView::Stale(reason) => {
            note(
                ui,
                NoteKind::Warn,
                &tr.tf("gst.explain.stale", &[("reason", reason)]),
            );
        }
    }
}

fn checks(ui: &mut Ui, card: &Card, tr: &Tr) {
    let ExplanationView::Current(f) = &card.view else {
        return;
    };
    let t = tokens(ui);
    let voucher = voucher_words(f);
    let lines = [
        (
            Icon::Check,
            t.ok,
            tr.tf(
                "gst.explain.check.fits",
                &[("fit", &fit_words(f.cause, tr))],
            ),
        ),
        (
            Icon::Info,
            t.text_2,
            tr.tf(
                "gst.explain.check.nothing_changes",
                &[("voucher", &voucher)],
            ),
        ),
        (
            Icon::Info,
            t.text_2,
            tr.tf("gst.explain.check.ims", &[("doc", &f.doc_number)]),
        ),
    ];
    for (which, color, text) in lines {
        ui.horizontal_wrapped(|ui| {
            icon(ui, which, color);
            ui.label(RichText::new(text).size(TEXT_META).color(color));
        });
    }
}
