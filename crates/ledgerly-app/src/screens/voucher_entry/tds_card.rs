//! Alt+T: the engine's TDS or TCS working for the voucher being typed (mock `journal.tds`, and
//! `sales-invoice.tcs` on the invoice screen). The card shows what
//! [`ledgerly_api::Api::tds_workings`] answers for the draft, or, when no line has a nature of
//! payment, what [`ledgerly_api::Api::tcs_working`] answers, and the lines saving will post, from
//! [`ledgerly_api::Api::apply_tax_at_source`]; every figure is the engine's.

use egui::Ui;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{
    DeductionStatus, NonResidentIncome, PaidBack, RateBasis, TcsStatus, TcsWorking, TdsWorking,
};
use ledgerly_api::tds::voucher::PaidBackQuestion;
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
pub(crate) struct Posted {
    name: String,
    amount: SignedAmount,
}

/// The engine's working: tax deducted on a payment, or collected on a sale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Working {
    /// TDS: one working for each nature of payment on the voucher.
    Tds(Vec<TdsWorking>),
    /// TCS.
    Tcs(Box<TcsWorking>),
}

/// The engine's answer for one draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The working and the lines saving posts.
    Working(Working, Vec<Posted>),
    /// No line is on a nature-of-payment or nature-of-goods ledger.
    NoTds,
    /// The engine cannot work it out; the words say why.
    Refused(String),
}

/// Which of TDS and TCS the company has details for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Enabled {
    tds: bool,
    tcs: bool,
}

/// The card's state: whether Alt+T opened it, what it was last asked for and the answer.
#[derive(Default)]
pub(crate) struct TdsCard {
    open: bool,
    asked: Option<Voucher>,
    call: Latest<(Answer, Option<PaidBackQuestion>)>,
    answer: Option<Answer>,
    /// Whether the tax turns on a sum the party paid back of an advance.
    question: Option<PaidBackQuestion>,
    enabled: Option<Enabled>,
    enabled_call: Latest<Enabled>,
}

fn working(api: &mut ledgerly_api::Api, voucher: &Voucher) -> Answer {
    let w = match api.tds_workings_to_show(voucher) {
        Ok(Outcome::Value(all)) if !all.is_empty() => Working::Tds(all),
        Ok(Outcome::Value(_)) => match api.tcs_working(voucher) {
            Ok(Outcome::Value(Some(w))) => Working::Tcs(Box::new(w)),
            Ok(Outcome::Value(None)) => return Answer::NoTds,
            Ok(Outcome::Unsupported(u)) => return Answer::Refused(unsupported_text(&u)),
            Err(e) => return Answer::Refused(e.to_string()),
        },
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
    Answer::Working(w, posted)
}

impl TdsCard {
    /// Alt+T: opens the card, or closes it.
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Whether Alt+T has the card open.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Whether the company has TDS details, once the engine has said.
    pub(crate) fn tds_on(&self) -> bool {
        self.enabled.is_some_and(|e| e.tds)
    }

    /// Whether the company has TDS or TCS details, once the engine has said.
    pub(crate) fn enabled(&self) -> bool {
        self.enabled.is_some_and(|e| e.tds || e.tcs)
    }

    /// The i18n key for the words that name what the company has: TDS, TCS or both. `tds` is
    /// the key under `voucher.tds`, used with TDS alone; with TCS alone it is under
    /// `voucher.tcs`, and with both under `voucher.tax`.
    fn key_for(&self, tail: &str) -> String {
        match self.enabled {
            Some(Enabled {
                tds: false,
                tcs: true,
            }) => format!("voucher.tcs.{tail}"),
            Some(Enabled {
                tds: true,
                tcs: true,
            }) => format!("voucher.tax.{tail}"),
            Some(Enabled { tds: _, tcs: false }) | None => {
                format!("voucher.tds.{tail}")
            }
        }
    }

    /// The Alt+T key's label.
    pub(crate) fn key_label(&self, tr: &Tr) -> String {
        tr.t(&self.key_for("key"))
    }

    /// Asks the engine whether TDS and TCS are enabled (once, and
    /// again when the books changed) and, while the card is open, for the working of `draft`
    /// whenever it or the books differ from what was asked last. `true` while a call
    /// is out.
    pub(crate) fn drive(&mut self, worker: &ApiWorker, draft: Option<Voucher>) -> bool {
        if (self.enabled.is_none() || self.enabled_call.is_stale())
            && !self.enabled_call.is_pending()
        {
            self.enabled_call.start(worker, |api| Enabled {
                tds: api
                    .deductor_details(TaxKind::Tds)
                    .is_ok_and(|d| d.is_some()),
                tcs: api
                    .deductor_details(TaxKind::Tcs)
                    .is_ok_and(|d| d.is_some()),
            });
        }
        match self.enabled_call.poll() {
            Some(Done::Ready(on)) => self.enabled = Some(on),
            Some(Done::Lost) => {
                self.enabled = Some(Enabled {
                    tds: false,
                    tcs: false,
                });
            }
            None => {}
        }
        if let Some(done) = self.call.poll() {
            let (answer, question) = match done {
                Done::Ready(reply) => reply,
                Done::Lost => (
                    Answer::Refused("the engine stopped before it answered".to_owned()),
                    None,
                ),
            };
            self.answer = Some(answer);
            self.question = question;
        }
        if self.open
            && !self.call.is_pending()
            && draft.is_some()
            && (draft != self.asked || self.call.is_stale())
        {
            self.asked.clone_from(&draft);
            if let Some(v) = draft {
                self.call.start(worker, move |api| {
                    let question = api.paid_back_question(&v).unwrap_or(None);
                    (working(api, &v), question)
                });
            }
        }
        self.call.is_pending() || self.enabled_call.is_pending()
    }

    /// The question about a sum the party paid back, when the last answer had one.
    pub(super) fn question(&self) -> Option<&PaidBackQuestion> {
        self.question.as_ref().filter(|_| self.open)
    }

    /// Drops the question of the voucher just saved; the next one is asked about for itself.
    pub(super) fn forget_question(&mut self) {
        self.question = None;
    }

    /// Draws the card under the narration, while it is open. `paid_back` is the voucher's answer
    /// about a sum the party paid back, asked here when the tax turns on it.
    pub(crate) fn draw(&self, ui: &mut Ui, tr: &Tr, paid_back: &mut Option<PaidBack>) {
        if !self.open {
            return;
        }
        let title = match &self.answer {
            Some(Answer::Working(Working::Tds(_), _)) => tr.t("voucher.tds.title"),
            Some(Answer::Working(Working::Tcs(_), _)) => tr.t("voucher.tcs.title"),
            Some(Answer::NoTds | Answer::Refused(_)) | None => tr.t(&self.key_for("title")),
        };
        crate::ui::card::card(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let t = tokens(ui);
                ui.label(
                    egui::RichText::new(title)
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
                    let _none = para(
                        ui,
                        &tr.t(&self.key_for("none")),
                        TEXT_BODY,
                        tokens(ui).text_2,
                    );
                }
                Some(Answer::Refused(why)) => {
                    crate::ui::note::note(ui, crate::ui::note::NoteKind::Warn, why);
                }
                Some(Answer::Working(Working::Tds(all), posted)) => {
                    draw_workings(ui, tr, all, posted);
                }
                Some(Answer::Working(Working::Tcs(w), posted)) => draw_tcs(ui, tr, w, posted),
            }
            if let Some(question) = &self.question {
                super::repaid::draw_question(ui, tr, question, paid_back);
            }
        });
    }
}

/// How the rate was chosen; `non_filer` is the key naming the higher-rate section of the card's
/// tax (s.206AB for TDS, s.206CCA for TCS).
fn basis(
    tr: &Tr,
    rate_basis: RateBasis,
    certificate: Option<&str>,
    non_filer: &'static str,
) -> String {
    match rate_basis {
        RateBasis::Normal => tr.t("voucher.tds.pan_given"),
        RateBasis::NoPan => tr.t("voucher.tds.no_pan"),
        RateBasis::NonFiler => tr.t(non_filer),
        RateBasis::LowerCertificate => tr.tf(
            "voucher.tds.certificate",
            &[("number", certificate.unwrap_or_default())],
        ),
    }
}

/// "Saving posts ..." with the lines saving adds or changes.
fn saving_posts(tr: &Tr, posted: &[Posted]) -> String {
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

/// The label and value rows, then the bold tax row.
fn grid(ui: &mut Ui, id: &str, rows: &[(String, String)], tax_label: &str, tax: String) {
    let t = tokens(ui);
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (label, value) in rows {
                ui.label(para_text(label, TEXT_BODY, t.text_2));
                ui.label(para_text(value, TEXT_BODY, t.text));
                ui.end_row();
            }
            ui.label(
                egui::RichText::new(tax_label)
                    .font(bold_font(ui, TEXT_BODY))
                    .color(t.text),
            );
            ui.label(
                egui::RichText::new(tax)
                    .font(bold_font(ui, TEXT_BODY))
                    .color(t.text),
            );
            ui.end_row();
        });
}

fn draw_tcs(ui: &mut Ui, tr: &Tr, w: &TcsWorking, posted: &[Posted]) {
    let t = tokens(ui);
    let mut rows: Vec<(String, String)> = vec![
        (tr.t("voucher.tds.provision"), w.section.clone()),
        (tr.t("voucher.tcs.nature"), w.nature.label().to_owned()),
        (
            tr.t("voucher.tcs.buyer"),
            format!(
                "{}, {}: {}%",
                w.buyer.label(),
                basis(
                    tr,
                    w.rate_basis,
                    w.certificate.as_deref(),
                    "voucher.tcs.non_filer"
                ),
                w.rate.0.normalize()
            ),
        ),
    ];
    match w.taxed {
        // At receipt (s.206C(1H)): the receipt, and the part of it above the year's limit.
        Some(taxed) => {
            rows.push((tr.t("voucher.tcs.this_receipt"), amount(w.base)));
            rows.push((tr.t("voucher.tcs.above_limit"), amount(taxed)));
        }
        None => rows.push((tr.t("voucher.tcs.this_sale"), amount(w.base))),
    }
    grid(
        ui,
        "voucher-tcs-working",
        &rows,
        &tr.t("voucher.tds.tax"),
        amount(w.tax),
    );
    ui.add_space(8.0);
    let said = match w.status {
        TcsStatus::Collected if posted.is_empty() => tr.t("voucher.tds.nothing_posted"),
        TcsStatus::Collected => saving_posts(tr, posted),
        TcsStatus::ManufacturingDeclaration => tr.t("voucher.tcs.declaration"),
        TcsStatus::BelowThreshold => tr.t("voucher.tcs.below_limit"),
        TcsStatus::BuyerDeductedTds => tr.t("voucher.tcs.buyer_deducts"),
    };
    let _said = para(ui, &said, TEXT_META, t.text_2);
}

/// The rows for the advances a bill is set against (the part each paid and whether its tax was
/// deducted) and for the open advances it is not set against.
fn advance_rows(tr: &Tr, w: &TdsWorking) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for c in &w.advance_cover {
        let key = if c.taxed {
            "voucher.tds.covered_taxed"
        } else {
            "voucher.tds.covered_untaxed"
        };
        rows.push((tr.tf(key, &[("name", &c.name)]), amount(c.amount)));
    }
    for o in &w.open_advances {
        rows.push((
            tr.tf("voucher.tds.advance_open", &[("name", &o.name)]),
            amount(o.amount),
        ));
    }
    if let Some(said) = w.paid_back {
        rows.push((
            tr.t("voucher.repaid.row"),
            super::repaid::said_text(tr, said),
        ));
    }
    rows
}

/// The working of each nature of payment, each with what became of it, then what saving posts.
fn draw_workings(ui: &mut Ui, tr: &Tr, all: &[TdsWorking], posted: &[Posted]) {
    let mut deducted = false;
    for (i, w) in all.iter().enumerate() {
        if i > 0 {
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
        }
        draw_working(ui, tr, w, i);
        let said = match w.status {
            DeductionStatus::Deducted => {
                deducted = true;
                continue;
            }
            DeductionStatus::BelowThreshold => tr.t("voucher.tds.below_threshold"),
            DeductionStatus::NotRequired => tr.t("voucher.tds.not_required"),
            DeductionStatus::Transporter => tr.t("voucher.tds.transporter"),
        };
        ui.add_space(8.0);
        let _said = para(ui, &said, TEXT_META, tokens(ui).text_2);
    }
    if deducted {
        let said = if posted.is_empty() {
            tr.t("voucher.tds.nothing_posted")
        } else {
            saving_posts(tr, posted)
        };
        ui.add_space(8.0);
        let _said = para(ui, &said, TEXT_META, tokens(ui).text_2);
    }
}

fn draw_working(ui: &mut Ui, tr: &Tr, w: &TdsWorking, index: usize) {
    // A sum to a party outside India (s.195) has no nature of payment: the kind of income takes
    // its row, and income-tax, surcharge and cess follow the year's total.
    let (kind, basis_text) = match &w.non_resident {
        Some(nr) => (
            (
                tr.t("voucher.tds.kind_of_income"),
                match nr.income {
                    NonResidentIncome::OtherIncome => tr.t("voucher.tds.other_income"),
                    NonResidentIncome::ForeignCurrencyInterest => tr.t("tds.role.nr_fc_interest"),
                    NonResidentIncome::Royalty => tr.t("tds.role.nr_royalty"),
                    NonResidentIncome::RoyaltyAgreementBefore1976 => {
                        tr.t("tds.role.nr_royalty_1976")
                    }
                    NonResidentIncome::TechnicalServices => tr.t("tds.role.nr_fts"),
                    NonResidentIncome::TechnicalServicesAgreementBefore1976 => {
                        tr.t("tds.role.nr_fts_1976")
                    }
                    NonResidentIncome::DividendProviso => tr.t("tds.role.nr_dividend_proviso"),
                    NonResidentIncome::OtherDividend => tr.t("tds.role.nr_other_dividend"),
                    NonResidentIncome::InvestmentIncome => tr.t("tds.role.nr_investment_income"),
                },
            ),
            tr.t("voucher.tds.outside_india"),
        ),
        None => (
            (tr.t("voucher.tds.nature"), tr.lit(w.nature.label())),
            basis(
                tr,
                w.rate_basis,
                w.certificate.as_deref(),
                "voucher.tds.non_filer",
            ),
        ),
    };
    let mut rows: Vec<(String, String)> = vec![
        (tr.t("voucher.tds.provision"), w.section.clone()),
        kind,
        (
            tr.t("voucher.tds.deductee"),
            format!(
                "{}, {basis_text}: {}%",
                w.deductee.label(),
                w.rate.0.normalize()
            ),
        ),
        (tr.t("voucher.tds.this_bill"), amount(w.base)),
        (
            tr.t(if w.nature.limited_by_month() {
                "voucher.tds.month"
            } else {
                "voucher.tds.year"
            }),
            amount(w.year_total),
        ),
    ];
    if let Some(nr) = &w.non_resident {
        rows.push((tr.t("voucher.tds.income_tax"), amount(nr.income_tax)));
        rows.push((tr.t("voucher.tds.surcharge"), amount(nr.surcharge)));
        rows.push((tr.t("voucher.tds.cess"), amount(nr.cess)));
    }
    rows.extend(advance_rows(tr, w));
    for c in &w.catch_up {
        rows.push((
            tr.tf("voucher.tds.caught_up", &[("voucher", &c.id)]),
            amount(c.tax),
        ));
    }
    grid(
        ui,
        &format!("voucher-tds-working-{index}"),
        &rows,
        &tr.t("voucher.tds.tax"),
        amount(w.total_tax),
    );
}
