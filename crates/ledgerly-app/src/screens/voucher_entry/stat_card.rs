//! Alt+J on the Journal screen: the Stat Adjustment that raises the reverse-charge tax in the books
//! (mock `journal.rcm-adjust`, `journal.rcm-adjust-filled`, `journal.rcm-adjust-refused`). The card
//! shows what [`ledgerly_api::Api::rcm_journal`] answers for the month of the voucher's date: the
//! tax of GSTR-3B table 3.1(d) per head, what marked journals already raise and what is left. Fill
//! the lines puts the engine's draft in the journal and remembers its mark, which the saved voucher
//! carries. Every figure is the engine's; the screen adds nothing up.

use std::cell::Cell;

use egui::Ui;

use ledgerly_api::{
    ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY, RCM_ADJUSTMENT_KEY, RcmJournal,
    RcmLedgerQuestion, RcmLedgers, RcmSide,
};
use ledgerly_core::{Date, Gstin, Month, Outcome, Paise, VoucherId};
use ledgerly_model::Masters;

use super::draft::{DraftRow, LedgerRef};
use super::itc_card::ItcCard;
use super::state::VoucherEntryScreen;
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::format::{amount, month_name_in};
use crate::ui::{bold_font, para, para_text, tokens};
use crate::worker::ApiWorker;

/// The engine's answer for one return month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The month's position and, when something is left to raise, the draft.
    Position(Box<RcmJournal>),
    /// The engine cannot draft it; the words say why.
    Refused(String),
}

/// What the card adjusts: the reverse-charge tax, or input credit reversed or reclaimed (round s93).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Nature {
    /// The reverse-charge liability and its input credit.
    #[default]
    ReverseCharge,
    /// Input credit reversed or reclaimed, with its reason.
    InputCredit,
}

/// The card's state: whether Alt+J opened it, the month last asked for and the answer.
#[derive(Default)]
pub(crate) struct StatCard {
    open: bool,
    nature: Nature,
    itc: ItcCard,
    /// The month, the ledgers and the GSTIN chosen on the voucher the answer was asked for.
    asked: Option<((i32, Month), RcmLedgers, Option<Gstin>)>,
    /// The ledger chosen for each side of each head (round s77).
    ledgers: Cell<RcmLedgers>,
    call: Latest<Answer>,
    answer: Option<Answer>,
}

/// The registration the tax is of: the one chosen on the voucher, or the company's only one; else
/// why there is none.
fn registration(api: &mut ledgerly_api::Api, chosen: Option<Gstin>) -> Result<Gstin, String> {
    let books = match api.books() {
        Ok(Outcome::Value(b)) => b,
        Ok(Outcome::Unsupported(u)) => return Err(unsupported_text(&u)),
        Err(e) => return Err(e.to_string()),
    };
    match books.company.registrations.as_slice() {
        [one] => Ok(one.gstin.clone()),
        [] => Err(crate::i18n::t("voucher.rcm.no_registration")),
        [_, _, ..] => chosen.ok_or_else(|| crate::i18n::t("voucher.rcm.choose_gstin")),
    }
}

fn ask(
    api: &mut ledgerly_api::Api,
    (year, month): (i32, Month),
    ledgers: &RcmLedgers,
    chosen: Option<Gstin>,
) -> Answer {
    let gstin = match registration(api, chosen) {
        Ok(g) => g,
        Err(why) => return Answer::Refused(why),
    };
    match api.rcm_journal_with(&gstin, year, month, ledgers) {
        Ok(Outcome::Value(j)) => Answer::Position(Box::new(j)),
        Ok(Outcome::Unsupported(u)) => Answer::Refused(unsupported_text(&u)),
        Err(e) => Answer::Refused(e.to_string()),
    }
}

impl StatCard {
    /// Whether the card is on screen.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Alt+J: opens the card, or closes it.
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Alt+J on an input credit journal being altered: the card shows the amount left to reclaim,
    /// with the journal itself left out.
    pub(crate) fn toggle_for_alteration(
        &mut self,
        kind: ledgerly_api::AdjustmentKind,
        rule_42: bool,
    ) {
        if !self.open {
            self.itc = ItcCard::for_alteration(kind, rule_42);
            self.nature = Nature::InputCredit;
        }
        self.open = !self.open;
    }

    /// Asks the engine, while the card is open, for the month of the voucher's date whenever it
    /// differs from the last month asked or the books changed. `true` while a call is out.
    pub(crate) fn drive(
        &mut self,
        worker: &ApiWorker,
        month: Option<(i32, Month)>,
        date: Option<Date>,
        skip: Option<VoucherId>,
        gstin: Option<&Gstin>,
    ) -> bool {
        let itc_busy = self.itc.drive(
            worker,
            date,
            (skip, gstin),
            self.open && self.nature == Nature::InputCredit,
        );
        self.drive_rcm(worker, month, gstin) || itc_busy
    }

    /// The reverse-charge half of [`StatCard::drive`].
    fn drive_rcm(
        &mut self,
        worker: &ApiWorker,
        month: Option<(i32, Month)>,
        gstin: Option<&Gstin>,
    ) -> bool {
        if let Some(done) = self.call.poll() {
            self.answer = Some(match done {
                Done::Ready(a) => a,
                Done::Lost => Answer::Refused("the engine stopped before it answered".to_owned()),
            });
        }
        let wanted = month
            .filter(|_| self.open && self.nature == Nature::ReverseCharge)
            .map(|m| (m, self.ledgers.get(), gstin.cloned()));
        // An answer for another month, account or date is never shown or filled from.
        if wanted != self.asked {
            self.answer = None;
        }
        let again = wanted.is_some() && (self.answer.is_none() || self.call.is_stale());
        if again && !self.call.is_pending() {
            self.asked.clone_from(&wanted);
            if let Some((month, ledgers, gstin)) = wanted {
                self.call
                    .start(worker, move |api| ask(api, month, &ledgers, gstin));
            }
        }
        self.call.is_pending()
    }

    /// The choice of ledger for each side of each head that several ledgers fit, and the way to
    /// choose again. The engine's questions, with its candidates; nothing is decided here.
    fn draw_questions(&self, ui: &mut Ui, tr: &Tr, ask: &[RcmLedgerQuestion]) {
        let picks = draw_choices(ui, tr, "voucher-rcm-ask", ask);
        let mut ledgers = self.ledgers.get();
        for (q, ledger) in picks {
            ledgers = match q.side {
                RcmSide::Debit => RcmLedgers {
                    debit: ledgers.debit.with(q.slot, Some(ledger)),
                    ..ledgers
                },
                RcmSide::Credit => RcmLedgers {
                    credit: ledgers.credit.with(q.slot, Some(ledger)),
                    ..ledgers
                },
            };
        }
        self.ledgers.set(ledgers);
        if ledgers != RcmLedgers::default() && ui.button(tr.t("voucher.rcm.pick_reset")).clicked() {
            self.ledgers.set(RcmLedgers::default());
        }
    }

    /// The mark of the draft the card offers: the extra field name and its value.
    pub(crate) fn mark(&self) -> Option<(String, String)> {
        let Some(Answer::Position(j)) = &self.answer else {
            return None;
        };
        let value = j
            .draft
            .as_ref()?
            .rare
            .extra
            .as_map()
            .get(RCM_ADJUSTMENT_KEY)?;
        Some((RCM_ADJUSTMENT_KEY.to_owned(), value.clone()))
    }

    /// Draws the card under the narration, while it is open. `true` when Fill the lines was
    /// clicked. `month_ok` is `false` while the date is not a date.
    pub(crate) fn draw(
        &mut self,
        ui: &mut Ui,
        tr: &Tr,
        month_ok: bool,
        masters: &Masters,
        altering: bool,
    ) -> bool {
        if !self.open {
            return false;
        }
        let mut fill = false;
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let t = tokens(ui);
                ui.label(
                    egui::RichText::new(tr.t("voucher.rcm.title"))
                        .font(bold_font(ui, 15.0))
                        .color(t.text),
                );
                let _chip = crate::ui::prov::prov(ui, crate::ui::prov::ProvKind::Engine);
            });
            ui.add_space(6.0);
            if !month_ok {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.rcm.bad_date"),
                );
                return;
            }
            if !altering {
                self.draw_nature(ui, tr);
            }
            if self.nature == Nature::InputCredit {
                fill = self.itc.draw(ui, tr, masters, altering);
                return;
            }
            match &self.answer {
                None => {
                    let _wait = para(
                        ui,
                        &tr.t("voucher.rcm.working"),
                        TEXT_META,
                        tokens(ui).text_3,
                    );
                }
                Some(Answer::Refused(why)) => {
                    crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
                }
                Some(Answer::Position(j)) => {
                    fill = draw_position(ui, tr, j);
                    self.draw_questions(ui, tr, &j.ask);
                }
            }
        });
        fill
    }
}

impl StatCard {
    /// The choice between the two natures.
    fn draw_nature(&mut self, ui: &mut Ui, tr: &Tr) {
        ui.horizontal(|ui| {
            for (nature, key) in [
                (Nature::ReverseCharge, "voucher.itc.nature_rcm"),
                (Nature::InputCredit, "voucher.itc.nature_itc"),
            ] {
                if ui
                    .selectable_label(self.nature == nature, tr.t(key))
                    .clicked()
                {
                    self.nature = nature;
                }
            }
        });
        if self.nature == Nature::InputCredit {
            ui.horizontal(|ui| {
                for (kind, key) in [
                    (
                        ledgerly_api::AdjustmentKind::Reversal,
                        "voucher.itc.kind_reversal",
                    ),
                    (
                        ledgerly_api::AdjustmentKind::Reclaim,
                        "voucher.itc.kind_reclaim",
                    ),
                ] {
                    if ui
                        .selectable_label(self.itc.kind == kind, tr.t(key))
                        .clicked()
                    {
                        self.itc.set_kind(kind);
                    }
                }
            });
        }
    }
}

/// One choice of ledger for each question, as the engine asked it. Returns the choices made this
/// frame, each with its question. `id` names the group of fields.
pub(super) fn draw_choices<'q>(
    ui: &mut Ui,
    tr: &Tr,
    id: &str,
    ask: &'q [RcmLedgerQuestion],
) -> Vec<(&'q RcmLedgerQuestion, ledgerly_core::LedgerId)> {
    let mut picks = Vec::new();
    if ask.is_empty() {
        return picks;
    }
    let t = tokens(ui);
    ui.add_space(6.0);
    let _help = para(ui, &tr.t("voucher.rcm.pick_help"), TEXT_META, t.text_2);
    for (at, q) in ask.iter().enumerate() {
        let key = match q.side {
            RcmSide::Debit => "voucher.rcm.pick_debit",
            RcmSide::Credit => "voucher.rcm.pick_credit",
        };
        let label = tr.tf(key, &[("head", &q.head)]);
        ui.horizontal(|ui| {
            ui.label(para_text(&label, TEXT_BODY, t.text_2));
            let combo = egui::ComboBox::from_id_salt((id, at))
                .selected_text(tr.t("invoice.taxledger.choose"))
                .show_ui(ui, |ui| {
                    for c in &q.candidates {
                        if ui.selectable_label(false, &c.name).clicked() {
                            picks.push((q, c.id));
                        }
                    }
                });
            crate::ui::a11y::name(ui, &combo.response, egui::Role::ComboBox, &label);
        });
    }
    picks
}

/// One head's row of the card, left out when the head has no figure.
pub(super) fn head_row(
    tr: &Tr,
    key: &str,
    owed: Paise,
    raised: Paise,
    to_raise: Paise,
) -> Option<[String; 4]> {
    if owed.is_zero() && raised.is_zero() && to_raise.is_zero() {
        return None;
    }
    Some([tr.t(key), amount(owed), amount(raised), amount(to_raise)])
}

/// The heads of the card, in the order of the return, with their labels.
fn head_rows(tr: &Tr, j: &RcmJournal) -> Vec<[String; 4]> {
    let (l, r, d) = (&j.liability, &j.raised, &j.to_raise);
    [
        head_row(
            tr,
            "voucher.rcm.head_igst",
            l.integrated,
            r.integrated,
            d.integrated,
        ),
        head_row(tr, "voucher.rcm.head_cgst", l.central, r.central, d.central),
        head_row(
            tr,
            "voucher.rcm.head_state",
            l.state_ut,
            r.state_ut,
            d.state_ut,
        ),
        head_row(tr, "voucher.rcm.head_cess", l.cess, r.cess, d.cess),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The month's position; `true` when Fill the lines was clicked.
fn draw_position(ui: &mut Ui, tr: &Tr, j: &RcmJournal) -> bool {
    let t = tokens(ui);
    let month = format!(
        "{} {}",
        month_name_in(j.period.from().month(), tr),
        j.period.from().year()
    );
    let _month = para(
        ui,
        &tr.tf("voucher.rcm.month", &[("month", &month)]),
        TEXT_META,
        t.text_2,
    );
    ui.add_space(6.0);
    egui::Grid::new("voucher-rcm-position")
        .num_columns(4)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for key in [
                "voucher.rcm.head",
                "voucher.rcm.owed",
                "voucher.rcm.raised",
                "voucher.rcm.to_raise",
            ] {
                ui.label(
                    egui::RichText::new(tr.t(key))
                        .font(bold_font(ui, TEXT_BODY))
                        .color(t.text),
                );
            }
            ui.end_row();
            for row in head_rows(tr, j) {
                for cell in row {
                    ui.label(para_text(&cell, TEXT_BODY, t.text));
                }
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    if !j.ask.is_empty() {
        // A ledger must be chosen first; the choices are drawn under the table.
        return false;
    }
    if j.draft.is_none() {
        let _none = para(ui, &tr.t("voucher.rcm.nothing"), TEXT_META, t.text_2);
        return false;
    }
    let _help = para(ui, &tr.t("voucher.rcm.fill_help"), TEXT_META, t.text_2);
    ui.add_space(6.0);
    ui.button(tr.t("voucher.rcm.fill")).clicked()
}

impl VoucherEntryScreen {
    /// Fill the lines: the engine's draft replaces the journal's lines and narration, and its mark
    /// is kept for the save.
    pub(super) fn fill_stat_lines(&mut self, masters: &Masters) {
        if self.stat_card.nature == Nature::InputCredit {
            let Some(draft) = self.stat_card.itc.fillable().cloned() else {
                return;
            };
            self.put_draft_lines(masters, &draft);
            self.mark_gstin = draft.rare.gst_registration.is_some();
            let journal = super::kind::EntryKind::Journal;
            let mark = |key: &str| {
                draft
                    .rare
                    .extra
                    .get(key)
                    .map(|value| (journal, key.to_owned(), value.clone()))
            };
            self.stat_mark = mark(ITC_ADJUSTMENT_KEY);
            self.stat_extra = mark(ITC_ADJUSTMENT_REASON_KEY);
            return;
        }
        let Some(Answer::Position(j)) = &self.stat_card.answer else {
            return;
        };
        let Some(draft) = j.draft.clone() else {
            return;
        };
        self.put_draft_lines(masters, &draft);
        self.mark_gstin = draft.rare.gst_registration.is_some();
        self.stat_extra = None;
        self.stat_mark = self
            .stat_card
            .mark()
            .map(|(key, value)| (super::kind::EntryKind::Journal, key, value));
    }

    /// The draft's lines and narration, as an altered voucher's lines open.
    fn put_draft_lines(&mut self, masters: &Masters, draft: &ledgerly_model::Voucher) {
        let rows: Vec<DraftRow> = draft
            .ledger_lines
            .iter()
            .map(|l| {
                let mut row = DraftRow::empty(l.amount.side);
                row.ledger = Some(LedgerRef::Chosen(l.ledger));
                row.ledger_text = masters
                    .ledgers
                    .get(&l.ledger)
                    .map_or_else(String::new, |m| m.name.clone());
                row.amount_text = super::alter::plain(l.amount.amount);
                // As an altered voucher's lines open: nothing is asked of a tax ledger.
                row.cost_done = true;
                row
            })
            .collect();
        self.draft.narration = draft.narration.to_string();
        self.draft.rows = rows;
    }
}
