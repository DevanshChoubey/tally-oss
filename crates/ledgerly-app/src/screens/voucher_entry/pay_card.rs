//! Ctrl+F on a Payment: the Stat Payment that pays the reverse-charge tax raised for a return month
//! (mock `payment.rcm-liability`, `payment.rcm-liability-filled`). The card shows what
//! [`ledgerly_api::Api::rcm_position_of`] answers for the month: the tax raised, paid and still due
//! per head, read from the marked journals and payments, so it is there even for a month whose
//! GSTR-3B working refuses. Fill the lines puts [`ledgerly_api::Api::rcm_payment_draft_of`]'s tax
//! lines on the particulars, drawn on the account the payment already has, and remembers the
//! mark the saved payment carries. The return month is typed; it starts as the month before the
//! voucher's date (the product's "Period From ... defaults to the previous month", help page
//! `tally-prime/india-gst/tax-payment`, read 2026-12-20) and then keeps what the user typed.

use std::cell::{Cell, RefCell};

use egui::Ui;
use ledgerly_api::{HeadLedgers, RCM_PAYMENT_KEY, RcmLedgerQuestion, RcmPosition};
use ledgerly_core::{Date, Gstin, LedgerId, Month, Outcome};
use ledgerly_model::{Masters, Voucher};

use super::draft::{DraftRow, LedgerRef};
use super::kind::EntryKind;
use super::state::VoucherEntryScreen;
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::{bold_font, para, para_text, tokens};
use crate::worker::ApiWorker;

/// What the card asks the engine for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ask {
    year: i32,
    month: Month,
    bank: Option<LedgerId>,
    date: Date,
    /// The liability ledger chosen for each head (round s77).
    ledgers: HeadLedgers,
    /// The GSTIN chosen on the voucher, for a company with several.
    gstin: Option<Gstin>,
}

/// The engine's answer: the month's position and, with a bank account chosen, the draft payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PayAnswer {
    position: Result<RcmPosition, String>,
    draft: Option<Result<Option<Voucher>, String>>,
    /// The heads whose liability the marked journals credited to several ledgers, so the payment
    /// asks which one it debits; empty when none (round s77).
    ask: Vec<RcmLedgerQuestion>,
}

/// The card's state.
#[derive(Default)]
pub(crate) struct PayCard {
    open: bool,
    month_text: RefCell<String>,
    edited: Cell<bool>,
    ledgers: Cell<HeadLedgers>,
    asked: Option<Ask>,
    call: Latest<PayAnswer>,
    answer: Option<PayAnswer>,
}

/// The month before `date`.
fn month_before(date: Date) -> (i32, Month) {
    let month = date.month();
    let year = if month == Month::January {
        date.year().saturating_sub(1)
    } else {
        date.year()
    };
    (year, month.previous())
}

/// `mm-yyyy` (or `mm/yyyy`) as a month.
pub(crate) fn parse_month(text: &str) -> Option<(i32, Month)> {
    let (m, y) = text.trim().split_once(['-', '/'])?;
    let month = Month::try_from(m.trim().parse::<u8>().ok()?).ok()?;
    let year = y
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|y| (1000..=9999).contains(y))?;
    Some((year, month))
}

fn ask_api(api: &mut ledgerly_api::Api, a: &Ask) -> PayAnswer {
    let gstin = a.gstin.as_ref();
    let position = match api.rcm_position_of(gstin, a.year, a.month) {
        Ok(Outcome::Value(p)) => Ok(p),
        Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
        Err(e) => Err(e.to_string()),
    };
    let ask = match (
        &position,
        api.rcm_payment_questions_of(gstin, a.year, a.month, &a.ledgers),
    ) {
        (Ok(_), Ok(Outcome::Value(q))) => q,
        (_, _) => Vec::new(),
    };
    let draft = match (a.bank, &position, ask.is_empty()) {
        (Some(bank), Ok(_), true) => Some(
            match api.rcm_payment_draft_of(gstin, (a.year, a.month), bank, a.date, &a.ledgers) {
                Ok(Outcome::Value(v)) => Ok(v),
                Ok(Outcome::Unsupported(u)) => Err(unsupported_text(&u)),
                Err(e) => Err(e.to_string()),
            },
        ),
        (_, _, _) => None,
    };
    PayAnswer {
        position,
        draft,
        ask,
    }
}

impl PayCard {
    /// Whether the card is on screen.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Ctrl+F: opens the card, or closes it.
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// While the card is open: follows the date until the month is typed, and asks the engine
    /// whenever the month, the account, the date or the books changed. `true` while a call is out.
    pub(crate) fn drive(
        &mut self,
        worker: &ApiWorker,
        date: Option<Date>,
        bank: Option<LedgerId>,
        gstin: Option<&Gstin>,
    ) -> bool {
        if let Some(done) = self.call.poll() {
            self.answer = Some(match done {
                Done::Ready(a) => a,
                Done::Lost => PayAnswer {
                    position: Err("the engine stopped before it answered".to_owned()),
                    draft: None,
                    ask: Vec::new(),
                },
            });
        }
        if !self.open {
            return self.call.is_pending();
        }
        if let (false, Some(d)) = (self.edited.get(), date) {
            let (year, month) = month_before(d);
            *self.month_text.get_mut() = format!("{:02}-{year}", u8::from(month));
        }
        let wanted =
            date.zip(parse_month(&self.month_text.borrow()))
                .map(|(date, (year, month))| Ask {
                    year,
                    month,
                    bank,
                    date,
                    ledgers: self.ledgers.get(),
                    gstin: gstin.cloned(),
                });
        // An answer for another month, account or date is never shown or filled from.
        if wanted != self.asked {
            self.answer = None;
        }
        let again = wanted.is_some() && (self.answer.is_none() || self.call.is_stale());
        if again && !self.call.is_pending() {
            self.asked.clone_from(&wanted);
            if let Some(ask) = wanted {
                self.call.start(worker, move |api| ask_api(api, &ask));
            }
        }
        self.call.is_pending()
    }

    /// The choice of the ledger the payment debits for each head the journals credited to
    /// several, and the way to choose again. The engine's questions; nothing is decided here.
    fn draw_questions(&self, ui: &mut Ui, tr: &Tr, ask: &[RcmLedgerQuestion]) {
        let mut ledgers = self.ledgers.get();
        for (q, ledger) in super::stat_card::draw_choices(ui, tr, "voucher-rcm-pay-ask", ask) {
            ledgers = ledgers.with(q.slot, Some(ledger));
        }
        self.ledgers.set(ledgers);
        if ledgers != HeadLedgers::default() && ui.button(tr.t("voucher.rcm.pick_reset")).clicked()
        {
            self.ledgers.set(HeadLedgers::default());
        }
    }

    /// Draws the card under the narration, while it is open. `true` when Fill the lines was
    /// clicked. `has_bank` is whether the payment's account is chosen.
    pub(crate) fn draw(&self, ui: &mut Ui, tr: &Tr, has_bank: bool) -> bool {
        if !self.open {
            return false;
        }
        let mut fill = false;
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let t = tokens(ui);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr.t("voucher.rcm.pay_title"))
                        .font(bold_font(ui, 15.0))
                        .color(t.text),
                );
                let _chip = crate::ui::prov::prov(ui, crate::ui::prov::ProvKind::Engine);
            });
            ui.add_space(6.0);
            let valid = {
                let mut text = self.month_text.borrow_mut();
                ui.horizontal(|ui| {
                    ui.label(para_text(
                        &tr.t("voucher.rcm.pay_month"),
                        TEXT_BODY,
                        t.text_2,
                    ));
                    if ui.text_edit_singleline(&mut *text).changed() {
                        self.edited.set(true);
                    }
                });
                parse_month(&text).is_some()
            };
            let _hint = para(ui, &tr.t("voucher.rcm.pay_month_hint"), TEXT_META, t.text_3);
            ui.add_space(6.0);
            if !valid {
                crate::ui::note::note(
                    ui,
                    crate::ui::note::NoteKind::Warn,
                    &tr.t("voucher.rcm.bad_month"),
                );
                return;
            }
            fill = match &self.answer {
                None => {
                    let _wait = para(ui, &tr.t("voucher.rcm.working"), TEXT_META, t.text_3);
                    false
                }
                Some(a) => {
                    let filled = draw_answer(ui, tr, a, has_bank);
                    self.draw_questions(ui, tr, &a.ask);
                    filled
                }
            };
        });
        fill
    }
}

/// The tax raised, paid and due of each head that has any.
fn draw_table(ui: &mut Ui, tr: &Tr, p: &RcmPosition) {
    let t = tokens(ui);
    let (raised, paid, due) = (&p.raised, &p.paid, &p.due);
    let rows: Vec<[String; 4]> = [
        (
            "voucher.rcm.head_igst",
            raised.integrated,
            paid.integrated,
            due.integrated,
        ),
        (
            "voucher.rcm.head_cgst",
            raised.central,
            paid.central,
            due.central,
        ),
        (
            "voucher.rcm.head_state",
            raised.state_ut,
            paid.state_ut,
            due.state_ut,
        ),
        ("voucher.rcm.head_cess", raised.cess, paid.cess, due.cess),
    ]
    .into_iter()
    .filter_map(|(key, raised, paid, due)| super::stat_card::head_row(tr, key, raised, paid, due))
    .collect();
    egui::Grid::new("voucher-rcm-pay-position")
        .num_columns(4)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for key in [
                "voucher.rcm.head",
                "voucher.rcm.raised",
                "voucher.rcm.paid",
                "voucher.rcm.due",
            ] {
                ui.label(
                    egui::RichText::new(tr.t(key))
                        .font(bold_font(ui, TEXT_BODY))
                        .color(t.text),
                );
            }
            ui.end_row();
            for row in rows {
                for cell in row {
                    ui.label(para_text(&cell, TEXT_BODY, t.text));
                }
                ui.end_row();
            }
        });
}

/// The position and, when something can be filled, the button; `true` when it was clicked.
fn draw_answer(ui: &mut Ui, tr: &Tr, a: &PayAnswer, has_bank: bool) -> bool {
    let t = tokens(ui);
    let p = match &a.position {
        Ok(p) => p,
        Err(why) => {
            crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
            return false;
        }
    };
    draw_table(ui, tr, p);
    ui.add_space(8.0);
    if !has_bank {
        crate::ui::note::note(
            ui,
            crate::ui::note::NoteKind::Info,
            &tr.t("voucher.rcm.pay_need_bank"),
        );
        return false;
    }
    if !a.ask.is_empty() {
        // A ledger must be chosen first; the choices are drawn under the table.
        return false;
    }
    match &a.draft {
        Some(Err(why)) => {
            crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
            false
        }
        Some(Ok(Some(_))) => {
            let _help = para(ui, &tr.t("voucher.rcm.pay_help"), TEXT_META, t.text_2);
            ui.add_space(6.0);
            ui.button(tr.t("voucher.rcm.fill")).clicked()
        }
        Some(Ok(None)) | None => {
            let _none = para(ui, &tr.t("voucher.rcm.pay_nothing"), TEXT_META, t.text_2);
            false
        }
    }
}

impl VoucherEntryScreen {
    /// Whether Ctrl+F opens the Stat Payment card: a new payment in single entry mode, whose
    /// first line is the account.
    pub(super) fn pay_card_allowed(&self) -> bool {
        self.draft.kind == EntryKind::Payment
            && self.alteration.is_none()
            && !self.draft.double_entry
    }

    /// Fill the lines: the engine's tax lines replace the particulars, the account stays, and the
    /// payment's mark is kept for the save.
    pub(super) fn fill_pay_lines(&mut self, masters: &Masters) {
        let Some(Ok(Some(draft))) = self.pay_card.answer.as_ref().and_then(|a| a.draft.as_ref())
        else {
            return;
        };
        let Some(account) = self.draft.rows.first().cloned() else {
            return;
        };
        let mut rows = vec![DraftRow {
            amount_text: String::new(),
            ..account
        }];
        rows.extend(
            draft
                .ledger_lines
                .iter()
                .filter(|l| l.amount.side == ledgerly_core::DrCr::Dr)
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
                }),
        );
        let mark = draft
            .rare
            .extra
            .as_map()
            .get(RCM_PAYMENT_KEY)
            .map(|v| (EntryKind::Payment, RCM_PAYMENT_KEY.to_owned(), v.clone()));
        self.draft.narration = draft.narration.to_string();
        self.draft.rows = rows;
        self.stat_mark = mark;
        self.mark_gstin = draft.rare.gst_registration.is_some();
    }
}
