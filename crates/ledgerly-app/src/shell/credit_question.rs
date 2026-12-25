//! The question about a party's credit (round s110): a voucher that would take a party past its
//! credit limit, or gives credit to a party with overdue bills, is asked about once, whichever
//! screen saves it.
//!
//! A save runs on the worker through [`run_asking`]. When the API holds it back
//! ([`ledgerly_api::Api::take_credit_question`]), nothing is written, the screen's ticket stays
//! open and the question goes to the shell, which draws it over the window. Yes (Y) runs the same
//! job again with the answer; No (N or Esc) gives the screen the refusal it would have had, and
//! the voucher stays on screen. The worker never waits for the answer, so other computers on the
//! same company go on working. When the figures changed in between, the question comes back with
//! the new ones. A company that refuses such vouchers never asks: the screen shows why.
//!
//! A save that takes stock below zero is asked about the same way, first
//! ([`ledgerly_api::Api::take_stock_question`]; the vendor's warning on negative stock,
//! <https://help.tallysolutions.com/f12-configurations-in-txns/>, read 2026-12-21). One save may
//! raise both questions, one after the other, so the answers given are kept until it is written.
//! Where no shell can draw the question the voucher is saved and the audit record says so.
//!
//! The vendor's window shows the amount and the limit and takes the voucher with the user's
//! acceptance or not (<https://help.tallysolutions.com/docs/te9rel66/Advanced_Features/Advanced_Accounting_Features/Credit_Limits.htm>,
//! read 2026-12-21); the words here are ours.

use std::sync::mpsc::Sender;

use egui::{Key, Modifiers, Ui};
use ledgerly_api::{Api, CreditExcess, OverdueBill, StockBelowZero};
use ledgerly_core::{DrCr, Outcome, SignedAmount};

use super::Shell;
use super::submit;
use crate::KeyHint;
use crate::i18n::Tr;
use crate::ui::ask::ask;
use crate::ui::format::{amount, date_in};
use crate::worker::{ApiWorker, Ticket, ticket_pair};

/// What answers the question: with the API, the job runs again with the user's yes; without, the
/// screen gets the refusal.
type Decide = Box<dyn FnOnce(Option<&mut Api>) + Send>;

/// What the user is asked.
#[derive(Debug)]
enum Question {
    /// Parties past their credit terms.
    Credit(Vec<CreditExcess>),
    /// Stock that would fall below zero.
    Stock(Vec<StockBelowZero>),
}

impl Question {
    fn title(&self) -> &'static str {
        match self {
            Question::Credit(_) => "credit.ask.title",
            Question::Stock(_) => "stock.ask.title",
        }
    }

    fn words(&self, tr: &Tr) -> String {
        match self {
            Question::Credit(parties) => question_words(parties, tr),
            Question::Stock(short) => stock_words(short, tr),
        }
    }
}

/// What the user has said yes to so far for one save.
#[derive(Debug, Clone, Default)]
struct Answers {
    credit: Option<Vec<CreditExcess>>,
    stock: Option<Vec<StockBelowZero>>,
}

impl Answers {
    /// Runs `job` with these answers.
    fn run<R>(&self, api: &mut Api, job: impl FnOnce(&mut Api) -> R) -> R {
        let with_credit = |api: &mut Api| match self.credit.clone() {
            Some(seen) => api.with_credit_accepted(seen, job),
            None => job(api),
        };
        if submit::has_shell() {
            api.with_stock_asked(self.stock.clone(), with_credit)
        } else {
            with_credit(api)
        }
    }
}

/// A save held back until the user answers.
pub(super) struct CreditAsked {
    question: Question,
    decide: Decide,
}

impl std::fmt::Debug for CreditAsked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreditAsked")
            .field("question", &self.question)
            .finish_non_exhaustive()
    }
}

/// Queues a job that may save a voucher. When the API asks about a party's credit or the stock
/// left, the ticket
/// stays pending until the user answers in the shell. The job then runs a second time, so what it
/// saved before the held voucher (an invoice's new batches) must not be sent again by it.
pub fn run_asking<R, F>(worker: &ApiWorker, job: F) -> Ticket<R>
where
    R: Send + 'static,
    F: FnMut(&mut Api) -> R + Send + 'static,
{
    let (reply, ticket) = ticket_pair();
    // A stopped worker drops the job and with it the sender: the ticket reports `Lost`.
    drop(worker.run(move |api| attempt(api, job, reply, Answers::default())));
    ticket
}

/// Runs `job` once with the answers given so far, and hands its reply over or raises the question.
fn attempt<R, F>(api: &mut Api, mut job: F, reply: Sender<R>, mut answers: Answers)
where
    R: Send + 'static,
    F: FnMut(&mut Api) -> R + Send + 'static,
{
    // A question left by a job that asked nobody is not this job's.
    drop(api.take_credit_question());
    drop(api.take_stock_question());
    let answer = answers.run(api, &mut job);
    let question = if let Some(short) = api.take_stock_question() {
        answers.stock = Some(short.clone());
        Question::Stock(short)
    } else if let Some(parties) = api.take_credit_question() {
        answers.credit = Some(parties.clone());
        Question::Credit(parties)
    } else {
        // The screen may have dropped its ticket; then the answer is not wanted.
        let _unwanted = reply.send(answer);
        return;
    };
    let decide: Decide = Box::new(move |api| match api {
        Some(api) => attempt(api, job, reply, answers),
        None => {
            let _unwanted = reply.send(answer);
        }
    });
    if let Err(unasked) = submit::raise_credit_question(CreditAsked { question, decide }) {
        (unasked.decide)(None);
    }
}

/// A balance with its side; the side is left off zero.
fn sided(a: SignedAmount) -> String {
    if a.amount.is_zero() {
        return amount(a.amount);
    }
    let side = match a.side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    format!("{} {side}", amount(a.amount))
}

/// How many bills are overdue, and the oldest.
fn overdue_words(party: &str, bills: &[OverdueBill], tr: &Tr) -> Option<String> {
    let oldest = bills.first()?;
    Some(tr.tf(
        if bills.len() == 1 {
            "credit.ask.overdue_one"
        } else {
            "credit.ask.overdue_many"
        },
        &[
            ("party", party),
            ("count", &bills.len().to_string()),
            ("bill", &oldest.name),
            ("amount", &amount(oldest.open)),
            ("due", &date_in(oldest.due, tr)),
        ],
    ))
}

/// The words of the question: for each party its balance, this voucher, the limit and the excess,
/// then its overdue bills.
#[must_use]
pub fn question_words(parties: &[CreditExcess], tr: &Tr) -> String {
    let mut out = Vec::new();
    for p in parties {
        if let (Some(limit), false) = (p.limit, p.excess.is_zero()) {
            out.push(tr.tf(
                "credit.ask.over",
                &[
                    ("party", &p.party),
                    ("excess", &amount(p.excess)),
                    ("balance", &sided(p.balance)),
                    ("voucher", &sided(p.voucher)),
                    ("after", &sided(p.after)),
                    ("limit", &amount(limit)),
                ],
            ));
            if !p.post_dated.is_zero() {
                out.push(tr.tf(
                    "credit.ask.post_dated",
                    &[("amount", &amount(p.post_dated))],
                ));
            }
        }
        match &p.overdue {
            Outcome::Value(bills) => out.extend(overdue_words(&p.party, bills, tr)),
            Outcome::Unsupported(u) => out.push(tr.tf(
                "credit.ask.unread",
                &[("party", &p.party), ("why", &u.reason)],
            )),
        }
    }
    out.push(tr.t("credit.ask.recorded"));
    out.join("\n\n")
}

/// What falls short, one sentence each: the item and its place, by how much and when, and what is
/// there without the change.
pub(super) fn short_words(short: &[StockBelowZero], tr: &Tr) -> String {
    let qty = |q: ledgerly_core::Decimal, unit: &str| {
        format!("{} {unit}", q.normalize()).trim_end().to_owned()
    };
    let lines: Vec<String> = short
        .iter()
        .map(|s| {
            let place = match (&s.godown, &s.batch) {
                (Some(godown), Some(batch)) => {
                    format!("{} \u{b7} {godown} \u{b7} {batch}", s.item)
                }
                (Some(place), None) | (None, Some(place)) => format!("{} \u{b7} {place}", s.item),
                (None, None) => s.item.clone(),
            };
            tr.tf(
                "stock.ask.short",
                &[
                    ("item", &place),
                    ("short", &qty(s.after.abs(), &s.unit)),
                    ("date", &date_in(s.date, tr)),
                    ("before", &qty(s.before, &s.unit)),
                ],
            )
        })
        .collect();
    lines.join("\n")
}

/// The words of the question about stock.
fn stock_words(short: &[StockBelowZero], tr: &Tr) -> String {
    [
        short_words(short, tr),
        tr.t("stock.ask.recorded"),
        tr.t("stock.ask.setting"),
    ]
    .join("\n\n")
}

/// The question's keys, in the words of its buttons.
pub(super) fn keys(tr: &Tr) -> Vec<KeyHint> {
    vec![
        KeyHint::new("Y", tr.t("credit.ask.yes")),
        KeyHint::new("N", tr.t("credit.ask.no")),
    ]
}

impl Shell {
    /// Draws the open credit question and takes its answer. Runs before the screen, which sees no
    /// key while it is open. Enter does not answer it: the Enter that saved the voucher may still
    /// be held down.
    pub(super) fn credit_question_frame(&mut self, ui: &Ui) {
        if self.credit_question.is_none() {
            self.credit_question = submit::take_credit_question();
        }
        let Some(asked) = self.credit_question.take() else {
            return;
        };
        let mut answer = ask(
            ui,
            &self.tr.t(asked.question.title()),
            &asked.question.words(&self.tr),
            Some((&self.tr.t("credit.ask.yes"), "Y")),
            Some((&self.tr.t("credit.ask.no"), "N")),
        );
        ui.input_mut(|i| {
            answer.yes |= i.consume_key(Modifiers::NONE, Key::Y);
            answer.no |= i.consume_key(Modifiers::NONE, Key::N)
                || i.consume_key(Modifiers::NONE, Key::Escape);
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Paste(_)
                )
            });
        });
        let decide = asked.decide;
        if answer.no {
            decide(None);
        } else if answer.yes {
            if let Some(worker) = self.app_ctx.api.as_ref() {
                drop(worker.run(move |api| decide(Some(api))));
            }
        } else {
            self.credit_question = Some(CreditAsked {
                question: asked.question,
                decide,
            });
        }
        crate::ui::skeleton::poll_repaint(ui.ctx());
    }

    /// The words of the open question about credit or stock, for tests and the capture tool.
    #[must_use]
    pub fn credit_question_text(&self) -> Option<String> {
        self.credit_question
            .as_ref()
            .map(|asked| asked.question.words(&self.tr))
    }
}
