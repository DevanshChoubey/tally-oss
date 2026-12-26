//! The input credit part of the Journal's Stat Adjustment card (round s93; mock states
//! `journal.itc-reversal`, `journal.itc-reclaim` and `journal.itc-reclaim-refused`).
//!
//! The user picks the nature (reversal or reclaim of input credit), the reason, the ledger on the
//! other side, an amount per tax head and, where a head has several tax ledgers, the ledger. The
//! engine answers with the amount left to reclaim on the journal's date
//! ([`ledgerly_api::Api::itc_adjustment_room`]) and the draft journal
//! ([`ledgerly_api::Api::itc_adjustment_draft`]); a reclaim that is too large comes back as the
//! engine's refusal. The screen adds nothing up: it types the amounts and shows the answers.

use egui::Ui;

use ledgerly_api::{
    AdjustmentKind, AdjustmentReason, Api, Gstr3bTaxAmounts, HeadLedgers, ItcAdjustmentDraft,
    RcmHead, SaveVerdict,
};
use ledgerly_core::{Date, Gstin, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::{Masters, TaxLedgerKind, Voucher};

use super::amount::eval_amount;
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::format::amount;
use crate::ui::{para, para_text, tokens};
use crate::worker::ApiWorker;

/// What the engine was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItcAsk {
    date: Date,
    skip: Option<VoucherId>,
    kind: AdjustmentKind,
    reason: AdjustmentReason,
    amounts: Gstr3bTaxAmounts,
    other: Option<LedgerId>,
    ledgers: HeadLedgers,
    /// The GSTIN chosen on the voucher, for a company with several.
    gstin: Option<Gstin>,
}

/// What the engine answered.
#[derive(Debug, Clone)]
pub(crate) struct ItcAnswer {
    /// The amount left to reclaim on the date, or why it is not known.
    room: Result<Gstr3bTaxAmounts, String>,
    /// The journal to fill in.
    draft: Option<Voucher>,
    /// Why there is no journal, or why saving it would be refused.
    refusal: Option<String>,
}

/// The card's state.
pub(crate) struct ItcCard {
    pub(crate) kind: AdjustmentKind,
    reason: AdjustmentReason,
    other: Option<LedgerId>,
    amounts: [String; 4],
    ledgers: HeadLedgers,
    asked: Option<ItcAsk>,
    call: Latest<ItcAnswer>,
    answer: Option<ItcAnswer>,
    bad_amount: bool,
}

impl Default for ItcCard {
    fn default() -> Self {
        Self {
            kind: AdjustmentKind::Reversal,
            reason: AdjustmentReason::SupplierUnpaid,
            other: None,
            amounts: Default::default(),
            ledgers: HeadLedgers::default(),
            asked: None,
            call: Latest::default(),
            answer: None,
            bad_amount: false,
        }
    }
}

const HEADS: [(RcmHead, &str); 4] = [
    (RcmHead::Integrated, "voucher.rcm.head_igst"),
    (RcmHead::Central, "voucher.rcm.head_cgst"),
    (RcmHead::StateUt, "voucher.rcm.head_state"),
    (RcmHead::Cess, "voucher.rcm.head_cess"),
];

fn head_kinds(head: RcmHead) -> &'static [TaxLedgerKind] {
    match head {
        RcmHead::Integrated => &[TaxLedgerKind::Igst],
        RcmHead::Central => &[TaxLedgerKind::Cgst],
        RcmHead::StateUt => &[TaxLedgerKind::Sgst, TaxLedgerKind::Utgst],
        RcmHead::Cess => &[TaxLedgerKind::Cess],
    }
}

fn reason_key(reason: AdjustmentReason) -> &'static str {
    match reason {
        AdjustmentReason::NotReceived => "voucher.itc.reason_not_received",
        AdjustmentReason::SupplierUnpaid => "voucher.itc.reason_supplier_unpaid",
        AdjustmentReason::Other => "voucher.itc.reason_other",
        AdjustmentReason::Rule42Monthly => "voucher.itc.reason_rule42_monthly",
        AdjustmentReason::Rule42Excess => "voucher.itc.reason_rule42_excess",
        AdjustmentReason::Rule42Reclaim => "voucher.itc.reason_rule42_reclaim",
    }
}

fn amounts_of(heads: [Paise; 4]) -> Gstr3bTaxAmounts {
    let [integrated, central, state_ut, cess] = heads;
    Gstr3bTaxAmounts {
        integrated,
        central,
        state_ut,
        cess,
    }
}

fn ask(api: &mut Api, q: &ItcAsk) -> ItcAnswer {
    let room =
        match api.itc_adjustment_room_of(q.gstin.as_ref(), q.date, q.skip, q.reason.is_rule_42()) {
            Ok(Outcome::Value(r)) => Ok(r),
            Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
            Err(e) => Err(e.to_string()),
        };
    let none = q.amounts == Gstr3bTaxAmounts::default();
    let (Some(other), false) = (q.other, none) else {
        return ItcAnswer {
            room,
            draft: None,
            refusal: None,
        };
    };
    let wanted = ItcAdjustmentDraft {
        date: q.date,
        kind: q.kind,
        reason: q.reason,
        amounts: q.amounts,
        other,
        tax_ledgers: q.ledgers,
    };
    let drafted = api.itc_adjustment_draft_of(q.gstin.as_ref(), &wanted);
    let (draft, mut refusal) = match drafted {
        Ok(Outcome::Value(v)) => (Some(v), None),
        Ok(Outcome::Unsupported(u)) => (None, Some(unsupported_text(&u))),
        Err(e) => (None, Some(e.to_string())),
    };
    if let Some(v) = &draft {
        refusal = match api.save_check(v) {
            Ok(check) => match check.verdict {
                SaveVerdict::Saveable => None,
                SaveVerdict::Refused(why) => Some(why),
                SaveVerdict::Unsupported(u) => Some(unsupported_text(&u)),
            },
            Err(e) => Some(e.to_string()),
        };
    }
    ItcAnswer {
        room,
        draft,
        refusal,
    }
}

impl ItcCard {
    /// Makes `kind` the card's kind; a reason that does not go with it is replaced by the first
    /// reason that does.
    pub(crate) fn set_kind(&mut self, kind: AdjustmentKind) {
        self.kind = kind;
        if !self.reason.fits(kind)
            && let Some(first) = AdjustmentReason::offered(kind).first()
        {
            self.reason = *first;
        }
    }

    /// A card for the kind of an adjustment being altered; `rule_42` when its reason is one of
    /// Rule 42, whose reclaims are set against the Rule 42 reversals only.
    pub(crate) fn for_alteration(kind: AdjustmentKind, rule_42: bool) -> Self {
        let mut card = Self::for_kind(kind);
        if rule_42 {
            card.reason = match kind {
                AdjustmentKind::Reversal => AdjustmentReason::Rule42Monthly,
                AdjustmentKind::Reclaim => AdjustmentReason::Rule42Reclaim,
            };
        }
        card
    }

    /// A card for the kind of an adjustment being altered.
    pub(crate) fn for_kind(kind: AdjustmentKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    /// Asks the engine, while the card is open, whenever what it was asked changes or the books
    /// change. `true` while a call is out. `skip` is the journal being altered, left out of the
    /// amount left, and `gstin` the one chosen on the voucher.
    pub(crate) fn drive(
        &mut self,
        worker: &ApiWorker,
        date: Option<Date>,
        (skip, gstin): (Option<VoucherId>, Option<&Gstin>),
        open: bool,
    ) -> bool {
        if let Some(done) = self.call.poll() {
            self.answer = match done {
                Done::Ready(a) => Some(a),
                Done::Lost => None,
            };
        }
        let wanted = date.filter(|_| open).map(|date| ItcAsk {
            gstin: gstin.cloned(),
            ..self.question(date, skip)
        });
        if wanted != self.asked {
            self.answer = None;
        }
        let again = wanted.is_some() && (self.answer.is_none() || self.call.is_stale());
        if again && !self.call.is_pending() {
            self.asked.clone_from(&wanted);
            if let Some(q) = wanted {
                self.call.start(worker, move |api| ask(api, &q));
            }
        }
        self.call.is_pending()
    }

    fn question(&mut self, date: Date, skip: Option<VoucherId>) -> ItcAsk {
        let mut parsed = [Paise::ZERO; 4];
        self.bad_amount = false;
        for (slot, text) in parsed.iter_mut().zip(&self.amounts) {
            if text.trim().is_empty() {
                continue;
            }
            match eval_amount(text) {
                Ok(p) => *slot = p,
                Err(_) => self.bad_amount = true,
            }
        }
        let amounts = if self.bad_amount {
            Gstr3bTaxAmounts::default()
        } else {
            amounts_of(parsed)
        };
        ItcAsk {
            date,
            skip,
            kind: self.kind,
            reason: self.reason,
            amounts,
            other: self.other,
            ledgers: self.ledgers,
            gstin: None,
        }
    }

    /// The journal to fill in, when the engine has one it would save.
    pub(crate) fn fillable(&self) -> Option<&Voucher> {
        let answer = self.answer.as_ref()?;
        answer.draft.as_ref().filter(|_| answer.refusal.is_none())
    }

    /// Draws the inputs and the engine's answers; `true` when Fill the lines was clicked.
    /// `altering` shows the amount left only: the lines are edited on the journal itself.
    pub(crate) fn draw(&mut self, ui: &mut Ui, tr: &Tr, masters: &Masters, altering: bool) -> bool {
        if !altering {
            self.draw_inputs(ui, tr, masters);
        }
        let t = tokens(ui);
        if self.bad_amount {
            crate::ui::note::note(
                ui,
                crate::ui::note::NoteKind::Warn,
                &tr.t("voucher.itc.bad_amount"),
            );
        }
        let Some(answer) = &self.answer else {
            let _wait = para(ui, &tr.t("voucher.rcm.working"), TEXT_META, t.text_3);
            return false;
        };
        match &answer.room {
            Ok(room) => {
                let words = HEADS
                    .iter()
                    .map(|(head, key)| format!("{} {}", tr.t(key), amount(room_of(room, *head))))
                    .collect::<Vec<_>>()
                    .join(", ");
                let line = tr.tf("voucher.itc.room", &[("room", &words)]);
                let _room = para(ui, &line, TEXT_BODY, t.text);
            }
            Err(why) => {
                crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
            }
        }
        if let Some(why) = &answer.refusal {
            crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
        }
        if altering || self.fillable().is_none() {
            return false;
        }
        let _help = para(ui, &tr.t("voucher.itc.fill_help"), TEXT_META, t.text_2);
        ui.button(tr.t("voucher.rcm.fill")).clicked()
    }
}

fn room_of(room: &Gstr3bTaxAmounts, head: RcmHead) -> Paise {
    match head {
        RcmHead::Integrated => room.integrated,
        RcmHead::Central => room.central,
        RcmHead::StateUt => room.state_ut,
        RcmHead::Cess => room.cess,
    }
}

impl ItcCard {
    fn draw_inputs(&mut self, ui: &mut Ui, tr: &Tr, masters: &Masters) {
        let colour = tokens(ui).text_2;
        ui.horizontal(|ui| {
            ui.label(para_text(&tr.t("voucher.itc.reason"), TEXT_BODY, colour));
            egui::ComboBox::from_id_salt("voucher-itc-reason")
                .selected_text(tr.t(reason_key(self.reason)))
                .show_ui(ui, |ui| {
                    for reason in AdjustmentReason::offered(self.kind) {
                        let chosen = self.reason == reason;
                        if ui
                            .selectable_label(chosen, tr.t(reason_key(reason)))
                            .clicked()
                        {
                            self.reason = reason;
                        }
                    }
                });
        });
        self.draw_other(ui, tr, masters, colour);
        self.draw_amounts(ui, tr, masters, colour);
    }

    fn draw_other(&mut self, ui: &mut Ui, tr: &Tr, masters: &Masters, colour: egui::Color32) {
        let mut names: Vec<(&str, LedgerId)> = masters
            .ledgers
            .values()
            .filter(|ledger| ledger.tax.is_none())
            .map(|ledger| (ledger.name.as_str(), ledger.id))
            .collect();
        names.sort();
        let shown = names
            .iter()
            .find(|(_, id)| Some(*id) == self.other)
            .map_or_else(
                || tr.t("invoice.taxledger.choose"),
                |(name, _)| (*name).to_owned(),
            );
        ui.horizontal(|ui| {
            ui.label(para_text(&tr.t("voucher.itc.other"), TEXT_BODY, colour));
            egui::ComboBox::from_id_salt("voucher-itc-other")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (name, id) in &names {
                        if ui
                            .selectable_label(Some(*id) == self.other, *name)
                            .clicked()
                        {
                            self.other = Some(*id);
                        }
                    }
                });
        });
    }

    fn draw_amounts(&mut self, ui: &mut Ui, tr: &Tr, masters: &Masters, colour: egui::Color32) {
        egui::Grid::new("voucher-itc-amounts")
            .num_columns(3)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                for ((head, key), text) in HEADS.iter().zip(self.amounts.iter_mut()) {
                    ui.label(para_text(&tr.t(key), TEXT_BODY, colour));
                    // A grid gives a cell its smallest width (40 points) unless the size is stated.
                    let size = egui::vec2(120.0, ui.spacing().interact_size.y);
                    ui.add_sized(size, egui::TextEdit::singleline(text).id_salt(*key));
                    let mut candidates: Vec<(&str, LedgerId)> = masters
                        .ledgers
                        .values()
                        .filter(|ledger| {
                            ledger
                                .tax
                                .is_some_and(|tax| head_kinds(*head).contains(&tax.kind))
                        })
                        .map(|ledger| (ledger.name.as_str(), ledger.id))
                        .collect();
                    candidates.sort();
                    if candidates.len() > 1 {
                        let chosen = self.ledgers.of(*head);
                        let shown = candidates
                            .iter()
                            .find(|(_, id)| Some(*id) == chosen)
                            .map_or_else(
                                || tr.t("invoice.taxledger.choose"),
                                |(name, _)| (*name).to_owned(),
                            );
                        egui::ComboBox::from_id_salt(("voucher-itc-ledger", key))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (name, id) in &candidates {
                                    if ui.selectable_label(Some(*id) == chosen, *name).clicked() {
                                        self.ledgers = self.ledgers.with(*head, Some(*id));
                                    }
                                }
                            });
                    }
                    ui.end_row();
                }
            });
    }
}
