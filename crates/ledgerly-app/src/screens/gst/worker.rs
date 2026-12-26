//! Worker mode of the GST screen: GSTR-1 and GSTR-3B come from `Api::gstr1` and `Api::gstr3b`,
//! run on the API worker, and are shown as the engine returned them (rule C4).
//!
//! * An `Unsupported` answer is shown with [`unsupported_text`](crate::screens::wire::unsupported_text)
//!   and no figure.
//! * A failed call is shown as unsupported with the error text, and kept in
//!   [`GstScreen::load_error`]; no table is built from a failed call.
//! * The screen sums nothing. The figures are rows the return already holds: the B2B invoice
//!   values and the HSN summary (Table 12) for GSTR-1, and the 3.1(a) and 4(A)(5) amounts for
//!   GSTR-3B. A GSTR-1 table this screen does not draw is named in [`Figures::notes`], never
//!   dropped silently (rule A9 in spirit: nothing disappears without a word).

use std::collections::{BTreeMap, VecDeque};

use ledgerly_api::{
    Api, Bucket as ApiBucket, BucketedVoucher, Gstr1Return, Gstr2bReconciliation, Gstr3bPayment,
    Gstr3bPaymentAnswers, Gstr3bTaxAmounts, Gstr3bWorking, HsnSplit, ItcTable4, MatchLevel,
    ReconState,
};
use ledgerly_core::format::format_inr;
use ledgerly_core::{Date, Gstin, Outcome, Paise, Period, Unsupported, VoucherId};

use super::{
    Bucket, ExceptionItem, Feed, GstScreen, GstTab, ImsAction, MatchState, ReconRow, date_cell,
};
use crate::screens::wire::{Done, Latest, unsupported_text};
use crate::worker::ApiWorker;

/// One figure of a return, with the words that name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureRow {
    /// What the figure is, for example `Table 3.1(a) taxable value`.
    pub label: String,
    /// The amount, exactly as the return holds it.
    pub amount: Paise,
}

/// The figures of one return, and the parts of it this screen does not draw.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Figures {
    /// The figures, in display order.
    pub rows: Vec<FigureRow>,
    /// Lines about what is not shown here, or about the return as a whole.
    pub notes: Vec<String>,
}

/// What the worker brings back for one period.
#[derive(Debug)]
struct GstAnswer {
    /// The period the figures are for: the month asked for, or its quarter for a quarterly
    /// filer.
    period: Period,
    /// How often the company files (monthly when it never chose).
    filing: Result<ledgerly_api::GstFiling, String>,
    gstr1: Result<Outcome<Gstr1Return>, String>,
    /// The vouchers of the GSTR-1 by type, number and date.
    names: BTreeMap<VoucherId, String>,
    /// The vouchers in the GSTR-1 to check before filing, one line each.
    check_lines: Vec<String>,
    /// What both returns say of the stock journals they do not check (round s110).
    unchecked: Option<String>,
    hsn_split: Result<Outcome<HsnSplit>, String>,
    gstr3b: Result<Outcome<Gstr3bWorking>, String>,
    /// What earlier returns recorded as filed add to both returns (round s111).
    earlier: Result<ledgerly_api::EarlierReturns, String>,
    payment: Result<Outcome<Gstr3bPayment>, String>,
    /// The payment answers stored for the registration and month (round s70).
    answers: Result<Gstr3bPaymentAnswers, String>,
    recon: Result<Outcome<Gstr2bReconciliation>, String>,
}

/// A change to the company file the screen asks the worker for, one at a time.
#[derive(Debug)]
enum Op {
    /// IMS actions the user chose, in the order chosen.
    Actions(Vec<(Gstin, String, ImsAction)>),
    /// A 2B file the user picked: its name and text.
    Import(String, String),
    /// Mark GSTR-3B for the period filed on this day.
    MarkFiled(Date),
    /// Save the payment answers of this registration and month (round s70). They are named here,
    /// not taken from the screen, so a change of month cannot move the answers to another one.
    /// The answers for a registration and month: as the form opened them, and as typed.
    SaveAnswers(Gstin, Period, Box<[Gstr3bPaymentAnswers; 2]>),
}

/// What an [`Op`] came to.
#[derive(Debug)]
enum OpDone {
    Actions(Vec<String>),
    Import(Result<Outcome<usize>, String>, String),
    MarkFiled(Result<Outcome<()>, String>),
    /// The registration and month the payment answers were saved for, and how it went.
    SaveAnswers((Gstin, Period), Result<Outcome<()>, String>),
}

/// The load a worker-mode screen has asked for and the call that is running.
#[derive(Debug, Default)]
pub(super) struct GstRun {
    want: Option<(Gstin, Period)>,
    latest: Latest<GstAnswer>,
    error: Option<String>,
    /// The return last asked for, which the JSON export builds from.
    scope: Option<(Gstin, Period)>,
    /// The user asked for the GSTR-1 JSON; the next tick starts it.
    export_want: bool,
    /// The GSTR-1 JSON call (`Api::gstr1_json`), which the engine refuses while a voucher is held.
    export: Latest<Result<Outcome<String>, String>>,
    /// The file name the JSON is saved under, fixed when the call starts.
    export_name: String,
    /// Actions chosen and not yet handed to the worker.
    actions: Vec<(Gstin, String, ImsAction)>,
    /// Changes waiting for the worker, oldest first.
    queue: VecDeque<Op>,
    /// The change running on the worker.
    op: Latest<OpDone>,
}

fn fetch(api: &Api, gstin: &Gstin, asked: Period) -> GstAnswer {
    let filing = api
        .gst_filing_of(gstin)
        .map(|f| f.unwrap_or(ledgerly_api::GstFiling::Monthly))
        .map_err(|e| e.to_string());
    // A quarterly filer's return is the quarter the month asked for falls in (round s39).
    let period = match filing {
        Ok(ledgerly_api::GstFiling::Quarterly) => {
            crate::shell::navigate::gst_quarter(asked.from()).unwrap_or(asked)
        }
        Ok(ledgerly_api::GstFiling::Monthly) | Err(_) => asked,
    };
    let gstr1 = api.gstr1(gstin, period).map_err(|e| e.to_string());
    let (names, check_lines) = match &gstr1 {
        Ok(Outcome::Value(ret)) => (
            api.gstr1_voucher_names(ret).unwrap_or_default(),
            // A failure to name them must not hide that there is something to check.
            api.gstr1_check_lines(ret)
                .unwrap_or_else(|_| ret.to_check.iter().map(|(_, why)| why.clone()).collect()),
        ),
        Ok(Outcome::Unsupported(_)) | Err(_) => (BTreeMap::new(), Vec::new()),
    };
    GstAnswer {
        period,
        filing,
        gstr1,
        names,
        check_lines,
        unchecked: match api.unchecked_stock_journals(period) {
            Ok(Outcome::Value(line)) => line,
            // A failure to name them must not hide that they are not checked.
            Ok(Outcome::Unsupported(u)) => Some(u.reason),
            Err(e) => Some(e.to_string()),
        },
        hsn_split: api
            .gstr1_hsn_split(gstin, period)
            .map_err(|e| e.to_string()),
        gstr3b: api.gstr3b(gstin, period).map_err(|e| e.to_string()),
        earlier: api
            .earlier_returns(gstin, period)
            .map_err(|e| e.to_string()),
        payment: api.gstr3b_payment(gstin, period).map_err(|e| e.to_string()),
        answers: api
            .gstr3b_payment_answers(gstin, period)
            .map_err(|e| e.to_string()),
        recon: api
            .gstr2b_reconciliation(gstin, period)
            .map_err(|e| e.to_string()),
    }
}

impl GstRun {
    /// `true` once a return was asked for, so changes can be kept in the company file.
    pub(super) fn has_scope(&self) -> bool {
        self.scope.is_some()
    }

    /// Notes an IMS action to be kept in the company file.
    pub(super) fn queue_action(&mut self, supplier: Gstin, number: String, action: ImsAction) {
        if self.scope.is_some() {
            self.actions.push((supplier, number, action));
        }
    }

    /// The return last asked for: the company's GSTIN and the period.
    pub(super) fn scope(&self) -> Option<(Gstin, Period)> {
        self.scope.clone()
    }

    /// The period last asked for.
    pub(super) fn requested_period(&self) -> Option<Period> {
        self.scope.as_ref().map(|(_, period)| *period)
    }

    /// Forgets a load in flight and any error, so an answer for another period cannot land.
    pub(super) fn clear_answer(&mut self) {
        self.latest = Latest::default();
        self.error = None;
    }
}

impl GstScreen {
    /// The return last asked for, which an explanation is asked about.
    pub(super) fn run_scope(&self) -> Option<(Gstin, Period)> {
        self.run.scope()
    }

    /// Asks for GSTR-1 and GSTR-3B of `gstin` for `period`. The next [`GstScreen::tick`] sends
    /// the request to the API worker. Another registration or month drops the payment answers
    /// read for the one before, and their form.
    pub fn request_load(&mut self, gstin: Gstin, period: Period) {
        let asked = Some((gstin.clone(), period));
        if self.run.scope != asked {
            self.answers = None;
            self.answers_form = None;
        }
        self.run.scope = asked;
        self.run.want = Some((gstin, period));
    }

    /// Asks for the GSTR-1 JSON of the loaded return. The next [`GstScreen::tick`] builds it, and
    /// the screen then offers to save it. Nothing is checked here; see
    /// [`GstScreen::export_blocked_reason`] for the checks the screen makes first.
    pub(super) fn request_json(&mut self) {
        self.run.export_want = true;
    }

    /// Why the GSTR-1 JSON cannot be exported now, or `None` when it can be asked for: the tab is
    /// not GSTR-1, no return is loaded, GSTR-1 is still loading, or the engine could not build it.
    /// The engine's own refusal (a voucher that must be fixed first) is not repeated here: the
    /// JSON call returns it, and it is shown as a note.
    #[must_use]
    pub fn export_blocked_reason(&self) -> Option<String> {
        if self.tab != GstTab::Gstr1 {
            return Some(self.tr.t("gst.blocked.tab"));
        }
        if self.run.scope.is_none() {
            return Some(self.tr.t("gst.blocked.no_return"));
        }
        match &self.gstr1 {
            Feed::NotLoaded => Some(self.tr.t("gst.blocked.loading")),
            Feed::Unsupported(u) => Some(unsupported_text(u)),
            Feed::Loaded(_) => None,
        }
    }

    /// The JSON the user asked for, with its file name, once it is built.
    pub fn take_json_export(&mut self) -> Option<(String, String)> {
        self.export_json.take()
    }

    /// `true` while a load waits for the worker or runs on it.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.run.want.is_some() || self.run.latest.is_pending()
    }

    /// `true` while a change (an IMS action, an import, a filing mark) waits for the worker or
    /// runs on it.
    #[must_use]
    pub fn has_pending_changes(&self) -> bool {
        !self.run.actions.is_empty() || !self.run.queue.is_empty() || self.run.op.is_pending()
    }

    /// Why the last load failed (an error, not an unsupported return), when it did.
    #[must_use]
    pub fn load_error(&self) -> Option<&str> {
        self.run.error.as_deref()
    }

    /// The figures of the GSTR-1 or GSTR-3B tab; `None` for the reconciliation tab.
    #[must_use]
    pub fn figures(&self, tab: GstTab) -> Option<&Figures> {
        match tab {
            GstTab::Gstr1 => Some(&self.figures1),
            GstTab::Gstr3b => Some(&self.figures3b),
            GstTab::Reconciliation => None,
        }
    }

    /// The text shown in place of the `tab` table when the engine could not build it, written
    /// by [`unsupported_text`]. `None` when the tab has data, has not been loaded, or is the
    /// reconciliation tab.
    #[must_use]
    pub fn unsupported_line(&self, tab: GstTab) -> Option<String> {
        let feed = match tab {
            GstTab::Gstr1 => &self.gstr1,
            GstTab::Gstr3b => &self.gstr3b,
            GstTab::Reconciliation => return None,
        };
        match feed {
            Feed::Unsupported(u) => Some(unsupported_text(u)),
            Feed::NotLoaded | Feed::Loaded(_) => None,
        }
    }

    /// Asks the user for a 2B file (Ctrl+O, or the button) and queues it for import. A cancelled
    /// dialog does nothing. The file is read here; the engine reads and checks it on the worker.
    pub(super) fn request_import(&mut self) {
        if self.run.scope.is_none() {
            self.notice = Some(crate::i18n::lit(
                "No company is open, so no 2B file can be imported.",
            ));
            return;
        }
        if let Some(filed) = self.filed_on {
            self.notice = Some(format!(
                "GSTR-3B for this period was filed on {}; its 2B file is final.",
                date_cell(Some(filed))
            ));
            return;
        }
        let Some(path) = crate::ui::dialogs::open_file("Import 2B JSON", &[("GSTR-2B", &["json"])])
        else {
            return;
        };
        let name = path.file_name().map_or_else(
            || "2B file".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        match std::fs::read_to_string(&path) {
            Ok(text) => self.run.queue.push_back(Op::Import(name, text)),
            Err(e) => {
                self.notice = Some(format!(
                    "The file could not be read: {}",
                    crate::i18n::stopped(&e.to_string())
                ));
            }
        }
    }

    /// Marks GSTR-3B for the period filed today. Final: the period's actions lock.
    pub(super) fn request_mark_filed(&mut self) {
        if self.run.scope.is_none() {
            self.notice = Some(crate::i18n::lit(
                "No company is open, so nothing can be marked filed.",
            ));
            return;
        }
        self.run
            .queue
            .push_back(Op::MarkFiled(crate::shell::navigate::today()));
    }

    /// Shows a finished change and starts the next one waiting.
    fn tick_ops(&mut self, worker: Option<&ApiWorker>) {
        match self.run.op.poll() {
            Some(Done::Ready(done)) => self.apply_done(done),
            Some(Done::Lost) => {
                self.notice = Some(crate::i18n::lit(
                    "The background worker stopped before the change was saved.",
                ));
            }
            None => {}
        }
        if !self.run.actions.is_empty() {
            let actions = std::mem::take(&mut self.run.actions);
            self.run.queue.push_back(Op::Actions(actions));
        }
        if self.run.op.is_pending() {
            return;
        }
        let Some(op) = self.run.queue.pop_front() else {
            return;
        };
        let (Some(handle), Some((gstin, period))) = (worker, self.run.scope.clone()) else {
            self.notice = Some(crate::i18n::lit(
                "No company is open, so nothing was saved.",
            ));
            return;
        };
        // The payment answers are typed in a form; the rest is a click or a file.
        let typed = matches!(op, Op::SaveAnswers(..));
        let job = move |api: &mut ledgerly_api::Api| match op {
            Op::Actions(list) => OpDone::Actions(
                list.into_iter()
                    .filter_map(|(supplier, number, action)| {
                        api.set_ims_action(
                            &gstin,
                            period,
                            supplier.as_str(),
                            &number,
                            to_engine(action),
                        )
                        .err()
                        .map(|e| format!("{number}: {e}"))
                    })
                    .collect(),
            ),
            Op::Import(name, text) => OpDone::Import(
                api.import_gstr2b(&gstin, period, &name, &text)
                    .map_err(|e| e.to_string()),
                name,
            ),
            Op::MarkFiled(day) => OpDone::MarkFiled(
                api.mark_gstr3b_filed(&gstin, period, day)
                    .map_err(|e| e.to_string()),
            ),
            Op::SaveAnswers(of, month, answers) => {
                let [opened, typed] = *answers;
                let saved = crate::shell::submit::save_opened(
                    api,
                    "gst.answers.name",
                    &opened,
                    |api| api.gstr3b_payment_answers(&of, month),
                    |api| api.set_gstr3b_payment_answers(&of, month, &typed),
                );
                OpDone::SaveAnswers((of, month), saved)
            }
        };
        if typed {
            self.run.op.save(handle, job);
        } else {
            self.run.op.start(handle, job);
        }
    }

    fn apply_done(&mut self, done: OpDone) {
        let Some((gstin, period)) = self.run.scope.clone() else {
            return;
        };
        match done {
            OpDone::Actions(failed) => {
                if !failed.is_empty() {
                    self.notice = Some(format!(
                        "An IMS action was not saved: {}.",
                        crate::i18n::unstopped(&failed.join("; "))
                    ));
                    self.request_load(gstin, period);
                }
            }
            OpDone::Import(Ok(Outcome::Value(count)), name) => {
                self.import_error = None;
                self.notice = Some(format!(
                    "Imported {name}: {count} document(s). Nothing was sent anywhere."
                ));
                self.request_load(gstin, period);
            }
            OpDone::Import(Ok(Outcome::Unsupported(u)), _) => {
                self.import_error = Some(unsupported_text(&u));
            }
            OpDone::Import(Err(message), _) => self.import_error = Some(message),
            OpDone::MarkFiled(Ok(Outcome::Value(()))) => {
                self.notice =
                    Some("GSTR-3B marked filed. This period's IMS actions are final.".to_owned());
                self.request_load(gstin, period);
            }
            OpDone::MarkFiled(Ok(Outcome::Unsupported(u))) => {
                self.notice = Some(unsupported_text(&u));
            }
            OpDone::MarkFiled(Err(message)) => self.notice = Some(message),
            OpDone::SaveAnswers(of, done) => self.answers_saved(&of, done),
        }
    }

    /// Queues the payment answers of the form for saving. The form stays open until the engine
    /// has answered, so a refusal can be read next to the typed values.
    pub(super) fn queue_answers(&mut self, answers: Gstr3bPaymentAnswers) {
        let opened = self.answers_opened;
        let Some((gstin, period)) = self.run.scope.clone() else {
            self.notice = Some(self.tr.t("gst.answers.no_return"));
            return;
        };
        self.run
            .queue
            .push_back(Op::SaveAnswers(gstin, period, Box::new([opened, answers])));
    }

    /// Shows what saving the answers came to: on success the form closes and the working is
    /// built again; a refusal or an error is said and the form stays. `of` is the registration
    /// and month they were saved for: with another one on show by now, its form is left alone.
    fn answers_saved(&mut self, of: &(Gstin, Period), done: Result<Outcome<()>, String>) {
        match done {
            Ok(Outcome::Value(())) => {
                self.notice = Some(self.tr.t("gst.answers.saved"));
                if self.run.scope.as_ref() == Some(of) {
                    self.answers_form = None;
                    self.request_load(of.0.clone(), of.1);
                }
            }
            Ok(Outcome::Unsupported(u)) => self.notice = Some(unsupported_text(&u)),
            Err(message) => self.notice = Some(message),
        }
    }

    /// Advances the load by one step: shows a finished answer, then sends a waiting request to
    /// `worker`. With no worker the request is dropped and the screen says no company is open.
    pub fn tick(&mut self, worker: Option<&ApiWorker>) {
        match self.run.latest.poll() {
            Some(Done::Ready(answer)) => self.apply_answer(answer),
            Some(Done::Lost) => {
                self.run.error =
                    Some("the background worker stopped before the return was built".to_owned());
            }
            None => {}
        }
        self.tick_export(worker);
        self.tick_ops(worker);
        self.explain.tick(worker);
        if let Some(said) = self.explain.take_said() {
            self.notice = Some(said);
        }
        if self.run.want.is_none() && self.run.latest.is_stale() {
            self.run.want = self.run.scope.clone();
        }
        let Some((gstin, period)) = self.run.want.take() else {
            return;
        };
        let Some(handle) = worker else {
            self.run.error = Some("no company is open, so no return can be built".to_owned());
            return;
        };
        self.run
            .latest
            .start(handle, move |api| fetch(api, &gstin, period));
    }

    /// Shows a finished JSON answer, then starts a requested JSON call on `worker`.
    fn tick_export(&mut self, worker: Option<&ApiWorker>) {
        match self.run.export.poll() {
            Some(Done::Ready(Ok(Outcome::Value(json)))) => {
                self.export_json = Some((self.run.export_name.clone(), json));
            }
            Some(Done::Ready(Ok(Outcome::Unsupported(u)))) => {
                self.notice = Some(unsupported_text(&u));
            }
            Some(Done::Ready(Err(message))) => {
                self.notice = Some(format!("The JSON could not be built: {message}"));
            }
            Some(Done::Lost) => {
                self.notice =
                    Some("The background worker stopped before the JSON was built.".to_owned());
            }
            None => {}
        }
        if !self.run.export_want {
            return;
        }
        self.run.export_want = false;
        let Some((gstin, period)) = self.run.scope.clone() else {
            self.notice = Some(crate::i18n::lit(
                "No return is loaded, so there is no JSON to export.",
            ));
            return;
        };
        let Some(handle) = worker else {
            self.notice = Some(crate::i18n::lit(
                "No company is open, so no JSON can be built.",
            ));
            return;
        };
        let from = period.from();
        self.run.export_name = format!(
            "gstr1-{:04}-{:02}.json",
            from.year(),
            u8::from(from.month())
        );
        self.run.export.start(handle, move |api| {
            api.gstr1_json(&gstin, period).map_err(|e| e.to_string())
        });
    }

    /// Takes the company's filing frequency and the period the answer is for: a quarterly
    /// filer's month becomes its quarter (round s39).
    fn apply_filing(&mut self, answer: &GstAnswer) {
        match &answer.filing {
            Ok(filing) => self.filing = *filing,
            Err(message) => {
                self.run.error = Some(format!("GST filing frequency: {message}"));
            }
        }
        if let Some((gstin, asked)) = self.run.scope.clone()
            && asked != answer.period
        {
            self.run.scope = Some((gstin, answer.period));
            self.period_label = crate::shell::navigate::return_label(answer.period);
        }
    }

    fn apply_answer(&mut self, answer: GstAnswer) {
        self.run.error = None;
        self.apply_filing(&answer);
        self.agreement = agreement_line(&answer);
        let (added_to_1, added_to_3b) = earlier_lines(&answer.earlier);
        match answer.gstr1 {
            Ok(Outcome::Value(ret)) => {
                let items = ret
                    .buckets
                    .iter()
                    .map(|b| {
                        let mut item = exception_item(b, &answer.names);
                        if let Some((_, why)) = ret.to_check.iter().find(|(id, _)| *id == b.voucher)
                        {
                            item.detail = check_line(why);
                        }
                        item
                    })
                    .collect();
                self.set_gstr1(Feed::Loaded(items));
                self.set_held(held_back(&ret.buckets));
                self.figures1 = gstr1_figures(&ret);
                self.figures1.notes.extend(advance_refund_note(&ret));
                let first = answer
                    .unchecked
                    .iter()
                    .chain(&answer.check_lines)
                    .chain(&added_to_1);
                put_first(&mut self.figures1, first);
                // Table 12 as its B2B and B2C tabs when the engine gives them; an error in the
                // split leaves the one Table 12 row and says why.
                let split = match &answer.hsn_split {
                    Ok(split) => split.clone(),
                    Err(message) => {
                        self.run.error = Some(format!("GSTR-1 Table 12 tabs: {message}"));
                        Outcome::unsupported("Table 12 in B2B and B2C tabs", message.clone())
                    }
                };
                match ret.sections_with_hsn_split(&split) {
                    Ok(sections) => self.set_sections(sections),
                    Err(e) => {
                        self.clear_sections();
                        self.run.error = Some(format!("GSTR-1 sections: {e}"));
                    }
                }
            }
            Ok(Outcome::Unsupported(u)) => {
                self.set_gstr1(Feed::Unsupported(u));
                self.clear_sections();
                self.figures1 = Figures::default();
            }
            Err(message) => {
                self.set_gstr1(failed("GSTR-1", &message));
                self.clear_sections();
                self.figures1 = Figures::default();
                self.run.error = Some(format!("GSTR-1: {message}"));
            }
        }
        self.apply_recon(answer.recon);
        self.apply_answers(answer.answers);
        match answer.gstr3b {
            Ok(Outcome::Value(working)) => {
                self.apply_working(&working, answer.payment);
                let first = answer.unchecked.iter().chain(&added_to_3b);
                put_first(&mut self.figures3b, first);
            }
            Ok(Outcome::Unsupported(u)) => {
                self.set_gstr3b(Feed::Unsupported(u));
                self.figures3b = Figures::default();
                self.lines3b = Vec::new();
            }
            Err(message) => {
                self.set_gstr3b(failed("GSTR-3B", &message));
                self.figures3b = Figures::default();
                self.lines3b = Vec::new();
                self.run.error = Some(format!("GSTR-3B: {message}"));
            }
        }
    }
}

impl GstScreen {
    /// Shows the GSTR-3B working with the payment of tax the engine worked out (or the reason it
    /// did not) and how Rule 86B stood.
    fn apply_working(
        &mut self,
        working: &Gstr3bWorking,
        payment: Result<Outcome<Gstr3bPayment>, String>,
    ) {
        self.set_gstr3b(Feed::Loaded(Vec::new()));
        self.figures3b = gstr3b_figures(working);
        let payment = match payment {
            Ok(p) => p,
            Err(message) => {
                Outcome::unsupported("Payment of tax", format!("it could not be read: {message}"))
            }
        };
        let notes = &mut self.figures3b.notes;
        if working.outward_below_zero() || working.untaxed_below_zero() {
            notes.push(self.tr.t("gst.3b.below_zero_note"));
        }
        if let Some(note) = super::look::payment_note(&payment) {
            notes.push(note);
        }
        if let Some(hint) = super::look::payment_answer_hint(&payment, &self.tr) {
            notes.push(hint);
        }
        if let Outcome::Value(p) = &payment {
            notes.extend(super::look::rule_37_payment_line(working, &self.tr));
            notes.extend(super::look::rule_86b_line(p.rule_86b, &self.tr));
            if p.credit_closing.is_some() {
                notes.push(self.tr.t("gst.3b.closing_note"));
            }
        }
        self.lines3b = super::look::gstr3b_lines_with_payment(working, &payment);
    }

    /// Keeps the payment answers stored for the month, whether or not its return could be built.
    /// Answers that could not be read are not taken as none.
    fn apply_answers(&mut self, answers: Result<Gstr3bPaymentAnswers, String>) {
        match answers {
            Ok(stored) => self.answers = Some(stored),
            Err(message) => {
                self.answers = None;
                self.run.error = Some(format!("GSTR-3B payment answers: {message}"));
            }
        }
    }

    /// Shows the reconciliation the engine returned: its rows, the file and the filing day.
    fn apply_recon(&mut self, recon: Result<Outcome<Gstr2bReconciliation>, String>) {
        match recon {
            Ok(Outcome::Value(rec)) => {
                self.recon_file.clone_from(&rec.file_name);
                self.filed_on = rec.filed_on;
                let rows: Result<Vec<ReconRow>, String> = rec.rows.iter().map(recon_row).collect();
                match rows {
                    Ok(rows) => self.set_recon(Feed::Loaded(rows)),
                    Err(message) => self.set_recon(failed("The 2B reconciliation", &message)),
                }
            }
            Ok(Outcome::Unsupported(u)) => self.set_recon(Feed::Unsupported(u)),
            Err(message) => self.set_recon(failed("The 2B reconciliation", &message)),
        }
    }
}

/// The screen's row for one reconciliation row the engine returned. Nothing is computed here.
fn recon_row(r: &ledgerly_api::Gstr2bRow) -> Result<ReconRow, String> {
    let gstin = Gstin::parse(&r.supplier_gstin).map_err(|e| {
        format!(
            "the 2B file names the supplier GSTIN {} of document {}, which is not a valid GSTIN ({e})",
            r.supplier_gstin, r.doc_number
        )
    })?;
    let (state, bucket, level) = match r.state {
        ReconState::Matched => (
            MatchState::Matched,
            Bucket::Ready,
            Some(match r.level {
                MatchLevel::Exact => "Exact",
                MatchLevel::Normalised => "Normalised",
                MatchLevel::Tolerance => "Tolerance",
                MatchLevel::Unmatched => "Rule",
            }),
        ),
        ReconState::ValueDiffers => (MatchState::ValueDiffers, Bucket::Mismatch, Some("Rule")),
        ReconState::DateDiffers => (MatchState::DateDiffers, Bucket::Mismatch, Some("Rule")),
        ReconState::NotInBooks => (MatchState::NotInBooks, Bucket::NeedsCorrection, None),
        ReconState::PossibleDuplicate => (MatchState::PossibleDuplicate, Bucket::Mismatch, None),
        ReconState::NotComparable => (MatchState::NotComparable, Bucket::Mismatch, Some("Rule")),
    };
    Ok(ReconRow {
        supplier: r.supplier_name.clone(),
        gstin,
        invoice_no: r.doc_number.clone(),
        books_date: r.books.map(|b| b.date),
        portal_date: Some(r.portal.date),
        taxable_books: r.books.and_then(|b| b.taxable),
        taxable_2b: r.portal.taxable,
        tax_books: r.books.and_then(|b| b.tax),
        tax_2b: r.portal.tax,
        difference: r.difference,
        state,
        bucket,
        suggested: from_engine(r.suggested),
        voucher: r.voucher,
        total_books: r.books.and_then(|b| b.total),
        total_2b: r.portal.total,
        stored_action: r.action.map(from_engine),
        level,
        reverse_charge: r.reverse_charge == Some(true),
    })
}

fn to_engine(action: ImsAction) -> ledgerly_api::ImsAction {
    match action {
        ImsAction::Accept => ledgerly_api::ImsAction::Accept,
        ImsAction::Reject => ledgerly_api::ImsAction::Reject,
        ImsAction::Pending => ledgerly_api::ImsAction::Pending,
    }
}

fn from_engine(action: ledgerly_api::ImsAction) -> ImsAction {
    match action {
        ledgerly_api::ImsAction::Accept => ImsAction::Accept,
        ledgerly_api::ImsAction::Reject => ImsAction::Reject,
        ledgerly_api::ImsAction::Pending => ImsAction::Pending,
    }
}

/// A failed call, shown the way an unsupported one is, with the error as the reason.
fn failed<T>(what: &str, message: &str) -> Feed<T> {
    Feed::Unsupported(Unsupported {
        what: format!("{what} could not be built"),
        reason: message.to_owned(),
    })
}

/// The vouchers of the section table's "held" row: not in the tables and not right yet
/// (`Gstr1Return::sections` counts the same ones).
fn held_back(buckets: &[BucketedVoucher]) -> Vec<VoucherId> {
    buckets
        .iter()
        .filter(|b| {
            !b.in_tables && matches!(b.bucket, ApiBucket::NeedsCorrection | ApiBucket::Mismatch)
        })
        .map(|b| b.voucher)
        .collect()
}

/// The line that compares GSTR-1 with GSTR-3B 3.1(a), when both were worked out.
fn agreement_line(answer: &GstAnswer) -> Option<String> {
    match (&answer.gstr1, &answer.gstr3b) {
        (Ok(Outcome::Value(ret)), Ok(Outcome::Value(working))) => {
            let earlier = answer.earlier.clone().unwrap_or_default();
            Some(match ret.taxable_vs_gstr3b_of_period(working, &earlier) {
                Ok(Outcome::Value(a)) => super::look::agreement_text(&a),
                Ok(Outcome::Unsupported(u)) => {
                    crate::i18n::tf("gst.agreement.unsupported", &[("reason", &u.reason)])
                }
                Err(e) => crate::i18n::tf("gst.agreement.error", &[("error", &e.to_string())]),
            })
        }
        _ => None,
    }
}

/// The lines on what earlier returns add, for GSTR-1 and for GSTR-3B (round s111). None when there
/// is nothing, as for a company that records no filed return.
fn earlier_lines(
    earlier: &Result<ledgerly_api::EarlierReturns, String>,
) -> (Vec<String>, Vec<String>) {
    use crate::i18n::tf;
    let e = match earlier {
        Ok(e) => e,
        Err(message) => {
            let line = tf("gst.earlier.error", &[("error", message)]);
            return (vec![line.clone()], vec![line]);
        }
    };
    let (mut one, mut three_b) = (Vec::new(), Vec::new());
    if e.listed > 0 {
        let count = e.listed.to_string();
        one.push(tf("gst.earlier.gstr1", &[("count", &count)]));
    }
    if e.entries > 0 {
        let count = e.entries.to_string();
        three_b.push(tf("gst.earlier.gstr3b", &[("count", &count)]));
    }
    if e.paid_there > 0 {
        let count = e.paid_there.to_string();
        three_b.push(tf("gst.earlier.paid_there", &[("count", &count)]));
    }
    if e.left_out > 0 {
        let line = tf(
            "gst.earlier.left_out",
            &[
                ("count", &e.left_out.to_string()),
                ("reason", e.first_left_out.as_deref().unwrap_or_default()),
            ],
        );
        one.push(line.clone());
        three_b.push(line);
    }
    (one, three_b)
}

/// Puts the lines to check before filing above the notes of `figures`.
fn put_first<'a>(figures: &mut Figures, lines: impl Iterator<Item = &'a String>) {
    let lines = lines.map(|line| check_line(line));
    figures.notes.splice(0..0, lines);
}

/// A line about a voucher that is in the return and should be checked before filing.
fn check_line(line: &str) -> String {
    crate::i18n::tf("gst.check_before_filing", &[("line", line)])
}

/// The screen's item for a voucher bucket the engine decided.
fn exception_item(b: &BucketedVoucher, names: &BTreeMap<VoucherId, String>) -> ExceptionItem {
    let (bucket, default_detail) = match b.bucket {
        ApiBucket::Ready => (Bucket::Ready, "Its figures are in the return."),
        ApiBucket::NotRelevant => (Bucket::NotRelevant, "Not a GSTR-1 document."),
        ApiBucket::Mismatch => (Bucket::Mismatch, "No reason was given."),
        ApiBucket::NeedsCorrection => (Bucket::NeedsCorrection, "No reason was given."),
    };
    ExceptionItem {
        bucket,
        title: names
            .get(&b.voucher)
            .cloned()
            .unwrap_or_else(|| "A voucher of this return".to_owned()),
        detail: b
            .reason
            .clone()
            .unwrap_or_else(|| default_detail.to_owned()),
        voucher: Some(b.voucher),
    }
}

fn row(rows: &mut Vec<FigureRow>, label: String, amount: Paise) {
    rows.push(FigureRow { label, amount });
}

fn note_if_present(notes: &mut Vec<String>, table: &str, count: usize) {
    if count > 0 {
        notes.push(format!(
            "{table}: {count} entr{} in the return, not drawn on this screen.",
            if count == 1 { "y" } else { "ies" }
        ));
    }
}

/// The tax on advances refunded in the period, which no table of the return takes, or `None`.
fn advance_refund_note(ret: &Gstr1Return) -> Option<String> {
    if ret.advances.refunded.is_empty() {
        return None;
    }
    Some(match ret.advances.refunded_tax() {
        Ok(tax) => crate::i18n::tf(
            "gst.advance.refunded",
            &[
                ("igst", &format_inr(tax.integrated)),
                ("cgst", &format_inr(tax.central)),
                ("sgst", &format_inr(tax.state_ut)),
            ],
        ),
        Err(e) => e.to_string(),
    })
}

/// Table 4 invoice values and the Table 12 HSN summary, read from the return.
fn gstr1_figures(ret: &Gstr1Return) -> Figures {
    let mut rows = Vec::new();
    for party in &ret.gstr1.b2b {
        for inv in &party.invoices {
            row(
                &mut rows,
                format!(
                    "Table 4 B2B, {}, invoice {} of {}: invoice value",
                    party.ctin,
                    inv.num,
                    date_cell(Some(inv.date))
                ),
                inv.value,
            );
        }
    }
    for hsn in &ret.gstr1.hsn {
        let head = format!("Table 12 HSN {} at {}%", hsn.hsn.as_str(), hsn.rate.0);
        row(&mut rows, format!("{head}: taxable value"), hsn.taxable);
        row(&mut rows, format!("{head}: integrated tax"), hsn.igst);
        row(&mut rows, format!("{head}: central tax"), hsn.cgst);
        row(&mut rows, format!("{head}: state/UT tax"), hsn.sgst);
        row(&mut rows, format!("{head}: cess"), hsn.cess);
    }
    let mut notes = Vec::new();
    note_if_present(&mut notes, "Table 5 B2CL", ret.gstr1.b2cl.len());
    note_if_present(&mut notes, "Table 7 B2CS", ret.gstr1.b2cs.len());
    note_if_present(&mut notes, "Table 9B CDNR", ret.gstr1.cdnr.len());
    note_if_present(&mut notes, "Table 9B CDNUR", ret.gstr1.cdnur.len());
    note_if_present(&mut notes, "Table 6A exports", ret.gstr1.exp.len());
    note_if_present(
        &mut notes,
        "Table 8 nil, exempt and non-GST",
        ret.gstr1.nil.len(),
    );
    note_if_present(
        &mut notes,
        "Table 13 documents issued",
        ret.gstr1.doc_issue.len(),
    );
    Figures { rows, notes }
}

/// The four tax heads of one table, as figure rows.
fn tax_heads(rows: &mut Vec<FigureRow>, table: &str, heads: [Paise; 4]) {
    let [integrated, central, state_ut, cess] = heads;
    row(rows, format!("{table}: integrated tax"), integrated);
    row(rows, format!("{table}: central tax"), central);
    row(rows, format!("{table}: state/UT tax"), state_ut);
    row(rows, format!("{table}: cess"), cess);
}

/// Tables 3.1(d) and 4(A)(3), or a note saying why one is not worked out.
fn reverse_charge_figures(w: &Gstr3bWorking, rows: &mut Vec<FigureRow>, notes: &mut Vec<String>) {
    match &w.inward_reverse_charge {
        Outcome::Value(inward) => {
            row(
                rows,
                "Table 3.1(d) inward supplies liable to reverse charge: taxable value".to_owned(),
                inward.taxable_value,
            );
            let tax = inward.tax;
            tax_heads(
                rows,
                "Table 3.1(d)",
                [tax.integrated, tax.central, tax.state_ut, tax.cess],
            );
            if !inward.unmarked.is_empty() {
                notes.push(format!(
                    "{} purchase(s) in 3.1(d) are not marked reverse charge; mark them.",
                    inward.unmarked.len()
                ));
            }
        }
        Outcome::Unsupported(u) => {
            notes.push(format!(
                "Table 3.1(d) not worked out: {} ({})",
                u.what, u.reason
            ));
        }
    }
    if let Outcome::Unsupported(u) = &w.itc_reverse_charge {
        notes.push(format!(
            "Table 4(A)(3) not worked out: {} ({})",
            u.what, u.reason
        ));
    }
}

/// Table 4 as CBIC Circular 170/02/2022-GST para 4.3 asks, or, when the engine could not work it
/// out, the claimable credit and the credit not claimed with a note saying why.
fn table_4_figures(w: &Gstr3bWorking, rows: &mut Vec<FigureRow>, notes: &mut Vec<String>) {
    let all = |t: Gstr3bTaxAmounts| [t.integrated, t.central, t.state_ut, t.cess];
    match &w.itc_table_4 {
        Outcome::Value(t) => {
            tax_heads(
                rows,
                "Table 4(A)(3) ITC on inward supplies liable to reverse charge",
                all(t.reverse_charge),
            );
            tax_heads(rows, "Table 4(A)(5) all other ITC", all(t.all_other));
            tax_heads(
                rows,
                "Table 4(B)(1) reversed: s.17(5), rules 38, 42 and 43",
                all(t.reversed_permanently),
            );
            adjustment_figures(t, rows);
            rule_37_figures(t, rows, notes);
            if t.ineligible_other != Gstr3bTaxAmounts::default() {
                tax_heads(
                    rows,
                    "Table 4(D)(2) not available: time limit or place of supply",
                    all(t.ineligible_other),
                );
            }
        }
        Outcome::Unsupported(u) => {
            tax_heads(rows, "Claimable credit in the books", all(w.itc_all_other));
            tax_heads(rows, "Credit not claimable", all(w.itc_not_claimable));
            notes.push(format!("Table 4 not worked out: {} ({})", u.what, u.reason));
        }
    }
    notes.push("Interest under s.50 (table 5.1) is not worked out.".to_owned());
}

/// The credit reversed and reclaimed by journals (round s93): 4(B)(2), and the reclaim in 4(A)(5)
/// and again in 4(D)(1). No row while there is none.
fn adjustment_figures(t: &ItcTable4, rows: &mut Vec<FigureRow>) {
    let all = |t: Gstr3bTaxAmounts| [t.integrated, t.central, t.state_ut, t.cess];
    if t.reclaimed != Gstr3bTaxAmounts::default() {
        tax_heads(rows, "Table 4(A)(5) reclaimed credit", all(t.reclaimed));
        tax_heads(rows, "Table 4(D)(1) reclaimed credit", all(t.reclaimed));
    }
    if t.reversed_other != Gstr3bTaxAmounts::default() {
        tax_heads(
            rows,
            "Table 4(B)(2) reversed: not received, supplier unpaid or other",
            all(t.reversed_other),
        );
    }
}

/// Tables 4(B)(2) and 4(C) with the notes about them (round s73): the Rule 37 reversal when the
/// engine worked it out, else 4(C) before it with the reason; the credit that may be reclaimed is
/// a note, never a row of table 4.
fn rule_37_figures(t: &ItcTable4, rows: &mut Vec<FigureRow>, notes: &mut Vec<String>) {
    let all = |t: Gstr3bTaxAmounts| [t.integrated, t.central, t.state_ut, t.cess];
    let before = "Table 4(C) net ITC, before 4(B)(2)";
    match &t.reversed_rule_37 {
        Outcome::Value(reversed) => {
            tax_heads(
                rows,
                "Table 4(B)(2) reversed under Rule 37 (180 days unpaid)",
                all(*reversed),
            );
            notes.push("Table 4(B)(2) is the credit reversed in this return under Rule 37(1), the 180-day rule (CBIC Circular 170/02/2022-GST para 4.3 C). The bills are on the unpaid bills screen (Alt+U).".to_owned());
            match t.net() {
                Ok(Outcome::Value(net)) => tax_heads(rows, "Table 4(C) net ITC", all(net)),
                Ok(Outcome::Unsupported(u)) => {
                    tax_heads(rows, before, all(t.net_before_4b2));
                    notes.push(format!(
                        "Table 4(C) after 4(B)(2) not worked out: {} ({}). The row shown is before 4(B)(2).",
                        u.what, u.reason
                    ));
                }
                Err(e) => {
                    tax_heads(rows, before, all(t.net_before_4b2));
                    notes.push(format!(
                        "Table 4(C) after 4(B)(2) not worked out: {} The row shown is before 4(B)(2).",
                        crate::i18n::stopped(&e.to_string())
                    ));
                }
            }
        }
        Outcome::Unsupported(u) => {
            tax_heads(rows, before, all(t.net_before_4b2));
            notes.push(format!(
                "Table 4(B)(2) not worked out: {} ({}). The row shown is 4(C) before 4(B)(2).",
                u.what, u.reason
            ));
        }
    }
    let rule = "Rule 37(2) names no return for the reclaim, so it is added to neither 4(A)(5) nor 4(D)(1) here; a reclaim entered by journal is.";
    match &t.reclaimable {
        Outcome::Value(r) if *r == Gstr3bTaxAmounts::default() => {}
        Outcome::Value(r) => notes.push(format!(
            "Credit that may be reclaimed from this return on (Rule 37(2)): IGST {}, CGST {}, SGST {}, cess {}. {rule}",
            format_inr(r.integrated),
            format_inr(r.central),
            format_inr(r.state_ut),
            format_inr(r.cess)
        )),
        Outcome::Unsupported(u) => notes.push(format!(
            "Credit that may be reclaimed from this return on not worked out: {} ({}). {rule}",
            u.what, u.reason
        )),
    }
}

/// Table 3.1.1(ii), read from the working: rows when the books have such a sale, else a note when
/// the engine could not work it out.
fn operator_pays_figures(w: &Gstr3bWorking, rows: &mut Vec<FigureRow>, notes: &mut Vec<String>) {
    match &w.ecommerce_pays {
        Outcome::Value(p) if p.vouchers.is_empty() => {}
        Outcome::Value(p) => {
            row(
                rows,
                "Table 3.1.1(ii): taxable value".to_owned(),
                p.taxable_value,
            );
            let t = p.tax;
            tax_heads(
                rows,
                "Table 3.1.1(ii)",
                [t.integrated, t.central, t.state_ut, t.cess],
            );
        }
        Outcome::Unsupported(u) => notes.push(format!(
            "Table 3.1.1(ii) not worked out: {} ({})",
            u.what, u.reason
        )),
    }
}

/// Tables 3.1(a), 3.1(d) and 4, read from the working.
fn gstr3b_figures(w: &Gstr3bWorking) -> Figures {
    let mut rows = Vec::new();
    row(
        &mut rows,
        "Table 3.1(a): taxable value".to_owned(),
        w.outward_taxable_value,
    );
    let o = w.outward_tax;
    tax_heads(
        &mut rows,
        "Table 3.1(a)",
        [o.integrated, o.central, o.state_ut, o.cess],
    );
    let mut notes = vec![format!("Rule pack version {}.", w.pack_version)];
    reverse_charge_figures(w, &mut rows, &mut notes);
    operator_pays_figures(w, &mut rows, &mut notes);
    table_4_figures(w, &mut rows, &mut notes);
    if let Outcome::Unsupported(u) = &w.inter_state_supplies {
        notes.push(format!(
            "Table 3.2 not worked out: {} ({})",
            u.what, u.reason
        ));
    }
    if !w.reverse_charge_purchases.is_empty() {
        notes.push(format!(
            "{} purchase(s) under reverse charge are in neither 3.1(a) nor 4(A)(5).",
            w.reverse_charge_purchases.len()
        ));
    }
    Figures { rows, notes }
}

#[cfg(test)]
mod tests {
    use super::*;

    // provenance: derived by hand from `Gstr1Return::sections`, whose "held" row counts the
    // vouchers that are not in the tables and need correction or mismatch.
    #[test]
    fn the_vouchers_of_the_held_row_are_listed() {
        let of = |id: u64, bucket, in_tables| BucketedVoucher {
            voucher: VoucherId(id),
            bucket,
            reason: None,
            in_tables,
            untaxed_note: None,
        };
        let buckets = [
            of(1, ApiBucket::Ready, true),
            of(2, ApiBucket::NeedsCorrection, true),
            of(3, ApiBucket::NeedsCorrection, false),
            of(4, ApiBucket::Mismatch, false),
            of(5, ApiBucket::NotRelevant, false),
        ];
        assert_eq!(held_back(&buckets), vec![VoucherId(3), VoucherId(4)]);
    }
}
