//! Alt+J on the Journal screen: the Stat Adjustment that raises the reverse-charge tax in the books
//! (mock `journal.rcm-adjust`, `journal.rcm-adjust-filled`, `journal.rcm-adjust-refused`). The card
//! shows what [`ledgerly_api::Api::rcm_journal`] answers for the month of the voucher's date: the
//! tax of GSTR-3B table 3.1(d) per head, what marked journals already raise and what is left. Fill
//! the lines puts the engine's draft in the journal and remembers its mark, which the saved voucher
//! carries. Every figure is the engine's; the screen adds nothing up.

use egui::Ui;
use ledgerly_api::{RCM_ADJUSTMENT_KEY, RcmJournal};
use ledgerly_core::{Gstin, Month, Outcome, Paise};
use ledgerly_model::Masters;

use super::draft::{DraftRow, LedgerRef};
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

/// The card's state: whether Alt+J opened it, the month last asked for and the answer.
#[derive(Default)]
pub(crate) struct StatCard {
    open: bool,
    asked: Option<(i32, Month)>,
    call: Latest<Answer>,
    answer: Option<Answer>,
}

/// The one registration of the company, or why there is not one.
fn registration(api: &mut ledgerly_api::Api) -> Result<Gstin, String> {
    let books = match api.books() {
        Ok(Outcome::Value(b)) => b,
        Ok(Outcome::Unsupported(u)) => return Err(unsupported_text(&u)),
        Err(e) => return Err(e.to_string()),
    };
    match books.company.registrations.as_slice() {
        [one] => Ok(one.gstin.clone()),
        [] | [_, _, ..] => Err(crate::i18n::t("voucher.rcm.no_registration")),
    }
}

fn ask(api: &mut ledgerly_api::Api, year: i32, month: Month) -> Answer {
    let gstin = match registration(api) {
        Ok(g) => g,
        Err(why) => return Answer::Refused(why),
    };
    match api.rcm_journal(&gstin, year, month) {
        // The card has no place yet to choose a ledger of a head that has several (round s77), so
        // that month is refused in words, never shown as "nothing to raise".
        Ok(Outcome::Value(j)) if !j.ask.is_empty() => Answer::Refused(
            "the company has several tax ledgers for a head and this card cannot yet choose which one takes the reverse-charge tax; enter the journal by hand".to_owned(),
        ),
        Ok(Outcome::Value(j)) => Answer::Position(Box::new(j)),
        Ok(Outcome::Unsupported(u)) => Answer::Refused(unsupported_text(&u)),
        Err(e) => Answer::Refused(e.to_string()),
    }
}

impl StatCard {
    /// Alt+J: opens the card, or closes it.
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Asks the engine, while the card is open, for the month of the voucher's date whenever it
    /// differs from the last month asked or the books changed. `true` while a call is out.
    pub(crate) fn drive(&mut self, worker: &ApiWorker, month: Option<(i32, Month)>) -> bool {
        if let Some(done) = self.call.poll() {
            self.answer = Some(match done {
                Done::Ready(a) => a,
                Done::Lost => Answer::Refused("the engine stopped before it answered".to_owned()),
            });
        }
        let wanted = month.filter(|_| self.open);
        // An answer for another month, account or date is never shown or filled from.
        if wanted != self.asked {
            self.answer = None;
        }
        let again = wanted.is_some() && (self.answer.is_none() || self.call.is_stale());
        if again && !self.call.is_pending() {
            self.asked = wanted;
            if let Some((year, month)) = wanted {
                self.call.start(worker, move |api| ask(api, year, month));
            }
        }
        self.call.is_pending()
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
    pub(crate) fn draw(&self, ui: &mut Ui, tr: &Tr, month_ok: bool) -> bool {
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
                Some(Answer::Position(j)) => fill = draw_position(ui, tr, j),
            }
        });
        fill
    }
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
        let Some(Answer::Position(j)) = &self.stat_card.answer else {
            return;
        };
        let Some(draft) = &j.draft else {
            return;
        };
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
        self.stat_mark = self
            .stat_card
            .mark()
            .map(|(key, value)| (super::kind::EntryKind::Journal, key, value));
    }
}
