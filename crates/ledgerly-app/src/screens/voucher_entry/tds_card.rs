//! Alt+T: the engine's TDS working for the voucher being typed (mock `journal.tds`). The card
//! shows what [`ledgerly_api::Api::tds_working`] answers for the draft and the lines saving will
//! post, from [`ledgerly_api::Api::apply_tax_at_source`]; every figure is the engine's.

use egui::Ui;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{DeductionStatus, RateBasis, TdsWorking};
use ledgerly_core::{DrCr, Outcome, SignedAmount};
use ledgerly_model::Voucher;

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::theme::{TEXT_BODY, TEXT_META};
use crate::ui::format::amount;
use crate::ui::{bold_font, para, para_text, tokens};
use crate::worker::ApiWorker;

/// A line saving adds or changes: the ledger's name and its amount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Posted {
    name: String,
    amount: SignedAmount,
}

/// The engine's answer for one draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Answer {
    /// The working and the lines saving posts.
    Working(Box<TdsWorking>, Vec<Posted>),
    /// No line is on a nature-of-payment ledger.
    NoTds,
    /// The engine cannot work it out; the words say why.
    Refused(String),
}

/// The card's state: whether Alt+T opened it, what it was last asked for and the answer.
#[derive(Default)]
pub(super) struct TdsCard {
    open: bool,
    asked: Option<Voucher>,
    call: Latest<Answer>,
    answer: Option<Answer>,
    enabled: Option<bool>,
    enabled_call: Latest<bool>,
}

fn working(api: &mut ledgerly_api::Api, voucher: &Voucher) -> Answer {
    let w = match api.tds_working(voucher) {
        Ok(Outcome::Value(Some(w))) => w,
        Ok(Outcome::Value(None)) => return Answer::NoTds,
        Ok(Outcome::Unsupported(u)) => return Answer::Refused(unsupported_text(&u)),
        Err(e) => return Answer::Refused(e.to_string()),
    };
    let applied = match api.apply_tax_at_source(voucher.clone()) {
        Ok(Outcome::Value(v)) => v,
        Ok(Outcome::Unsupported(u)) => return Answer::Refused(unsupported_text(&u)),
        Err(e) => return Answer::Refused(e.to_string()),
    };
    let books = match api.books() {
        Ok(Outcome::Value(b)) => b,
        Ok(Outcome::Unsupported(u)) => return Answer::Refused(unsupported_text(&u)),
        Err(e) => return Answer::Refused(e.to_string()),
    };
    // The lines the engine added or changed: each typed line that kept its ledger and amount is
    // left out. Lines on a ledger the draft did not have (the duty ledger) come first, then the
    // typed lines whose amount changed (the party), as the mock lists them.
    let mut changed: Vec<_> = applied.ledger_lines.iter().collect();
    changed.sort_by_key(|l| voucher.ledger_lines.iter().any(|t| t.ledger == l.ledger));
    let posted = changed
        .into_iter()
        .filter(|l| {
            !voucher
                .ledger_lines
                .iter()
                .any(|t| t.ledger == l.ledger && t.amount == l.amount)
        })
        .map(|l| Posted {
            name: books
                .masters
                .ledgers
                .get(&l.ledger)
                .map_or_else(|| l.ledger.0.to_string(), |x| x.name.clone()),
            amount: l.amount,
        })
        .collect();
    Answer::Working(Box::new(w), posted)
}

impl TdsCard {
    /// Alt+T: opens the card, or closes it.
    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Whether the company has TDS details, once the engine has said.
    pub(super) fn enabled(&self) -> bool {
        self.enabled == Some(true)
    }

    /// Asks the engine whether TDS is enabled (once) and, while the card is open, for the working
    /// of `draft` whenever it differs from what was asked last. `true` while a call is out.
    pub(super) fn drive(&mut self, worker: &ApiWorker, draft: Option<Voucher>) -> bool {
        if self.enabled.is_none() && !self.enabled_call.is_pending() {
            self.enabled_call.start(worker, |api| {
                api.deductor_details(TaxKind::Tds)
                    .is_ok_and(|d| d.is_some())
            });
        }
        match self.enabled_call.poll() {
            Some(Done::Ready(on)) => self.enabled = Some(on),
            Some(Done::Lost) => self.enabled = Some(false),
            None => {}
        }
        if let Some(done) = self.call.poll() {
            self.answer = Some(match done {
                Done::Ready(a) => a,
                Done::Lost => Answer::Refused("the engine stopped before it answered".to_owned()),
            });
        }
        if self.open && !self.call.is_pending() && draft.is_some() && draft != self.asked {
            self.asked.clone_from(&draft);
            if let Some(v) = draft {
                self.call.start(worker, move |api| working(api, &v));
            }
        }
        self.call.is_pending() || self.enabled_call.is_pending()
    }

    /// Draws the card under the narration, while it is open.
    pub(super) fn draw(&self, ui: &mut Ui, tr: &Tr) {
        if !self.open {
            return;
        }
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let t = tokens(ui);
                ui.label(
                    egui::RichText::new("TDS")
                        .font(bold_font(ui, 15.0))
                        .color(t.text),
                );
                let _chip = crate::ui::prov::prov(ui, crate::ui::prov::ProvKind::Engine);
            });
            ui.add_space(6.0);
            match &self.answer {
                None => {
                    let _wait = para(
                        ui,
                        &tr.t("voucher.tds.working"),
                        TEXT_META,
                        tokens(ui).text_3,
                    );
                }
                Some(Answer::NoTds) => {
                    let _none = para(ui, &tr.t("voucher.tds.none"), TEXT_BODY, tokens(ui).text_2);
                }
                Some(Answer::Refused(why)) => {
                    crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
                }
                Some(Answer::Working(w, posted)) => draw_working(ui, tr, w, posted),
            }
        });
    }
}

fn basis(tr: &Tr, w: &TdsWorking) -> String {
    match w.rate_basis {
        RateBasis::Normal => tr.t("voucher.tds.pan_given"),
        RateBasis::NoPan => tr.t("voucher.tds.no_pan"),
        RateBasis::LowerCertificate => tr.tf(
            "voucher.tds.certificate",
            &[("number", w.certificate.as_deref().unwrap_or_default())],
        ),
    }
}

fn draw_working(ui: &mut Ui, tr: &Tr, w: &TdsWorking, posted: &[Posted]) {
    let t = tokens(ui);
    let mut rows: Vec<(String, String)> = vec![
        (tr.t("voucher.tds.provision"), w.section.clone()),
        (tr.t("voucher.tds.nature"), w.nature.label().to_owned()),
        (
            tr.t("voucher.tds.deductee"),
            format!(
                "{}, {}: {}%",
                w.deductee.label(),
                basis(tr, w),
                w.rate.0.normalize()
            ),
        ),
        (tr.t("voucher.tds.this_bill"), amount(w.base)),
        (tr.t("voucher.tds.year"), amount(w.year_total)),
    ];
    for c in &w.catch_up {
        rows.push((
            tr.tf("voucher.tds.caught_up", &[("voucher", &c.id)]),
            amount(c.tax),
        ));
    }
    egui::Grid::new("voucher-tds-working")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (label, value) in &rows {
                ui.label(para_text(label, TEXT_BODY, t.text_2));
                ui.label(para_text(value, TEXT_BODY, t.text));
                ui.end_row();
            }
            ui.label(
                egui::RichText::new(tr.t("voucher.tds.tax"))
                    .font(bold_font(ui, TEXT_BODY))
                    .color(t.text),
            );
            ui.label(
                egui::RichText::new(amount(w.total_tax))
                    .font(bold_font(ui, TEXT_BODY))
                    .color(t.text),
            );
            ui.end_row();
        });
    ui.add_space(8.0);
    let said = match w.status {
        DeductionStatus::Deducted if posted.is_empty() => tr.t("voucher.tds.nothing_posted"),
        DeductionStatus::Deducted => {
            let lines: Vec<String> = posted
                .iter()
                .map(|p| {
                    let side = match p.amount.side {
                        DrCr::Dr => "Dr",
                        DrCr::Cr => "Cr",
                    };
                    format!("{} {side} {}", p.name, amount(p.amount.amount))
                })
                .collect();
            tr.tf(
                "voucher.tds.saving_posts",
                &[("lines", &lines.join(&tr.t("voucher.tds.and")))],
            )
        }
        DeductionStatus::BelowThreshold => tr.t("voucher.tds.below_threshold"),
        DeductionStatus::NotRequired => tr.t("voucher.tds.not_required"),
    };
    let _said = para(ui, &said, TEXT_META, t.text_2);
}
