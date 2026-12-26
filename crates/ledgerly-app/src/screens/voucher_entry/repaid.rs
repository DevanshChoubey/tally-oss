//! A sum a party paid back of an advance, and the year's limits (round s111).
//!
//! The Acts do not say whether it still counts (`ledgerly_api::tds::voucher`), so where a voucher's
//! TDS turns on it the TDS card (Alt+T) shows the tax both ways and the person picks one; the answer
//! is kept with the voucher. A receipt of such a sum says beforehand that the question will come.

use std::collections::BTreeMap;

use egui::Ui;
use ledgerly_api::tds::rules::PaidBack;
use ledgerly_api::tds::voucher::{ADVANCE_REPAID_KEY, PaidBackQuestion, paid_back_text};
use ledgerly_core::Paise;
use ledgerly_model::Voucher;

use super::kind::EntryKind;
use super::state::VoucherEntryScreen;
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::format::amount;
use crate::ui::note::{NoteKind, note};
use crate::ui::{para, para_text, tokens};
use crate::worker::ApiWorker;

/// The answer in words.
pub(super) fn said_text(tr: &Tr, said: PaidBack) -> String {
    tr.t(match said {
        PaidBack::Counted => "voucher.repaid.counted",
        PaidBack::LeftOut => "voucher.repaid.left_out",
    })
}

/// The extra fields an invoice keeps for `answer`.
pub(crate) fn extra(answer: Option<PaidBack>) -> BTreeMap<String, String> {
    answer
        .map(|said| {
            (
                ADVANCE_REPAID_KEY.to_owned(),
                paid_back_text(said).to_owned(),
            )
        })
        .into_iter()
        .collect()
}

/// Puts `answer` on `v`, or takes an older one off.
pub(crate) fn mark(v: &mut Voucher, answer: Option<PaidBack>) {
    match answer {
        Some(said) => {
            v.rare.extra.insert(
                ADVANCE_REPAID_KEY.to_owned(),
                paid_back_text(said).to_owned(),
            );
        }
        None => {
            v.rare.extra.remove(ADVANCE_REPAID_KEY);
        }
    }
}

/// The question, with the tax each way. `answer` is the voucher's own; until it has one the answer
/// of the party's earlier vouchers shows.
pub(super) fn draw_question(
    ui: &mut Ui,
    tr: &Tr,
    question: &PaidBackQuestion,
    answer: &mut Option<PaidBack>,
) {
    let t = tokens(ui);
    ui.add_space(8.0);
    let _asked = para(ui, &tr.t("voucher.repaid.question"), TEXT_BODY, t.text);
    let mut picked = answer.or(question.said);
    for (said, tax) in [
        (PaidBack::Counted, question.counted),
        (PaidBack::LeftOut, question.left_out),
    ] {
        let words = said_text(tr, said);
        let label = match tax {
            Some(tax) => tr.tf(
                "voucher.repaid.with_tax",
                &[("answer", &words), ("tax", &amount(tax))],
            ),
            None => words,
        };
        if ui
            .radio_value(
                &mut picked,
                Some(said),
                para_text(&label, TEXT_BODY, t.text),
            )
            .clicked()
        {
            *answer = Some(said);
        }
    }
    let _help = para(ui, &tr.t("voucher.repaid.help"), TEXT_META, t.text_2);
}

/// Whether the receipt being typed pays back an advance whose TDS was worked out.
#[derive(Default)]
pub(crate) struct RepaidNote {
    asked: Option<Voucher>,
    call: Latest<bool>,
    shows: bool,
}

impl RepaidNote {
    /// Asks the engine about `receipt` when it or the books changed; `None` when the draft is no
    /// such receipt. `true` while a call is out.
    fn drive(&mut self, worker: &ApiWorker, receipt: Option<Voucher>) -> bool {
        if let Some(done) = self.call.poll() {
            self.shows = matches!(done, Done::Ready(true));
        }
        let Some(receipt) = receipt else {
            *self = Self::default();
            return false;
        };
        if !self.call.is_pending()
            && (self.asked.as_ref() != Some(&receipt) || self.call.is_stale())
        {
            self.asked = Some(receipt.clone());
            self.call.start(worker, move |api| {
                api.pays_back_an_advance(&receipt).unwrap_or(false)
            });
        }
        self.call.is_pending()
    }
}

impl VoucherEntryScreen {
    /// Asks the engine whether the receipt `draft` pays back an advance; `true` while a call is out.
    pub(super) fn drive_repaid(&mut self, worker: &ApiWorker, draft: Option<Voucher>) -> bool {
        let receipt =
            draft.filter(|_| self.draft.kind == EntryKind::Receipt && self.tds_card.tds_on());
        self.repaid_note.drive(worker, receipt)
    }

    /// The warning under a receipt that pays back an advance.
    pub(super) fn draw_repaid_note(&self, ui: &mut Ui) {
        if self.repaid_note.shows {
            note(ui, NoteKind::Warn, &self.tr.t("voucher.repaid.receipt"));
        }
    }

    /// The warning, taken as the receipt is saved, to be shown beside what the save says.
    pub(super) fn take_repaid_warning(&mut self) -> Option<String> {
        std::mem::take(&mut self.repaid_note)
            .shows
            .then(|| self.tr.t("voucher.repaid.receipt"))
    }

    /// Says whether a sum the party paid back of an advance counts towards the year's limits.
    pub fn set_paid_back(&mut self, said: PaidBack) {
        self.paid_back = Some(said);
    }

    /// The tax each way, while the open TDS card asks about a sum paid back.
    #[must_use]
    pub fn paid_back_taxes(&self) -> Option<(Option<Paise>, Option<Paise>)> {
        let q = self.tds_card.question()?;
        Some((q.counted, q.left_out))
    }
}
