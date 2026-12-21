//! The income tax tab's salary tax (mock `payroll.income-tax`, `payroll.salary-tax-pay`,
//! `payroll.salary-challan`, `payroll.form138`, `payroll.form138-written` and
//! `payroll.form138-refused`): the payment of the salary tax still pending (Alt+C), the challan
//! counterfoil entered on a payment (Enter) and the Form 138 statement file of the quarter
//! (Ctrl+E), as the TDS screen pays and files the other deductions.
//!
//! The tab keeps no rule and works out no figure: the payment is the API's
//! `salary_tax_payment_draft`, posted as drafted; its total is the bank line of that draft; the
//! challan goes to `set_salary_challan` and the file comes from `form_138_file`. What the API
//! refuses is shown as it says it. The lists are the API's, picked by the quarter's dates.

use ledgerly_api::payroll::form138::{
    Form138File, Form138Options, PendingSalaryTax, SalaryChallanDetails, SalaryTaxPayment,
};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, VoucherId};

use super::employee_form::{date_text, parse_date};
use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::shell::stand::draft_on_newest;

/// The salary tax payment form, as typed and chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayForm {
    /// First day of the deductions to pay, as typed.
    pub from: String,
    /// Last day of the deductions to pay, as typed.
    pub to: String,
    /// The place of the bank paid from in the list of banks.
    pub bank: usize,
    /// The payment date, as typed.
    pub date: String,
    /// The transaction type of the payment from the bank, as typed (round s32).
    pub mode: String,
    /// The cheque or transfer reference number.
    pub inst_no: String,
    /// The instrument date, `dd-mm-yyyy`.
    pub inst_date: String,
}

/// The challan counterfoil form of a posted payment, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChallanForm {
    /// The payment voucher.
    pub payment: VoucherId,
    /// The payment as the screen names it (its number, else its id).
    pub label: String,
    /// The BSR code, as typed.
    pub bsr: String,
    /// The challan number, as typed.
    pub number: String,
    /// The challan date, as typed.
    pub date: String,
    /// Interest paid by the challan, as typed.
    pub interest: String,
    /// Fee paid by the challan, as typed.
    pub fee: String,
}

/// The questions the Form 138 file asks that the books do not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementForm {
    /// File sequence number, as typed.
    pub sequence: String,
    /// A regular statement was filed for an earlier quarter; `None` until answered.
    pub earlier_regular: Option<bool>,
    /// Its token number, as typed.
    pub previous_token: String,
}

/// What the tab shows besides its lists.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Mode {
    /// The lists.
    #[default]
    List,
    /// The payment form.
    Pay(PayForm),
    /// The challan form.
    Challan(ChallanForm),
    /// The statement questions.
    Statement(StatementForm),
}

/// A key or click the tab acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TCmd {
    /// Alt+C: the payment form.
    Pay,
    /// Enter: the challan form of the cursor payment.
    Challan,
    /// Ctrl+E: the statement questions.
    Statement,
    /// Down: the next payment.
    Down,
    /// Up: the previous payment.
    Up,
    /// Ctrl+A or the primary button: post, save or write.
    Save,
    /// Esc or Cancel: close the form.
    Close,
}

/// A payment's request, once every field reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PayRequest {
    from: Date,
    to: Date,
    bank: LedgerId,
    date: Date,
    instrument: ledgerly_api::PaymentInstrument,
}

/// The bank allocation the payment form's three fields describe (round s32).
fn instrument_of(
    f: &PayForm,
    tr: &Tr,
) -> Result<ledgerly_api::PaymentInstrument, crate::screens::paid_from::InstrumentProblem> {
    crate::screens::paid_from::read_instrument(&f.mode, &f.inst_no, &f.inst_date, |text| {
        parse_date(text, &tr.t("paid_from.inst_date"), tr).ok()
    })
}

/// What the tab needs from the screen's data.
pub(super) struct Context<'a> {
    /// The quarter, 1 to 4.
    pub quarter: u8,
    /// Its first and last day.
    pub dates: Option<(Date, Date)>,
    /// The salary tax payments, from the API.
    pub payments: &'a Outcome<Vec<SalaryTaxPayment>>,
    /// The banks a payment can be made from.
    pub banks: &'a [(LedgerId, String)],
}

/// A notice to show, and whether it went wrong.
pub(super) type Finished = (String, bool);

/// The income tax tab's salary tax.
#[derive(Debug, Default)]
pub struct SalaryTaxTab {
    /// What the tab shows.
    mode: Mode,
    /// The cursor row of the quarter's payments.
    row: usize,
    /// The post or challan save in flight.
    action: Latest<Result<String, String>>,
    /// The statement file in flight.
    file: Latest<Result<Form138File, String>>,
    /// The engine's draft total for a request, in flight.
    preview: Latest<Result<Paise, String>>,
    /// The request the preview was asked for, and its answer once given.
    previewed: Option<(PayRequest, Option<Result<Paise, String>>)>,
    /// A form just opened: its first field takes the keyboard when it is next drawn
    /// ([`crate::ui::form::focus_first`]).
    focus_first: bool,
}

/// The payments whose deductions end in `dates` (a payment belongs to the quarter of the
/// deductions it pays, as the file gives its challan to those rows).
pub(super) fn in_quarter(
    payments: &[SalaryTaxPayment],
    dates: Option<(Date, Date)>,
) -> Vec<&SalaryTaxPayment> {
    let Some((from, to)) = dates else {
        return Vec::new();
    };
    payments
        .iter()
        .filter(|p| from <= p.challan.period_to && p.challan.period_to <= to)
        .collect()
}

/// The pending tax dated from `from` to `to`.
pub(super) fn pending_in(
    pending: &[PendingSalaryTax],
    from: Date,
    to: Date,
) -> Vec<&PendingSalaryTax> {
    pending
        .iter()
        .filter(|p| from <= p.date && p.date <= to)
        .collect()
}

/// A payment's name: its number, or that it has none.
pub(super) fn payment_label(number: Option<&str>) -> String {
    number.map_or_else(crate::ui::format::no_number, str::to_owned)
}

/// Rupees typed with at most two places, as paise; `None` for anything else, a negative
/// included.
fn typed_rupees(text: &str) -> Option<Paise> {
    let d: ledgerly_core::Decimal = text.trim().replace(',', "").parse().ok()?;
    if d.is_sign_negative() || d.round_dp(2) != d {
        return None;
    }
    let paise = d.checked_mul(ledgerly_core::Decimal::from(100))?;
    i64::try_from(paise).ok().map(Paise::new)
}

impl SalaryTaxTab {
    /// Whether a form is open.
    #[must_use]
    pub(super) fn is_editing(&self) -> bool {
        !matches!(self.mode, Mode::List)
    }

    /// The open payment form.
    #[must_use]
    pub fn pay_form(&self) -> Option<&PayForm> {
        match &self.mode {
            Mode::Pay(f) => Some(f),
            Mode::List | Mode::Challan(_) | Mode::Statement(_) => None,
        }
    }

    /// The open payment form, to change (a test types in it).
    pub fn pay_form_mut(&mut self) -> Option<&mut PayForm> {
        match &mut self.mode {
            Mode::Pay(f) => Some(f),
            Mode::List | Mode::Challan(_) | Mode::Statement(_) => None,
        }
    }

    /// The open challan form.
    #[must_use]
    pub fn challan_form(&self) -> Option<&ChallanForm> {
        match &self.mode {
            Mode::Challan(f) => Some(f),
            Mode::List | Mode::Pay(_) | Mode::Statement(_) => None,
        }
    }

    /// The open challan form, to change (a test types in it).
    pub fn challan_form_mut(&mut self) -> Option<&mut ChallanForm> {
        match &mut self.mode {
            Mode::Challan(f) => Some(f),
            Mode::List | Mode::Pay(_) | Mode::Statement(_) => None,
        }
    }

    /// The open statement questions.
    #[must_use]
    pub fn statement_form(&self) -> Option<&StatementForm> {
        match &self.mode {
            Mode::Statement(f) => Some(f),
            Mode::List | Mode::Pay(_) | Mode::Challan(_) => None,
        }
    }

    /// The open statement questions, to change (a test answers them).
    pub fn statement_form_mut(&mut self) -> Option<&mut StatementForm> {
        match &mut self.mode {
            Mode::Statement(f) => Some(f),
            Mode::List | Mode::Pay(_) | Mode::Challan(_) => None,
        }
    }

    /// The cursor row of the quarter's payments.
    #[must_use]
    pub fn row(&self) -> usize {
        self.row
    }

    /// Whether a form is open: the screen's other keys then do nothing.
    #[must_use]
    pub fn modal(&self) -> bool {
        !matches!(self.mode, Mode::List)
    }

    /// Whether a call is running.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.action.is_pending() || self.file.is_pending() || self.preview.is_pending()
    }

    /// The engine's total of the payment form's request: `None` while it is not asked or not
    /// answered, else the bank line of the API's draft or why there is none.
    pub(super) fn preview(&self) -> Option<&Result<Paise, String>> {
        self.previewed.as_ref().and_then(|(_, a)| a.as_ref())
    }

    /// Whether the engine's total of the payment form is being asked.
    pub(super) fn previewing(&self) -> bool {
        self.preview.is_pending()
    }

    /// The payment form's request, when every field reads.
    fn request(&self, banks: &[(LedgerId, String)], tr: &Tr) -> Option<PayRequest> {
        let f = self.pay_form()?;
        Some(PayRequest {
            from: parse_date(&f.from, &tr.t("payroll.tax.from"), tr).ok()?,
            to: parse_date(&f.to, &tr.t("payroll.tax.to"), tr).ok()?,
            bank: banks.get(f.bank)?.0,
            date: parse_date(&f.date, &tr.t("payroll.tax.date"), tr).ok()?,
            instrument: instrument_of(f, tr).ok()?,
        })
    }

    /// What the open payment form's transaction type fields lack, when they do not read.
    pub(super) fn instrument_problem(
        &self,
        tr: &Tr,
    ) -> Option<crate::screens::paid_from::InstrumentProblem> {
        instrument_of(self.pay_form()?, tr).err()
    }

    /// The typed period of the open payment form, when both dates read.
    pub(super) fn typed_period(&self, tr: &Tr) -> Option<(Date, Date)> {
        let f = self.pay_form()?;
        Some((
            parse_date(&f.from, &tr.t("payroll.tax.from"), tr).ok()?,
            parse_date(&f.to, &tr.t("payroll.tax.to"), tr).ok()?,
        ))
    }

    /// Asks the engine for the draft of the payment form's request when it or the books
    /// changed.
    pub(super) fn follow(
        &mut self,
        banks: &[(LedgerId, String)],
        worker: Option<&crate::worker::ApiWorker>,
        tr: &Tr,
    ) {
        let Some(worker) = worker else {
            return;
        };
        let Some(request) = self.request(banks, tr) else {
            self.previewed = None;
            return;
        };
        let asked = self.previewed.as_ref().map(|p| &p.0) == Some(&request);
        if self.preview.is_pending() || (asked && !self.preview.is_stale()) {
            return;
        }
        self.previewed = Some((request.clone(), None));
        self.preview.start(worker, move |api| {
            draft_total(api, &request, VoucherId(0)).map(|d| d.1)
        });
    }

    /// Acts on `cmd`.
    pub(super) fn apply(
        &mut self,
        cmd: TCmd,
        cx: &Context<'_>,
        today: Date,
        worker: Option<&crate::worker::ApiWorker>,
        tr: &Tr,
    ) -> Option<Finished> {
        let listed = match cx.payments {
            Outcome::Value(p) => in_quarter(p, cx.dates),
            Outcome::Unsupported(_) => Vec::new(),
        };
        match cmd {
            TCmd::Pay => {
                if let Some((from, to)) = cx.dates {
                    self.mode = Mode::Pay(PayForm {
                        from: date_text(from),
                        to: date_text(to),
                        bank: 0,
                        date: date_text(today),
                        mode: String::new(),
                        inst_no: String::new(),
                        inst_date: String::new(),
                    });
                    self.previewed = None;
                    self.focus_first = true;
                }
            }
            TCmd::Challan => {
                if let Some(p) = listed.get(self.row.min(listed.len().saturating_sub(1))) {
                    let c = &p.challan;
                    self.mode = Mode::Challan(ChallanForm {
                        payment: p.payment,
                        label: payment_label(p.number.as_deref()),
                        bsr: c.bsr_code.clone().unwrap_or_default(),
                        number: c.challan_number.clone().unwrap_or_default(),
                        date: c.challan_date.map_or_default(date_text),
                        interest: if c.is_complete() {
                            crate::ui::format::amount(c.interest)
                        } else {
                            String::new()
                        },
                        fee: if c.is_complete() {
                            crate::ui::format::amount(c.fee)
                        } else {
                            String::new()
                        },
                    });
                    self.focus_first = true;
                }
            }
            TCmd::Statement => {
                self.mode = Mode::Statement(StatementForm {
                    sequence: "1".to_owned(),
                    earlier_regular: None,
                    previous_token: String::new(),
                });
                self.focus_first = true;
            }
            TCmd::Down => self.row = (self.row + 1).min(listed.len().saturating_sub(1)),
            TCmd::Up => self.row = self.row.saturating_sub(1),
            TCmd::Close => {
                self.mode = Mode::List;
                self.previewed = None;
            }
            TCmd::Save => return self.save(cx, worker, tr),
        }
        None
    }

    /// Whether a form just opened, so its first field is to take the keyboard; asking clears it.
    pub(super) fn take_focus_first(&mut self) -> bool {
        std::mem::take(&mut self.focus_first)
    }

    /// Ctrl+A: posts the payment, saves the challan or asks for the file, on the worker.
    fn save(
        &mut self,
        cx: &Context<'_>,
        worker: Option<&crate::worker::ApiWorker>,
        tr: &Tr,
    ) -> Option<Finished> {
        let worker = worker?;
        if self.action.is_pending() || self.file.is_pending() {
            return None;
        }
        match &self.mode {
            Mode::List => None,
            Mode::Pay(f) => {
                let request = match Self::read_request(f, cx.banks, tr) {
                    Ok(r) => r,
                    Err(reason) => return Some((not_posted(&reason, tr), true)),
                };
                let shown = self
                    .previewed
                    .as_ref()
                    .filter(|(asked, _)| *asked == request)
                    .and_then(|(_, total)| total.as_ref()?.as_ref().ok().copied());
                let tr = tr.clone();
                self.action.start_asking(worker, move |api| {
                    post(api, &request, shown)
                        .map(|(number, paid)| {
                            tr.tf(
                                "payroll.tax.posted",
                                &[
                                    ("number", &number),
                                    ("amount", &crate::ui::format::amount(paid)),
                                ],
                            )
                        })
                        .map_err(|reason| not_posted(&reason, &tr))
                });
                None
            }
            Mode::Challan(f) => {
                let details = match read_challan(f, tr) {
                    Ok(d) => d,
                    Err(reason) => return Some((not_saved(&reason, tr), true)),
                };
                let (payment, label) = (f.payment, f.label.clone());
                let tr = tr.clone();
                self.action.start(worker, move |api| {
                    match api.set_salary_challan(payment, &details) {
                        Ok(Outcome::Value(())) => {
                            crate::shell::submit::note_changed();
                            Ok(tr.tf("payroll.tax.challan_saved", &[("number", &label)]))
                        }
                        Ok(Outcome::Unsupported(u)) => Err(not_saved(&refusal(&u), &tr)),
                        Err(e) => Err(not_saved(&e.to_string(), &tr)),
                    }
                });
                None
            }
            Mode::Statement(f) => {
                let options = match read_options(f) {
                    Ok(o) => o,
                    Err(key) => return Some((tr.t(key), true)),
                };
                let quarter = cx.quarter;
                self.file.start(worker, move |api| {
                    match api.form_138_file(quarter, &options) {
                        Ok(Outcome::Value(file)) => Ok(file),
                        Ok(Outcome::Unsupported(u)) => Err(refusal(&u)),
                        Err(e) => Err(e.to_string()),
                    }
                });
                None
            }
        }
    }

    /// The payment form's request, or the first field that does not read.
    fn read_request(
        f: &PayForm,
        banks: &[(LedgerId, String)],
        tr: &Tr,
    ) -> Result<PayRequest, String> {
        Ok(PayRequest {
            from: parse_date(&f.from, &tr.t("payroll.tax.from"), tr)?,
            to: parse_date(&f.to, &tr.t("payroll.tax.to"), tr)?,
            bank: banks
                .get(f.bank)
                .map(|b| b.0)
                .ok_or_else(|| tr.t("payroll.tax.no_bank"))?,
            date: parse_date(&f.date, &tr.t("payroll.tax.date"), tr)?,
            instrument: instrument_of(f, tr).map_err(|p| tr.t(p.key()))?,
        })
    }

    /// Looks at the calls in flight. A post or a save that went right closes the form; a file
    /// the engine wrote is saved where the save dialog says.
    pub(super) fn poll(&mut self, tr: &Tr) -> Option<Finished> {
        match self.preview.poll() {
            Some(Done::Ready(answer)) => {
                if let Some((_, slot)) = &mut self.previewed {
                    *slot = Some(answer);
                }
            }
            Some(Done::Lost) => self.previewed = None,
            None => {}
        }
        match self.file.poll() {
            Some(Done::Ready(Ok(file))) => return Some(self.save_file(&file, tr)),
            Some(Done::Ready(Err(reason))) => {
                return Some((tr.tf("payroll.f138.refused", &[("reason", &reason)]), true));
            }
            Some(Done::Lost) => return Some((tr.t("payroll.lost"), true)),
            None => {}
        }
        match self.action.poll()? {
            Done::Ready(Ok(text)) => {
                self.mode = Mode::List;
                self.previewed = None;
                Some((text, false))
            }
            Done::Ready(Err(text)) => Some((text, true)),
            Done::Lost => Some((tr.t("payroll.lost"), true)),
        }
    }

    /// Asks where to save the engine's file and writes it there; names who was left out.
    /// Nothing is filed.
    fn save_file(&mut self, file: &Form138File, tr: &Tr) -> Finished {
        let Some(path) = crate::ui::dialogs::save_file(
            &tr.t("payroll.f138.dialog"),
            Some(&file.file_name),
            &[("Text", &["txt"])],
        ) else {
            return (tr.t("payroll.f138.cancelled"), true);
        };
        let shown = crate::ui::shown_path::shown_path(&path);
        match std::fs::write(&path, &file.text) {
            Ok(()) => {
                self.mode = Mode::List;
                let written = tr.tf("payroll.f138.written", &[("path", &shown)]);
                if file.left_out.is_empty() {
                    (written, false)
                } else {
                    (
                        format!(
                            "{written} {}",
                            tr.tf(
                                "payroll.f138.left_out",
                                &[("names", &file.left_out.join(", "))]
                            )
                        ),
                        false,
                    )
                }
            }
            Err(e) => (
                tr.tf(
                    "payroll.f138.failed",
                    &[("path", &shown), ("error", &e.to_string())],
                ),
                true,
            ),
        }
    }
}

/// The challan form's details, or why they do not read.
fn read_challan(f: &ChallanForm, tr: &Tr) -> Result<SalaryChallanDetails, String> {
    let date = parse_date(&f.date, &tr.t("payroll.tax.challan_date"), tr)?;
    let money = |text: &str, key: &str| {
        typed_rupees(text).ok_or_else(|| {
            tr.tf(
                "payroll.tax.bad_amount",
                &[("field", &tr.t(key)), ("text", text)],
            )
        })
    };
    Ok(SalaryChallanDetails {
        bsr_code: f.bsr.trim().to_owned(),
        challan_number: f.number.trim().to_owned(),
        challan_date: date,
        interest: money(&f.interest, "payroll.tax.interest")?,
        fee: money(&f.fee, "payroll.tax.fee")?,
    })
}

/// The statement options, or the key of what is not answered.
fn read_options(f: &StatementForm) -> Result<Form138Options, &'static str> {
    let Some(earlier_regular) = f.earlier_regular else {
        return Err("payroll.f138.answer");
    };
    let sequence: u32 = match f.sequence.trim().parse() {
        Ok(n) if n >= 1 => n,
        Ok(_) | Err(_) => return Err("payroll.f138.bad_sequence"),
    };
    let token = f.previous_token.trim();
    Ok(Form138Options {
        sequence,
        earlier_regular,
        previous_token: (!token.is_empty()).then(|| token.to_owned()),
    })
}

/// What the API refused and why, as it says it: "Form 138: ...".
fn refusal(u: &ledgerly_core::Unsupported) -> String {
    format!("{}: {}", u.what, u.reason)
}

/// "Payment not posted: {reason}".
fn not_posted(reason: &str, tr: &Tr) -> String {
    tr.tf("payroll.tax.not_posted", &[("reason", reason)])
}

/// "Challan not saved: {reason}".
fn not_saved(reason: &str, tr: &Tr) -> String {
    tr.tf("payroll.tax.challan_not_saved", &[("reason", reason)])
}

/// The API's draft of `request` with voucher id `id`, and the amount on its bank line.
fn draft_total(
    api: &Api,
    request: &PayRequest,
    id: VoucherId,
) -> Result<(ledgerly_model::Voucher, Paise), String> {
    let paid_from = ledgerly_api::PaidFrom::bank(request.bank, request.instrument.clone());
    let draft = match api
        .salary_tax_payment_draft(request.from, request.to, &paid_from, request.date, id)
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => return Err(refusal(&u)),
    };
    let paid = draft
        .ledger_lines
        .iter()
        .find(|l| l.ledger == request.bank)
        .map(|l| l.amount.amount)
        .ok_or_else(|| "the draft has no line on the bank".to_owned())?;
    Ok((draft, paid))
}

/// The payment of `request` with the next free voucher id, and the amount on its bank line.
fn next_draft(api: &Api, request: &PayRequest) -> Result<(ledgerly_model::Voucher, Paise), String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(refusal(&u)),
    };
    // The engine keeps the id a voucher is posted with, so the payment takes the next free one.
    let next = books
        .vouchers
        .keys()
        .next_back()
        .map_or(Some(1), |id| id.0.checked_add(1))
        .ok_or_else(|| "no free voucher id is left".to_owned())?;
    draft_total(api, request, VoucherId(next))
}

/// Posts the payment of `request`, drafted again on the newest books. Nothing is posted when it
/// comes out differently now, or not at the amount `shown` on the form (round s110). Returns the
/// posted voucher's name and the amount credited to the bank, or why nothing was posted.
fn post(
    api: &mut Api,
    request: &PayRequest,
    shown: Option<Paise>,
) -> Result<(String, Paise), String> {
    let draft = draft_on_newest(api, None, |api| {
        let (draft, paid) = next_draft(api, request)?;
        if shown.is_some_and(|shown| shown != paid) {
            let changed = ledgerly_api::BooksChange::Figures;
            return Err(ledgerly_api::ApiError::BooksChanged(changed).to_string());
        }
        Ok(draft)
    })?;
    let result = match api
        .execute(Command::PostVoucher(draft))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Err(refusal(&u)),
    };
    crate::shell::submit::note_changed();
    let posted = result
        .posted
        .ok_or_else(|| "the engine did not return the posted voucher".to_owned())?;
    let number = payment_label(posted.number.as_deref());
    let paid = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == request.bank)
        .map(|l| l.amount.amount)
        .ok_or_else(|| format!("{number} was posted without a line on the bank"))?;
    Ok((number, paid))
}

/// Reads the tab's keys before the screen's own. A form takes Ctrl+A (and Ctrl+S) and Esc; the
/// lists take Alt+C, Ctrl+E, Enter, Up and Down. Enter, Up and Down are not read while a text
/// field has the keyboard.
pub(super) fn read_keys(ui: &egui::Ui, tab: &SalaryTaxTab, on_tab: bool) -> Vec<TCmd> {
    use egui::{Key, Modifiers};
    let typing = ui.ctx().egui_wants_keyboard_input();
    let list_open = crate::ui::pick::focused_list_open(ui.ctx());
    let mut out = Vec::new();
    ui.ctx().input_mut(|i| match &tab.mode {
        Mode::Pay(_) | Mode::Challan(_) | Mode::Statement(_) => {
            let save = i.consume_key(Modifiers::COMMAND, Key::A);
            if save | i.consume_key(Modifiers::COMMAND, Key::S) {
                out.push(TCmd::Save);
            }
            // The first Esc closes an open pick list (ui::pick); the next closes the form.
            if !list_open && i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(TCmd::Close);
            }
        }
        Mode::List if on_tab => {
            if i.consume_key(Modifiers::ALT, Key::C) {
                out.push(TCmd::Pay);
            }
            if i.consume_key(Modifiers::COMMAND, Key::E) {
                out.push(TCmd::Statement);
            }
            if !typing {
                // Ctrl+Enter belongs to the screen; Enter alone opens the challan.
                let enter = i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key: Key::Enter, modifiers, pressed: true, .. }
                        if modifiers.is_none())
                });
                if enter && i.consume_key(Modifiers::NONE, Key::Enter) {
                    out.push(TCmd::Challan);
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowDown)
                    || i.consume_key(Modifiers::NONE, Key::J)
                {
                    out.push(TCmd::Down);
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp)
                    || i.consume_key(Modifiers::NONE, Key::K)
                {
                    out.push(TCmd::Up);
                }
            }
        }
        Mode::List => {}
    });
    out
}
