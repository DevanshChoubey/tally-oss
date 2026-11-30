//! The TDS and TCS screen, laid out as the mock's `tds.*` states (`design/mock-v2/index.html`,
//! `SCREENS.tds`): the deductions not yet paid, the stat payment with its challan, the data of the
//! quarterly return, and the company's deductor details with the ledgers' roles.
//!
//! Every figure is the engine's ([`ledgerly_api::Api::tds_outstandings`],
//! [`ledgerly_api::Api::stat_payment_draft`], [`ledgerly_api::Api::quarterly_return`]). The screen
//! only lists them. A company with no deductor details for the tax sees why, and no figure. The
//! statement file for the validation utility is not written (see `design/PARITY-GAPS.md`).

mod draw;
mod fetch;

use egui::Ui;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::DeductorDetails;
use ledgerly_api::tds::payment::challan_field_problem;
use ledgerly_api::tds::payment::{ChallanDetails, ChequeDetails, StatPayment};
use ledgerly_api::tds::rules::{DeducteeType, TcsNature, TdsNature};
use ledgerly_api::tds::rules::{DeductorOffice, DeductorStatus};
use ledgerly_core::{Date, FinancialYear, LedgerId, Outcome};

pub use fetch::{
    PayRequest, RoleKind, RolePick, RoleRow, TdsData, TdsFeed, last_quarter, month_of,
};

use crate::i18n::Tr;
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest};
use crate::{AppCtx, Screen, ScreenAction};

/// The tabs of the screen, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TdsTab {
    /// Deductions not yet paid (1).
    Outstandings,
    /// The stat payment (2).
    Payment,
    /// The quarterly return data (3).
    Return,
    /// The deductor details and the ledgers' roles (4).
    Details,
    /// Challan reconciliation of the stat payments (5).
    Challans,
}

impl TdsTab {
    const ALL: [TdsTab; 5] = [
        TdsTab::Outstandings,
        TdsTab::Payment,
        TdsTab::Return,
        TdsTab::Details,
        TdsTab::Challans,
    ];

    fn index(self) -> usize {
        match self {
            TdsTab::Outstandings => 0,
            TdsTab::Payment => 1,
            TdsTab::Return => 2,
            TdsTab::Details => 3,
            TdsTab::Challans => 4,
        }
    }
}

/// The fields of the stat payment, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaymentForm {
    /// First day of the deductions paid for, `dd-mm-yyyy`.
    pub from: String,
    /// Last day of the deductions paid for.
    pub to: String,
    /// The bank, by its place in the list of banks.
    pub bank: usize,
    /// The payment date.
    pub date: String,
    /// BSR code.
    pub bsr: String,
    /// Challan serial number.
    pub number: String,
    /// Challan date.
    pub challan_date: String,
}

/// The challan details of one stat payment, as typed on the Challans tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChallanForm {
    /// The payment voucher.
    pub payment: ledgerly_core::VoucherId,
    /// Its number, as the form's title shows it.
    pub label: String,
    /// BSR code.
    pub bsr: String,
    /// Challan serial number.
    pub number: String,
    /// Challan date, `dd-mm-yyyy`.
    pub date: String,
    /// Cheque or demand draft number; empty when paid by transfer.
    pub cheque: String,
    /// Cheque or demand draft date.
    pub cheque_date: String,
    /// The BSR code field is still to take the keyboard, as the form opens.
    focus: bool,
}

/// Which stat payments the Challans tab lists (F8 switches).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listed {
    /// Those whose challan is not filled.
    Pending,
    /// Every payment.
    All,
}

/// The role form open on a ledger of the details tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleForm {
    /// The ledger.
    pub ledger: LedgerId,
    /// Its name, as the form's title shows it.
    pub name: String,
    /// The choices of the lists.
    pub pick: RolePick,
    /// The list the arrow keys move in: 0 the role, 1 the type or nature.
    pub list: usize,
}

/// The deductor details, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailsForm {
    /// TAN.
    pub tan: String,
    /// The deductor type.
    pub status: DeductorStatus,
    /// Government office or other.
    pub office: DeductorOffice,
    /// Person responsible.
    pub name: String,
    /// That person's designation.
    pub designation: String,
}

impl Default for DetailsForm {
    fn default() -> Self {
        Self {
            tan: String::new(),
            status: DeductorStatus::NotIndividualHuf,
            office: DeductorOffice::Other,
            name: String::new(),
            designation: String::new(),
        }
    }
}

/// A key or click the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// 1 to 4: that tab.
    Tab(TdsTab),
    /// T: switch between TDS and TCS.
    Toggle,
    /// Ctrl+Enter: the details tab.
    Alter,
    /// Ctrl+A: post the payment, or save the details.
    Save,
    /// A deductor type was clicked.
    SetStatus(DeductorStatus),
    /// An office was clicked.
    SetOffice(DeductorOffice),
    /// Up arrow, this many times.
    Up(usize),
    /// Down arrow, this many times.
    Down(usize),
    /// Enter: the role form of the ledger, or the challan form of the payment, on the cursor.
    Open,
    /// Tab on the role form: the other list.
    NextList,
    /// A choice of the role form was clicked: the list and the place in it.
    Pick(usize, usize),
    /// F8 on the Challans tab: every payment, or the pending ones.
    ShowAll,
    /// Alt+R: enter the challan details.
    Reconcile,
    /// Esc: close the open form, or back.
    Back,
}

/// What a post or save came back with.
type ActionReply = Result<String, String>;

/// The TDS and TCS screen.
pub struct TdsScreen {
    /// The report date.
    today: Date,
    /// TDS or TCS.
    tax: TaxKind,
    /// The tab on show.
    tab: TdsTab,
    /// What the engine said.
    feed: TdsFeed,
    /// The read in flight.
    call: Latest<TdsFeed>,
    /// A read is wanted.
    wanted: bool,
    /// The post or save in flight.
    action: Latest<ActionReply>,
    /// The stat payment fields.
    form: PaymentForm,
    /// The form has its first values.
    form_seeded: bool,
    /// The details fields.
    details: DetailsForm,
    /// The details have their first values.
    details_seeded: bool,
    /// The challan form open on the Challans tab.
    challan_form: Option<ChallanForm>,
    /// The ledger on the cursor of the details tab.
    role_row: usize,
    /// The role form open on the details tab.
    role_form: Option<RoleForm>,
    /// The payment on the cursor of the Challans tab.
    challan_row: usize,
    /// Which payments the Challans tab lists.
    listed: Listed,
    /// What the last action said, and whether it went wrong.
    notice: Option<(String, bool)>,
    /// The strings of the current language.
    tr: Tr,
}

impl TdsScreen {
    /// The screen for TDS, reporting on `today`.
    #[must_use]
    pub fn new(today: Date) -> Self {
        Self {
            today,
            tax: TaxKind::Tds,
            tab: TdsTab::Outstandings,
            feed: TdsFeed::Loading,
            call: Latest::default(),
            wanted: true,
            action: Latest::default(),
            form: PaymentForm::default(),
            form_seeded: false,
            details: DetailsForm::default(),
            details_seeded: false,
            challan_form: None,
            role_row: 0,
            role_form: None,
            challan_row: 0,
            listed: Listed::Pending,
            notice: None,
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &TdsFeed {
        &self.feed
    }

    /// The tab on show.
    #[must_use]
    pub fn tab(&self) -> TdsTab {
        self.tab
    }

    /// The stat payment fields.
    #[must_use]
    pub fn form(&self) -> &PaymentForm {
        &self.form
    }

    /// The stat payment fields, to type into.
    pub fn form_mut(&mut self) -> &mut PaymentForm {
        &mut self.form
    }

    /// The deductor details fields, to type into.
    pub fn details_mut(&mut self) -> &mut DetailsForm {
        &mut self.details
    }

    /// The open challan form, to type into.
    pub fn challan_form_mut(&mut self) -> Option<&mut ChallanForm> {
        self.challan_form.as_mut()
    }

    /// The open role form.
    #[must_use]
    pub fn role_form(&self) -> Option<&RoleForm> {
        self.role_form.as_ref()
    }

    /// What the last post or save said.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(t, _)| t.as_str())
    }

    /// Whether a call is running or wanted, or the first answer has not come.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.wanted
            || self.call.is_pending()
            || self.action.is_pending()
            || matches!(self.feed, TdsFeed::Loading)
    }

    fn fy(&self) -> Option<FinancialYear> {
        let year = if u8::from(self.today.month()) >= 4 {
            self.today.year()
        } else {
            self.today.year() - 1
        };
        FinancialYear::april(year).ok()
    }

    fn date(&self, text: &str) -> Option<Date> {
        parse_entry_date(text, self.fy()?).ok()
    }

    /// The payment the form describes, when its dates read and a bank is chosen.
    fn request(&self) -> Option<PayRequest> {
        let TdsFeed::Ready(data) = &self.feed else {
            return None;
        };
        Some(PayRequest {
            from: self.date(&self.form.from)?,
            to: self.date(&self.form.to)?,
            bank: data.banks.get(self.form.bank)?.0,
            date: self.date(&self.form.date)?,
        })
    }

    /// First values: the month of the oldest pending deduction, the first bank, today; and the
    /// stored deductor details.
    fn seed(&mut self) {
        match &self.feed {
            TdsFeed::Ready(data) => {
                if !self.form_seeded {
                    let oldest = match &data.pending {
                        ledgerly_core::Outcome::Value(p) => p.first().map(|d| d.date),
                        ledgerly_core::Outcome::Unsupported(_) => None,
                    };
                    if let Some((from, to)) = oldest.and_then(month_of) {
                        self.form.from = format_entry_date(from);
                        self.form.to = format_entry_date(to);
                    }
                    self.form.date = format_entry_date(self.today);
                    self.form_seeded = true;
                }
                if !self.details_seeded {
                    let d = &data.details;
                    self.details = DetailsForm {
                        tan: d.tan.clone(),
                        status: d.status,
                        office: d.office,
                        name: d.responsible_name.clone(),
                        designation: d.responsible_designation.clone(),
                    };
                    self.details_seeded = true;
                }
            }
            TdsFeed::NotEnabled { .. } => {
                if !self.details_seeded {
                    self.details = DetailsForm::default();
                    self.details_seeded = true;
                }
            }
            TdsFeed::Loading | TdsFeed::Failed(_) => {}
        }
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if let Some(worker) = worker {
            if !self.wanted
                && !self.call.is_pending()
                && let TdsFeed::Ready(data) = &self.feed
                && self.request() != data.request
            {
                self.wanted = true;
            }
            if self.wanted {
                self.wanted = false;
                let (tax, today, request) = (self.tax, self.today, self.request());
                self.call
                    .start(worker, move |api| fetch::fetch(api, tax, today, request));
            }
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => {
                self.feed = feed;
                self.seed();
            }
            Some(Done::Lost) => self.feed = TdsFeed::Failed(self.tr.t("tds.lost")),
            None => {}
        }
        match self.action.poll() {
            Some(Done::Ready(Ok(text))) => {
                self.notice = Some((text, false));
                self.role_form = None;
                self.challan_form = None;
                self.wanted = true;
            }
            Some(Done::Ready(Err(text))) => self.notice = Some((text, true)),
            Some(Done::Lost) => self.notice = Some((self.tr.t("tds.lost"), true)),
            None => {}
        }
    }

    fn apply(&mut self, cmd: Cmd, worker: Option<&crate::worker::ApiWorker>) -> ScreenAction {
        match cmd {
            Cmd::Back => {
                if self.role_form.take().is_none() && self.challan_form.take().is_none() {
                    return ScreenAction::Pop;
                }
            }
            Cmd::Tab(tab) => {
                self.tab = tab;
                self.role_form = None;
                self.challan_form = None;
            }
            Cmd::Up(n) => self.step(n, false),
            Cmd::Down(n) => self.step(n, true),
            Cmd::Open => self.open(),
            Cmd::NextList => {
                if let Some(f) = &mut self.role_form {
                    f.list = usize::from(f.list == 0 && f.pick.kind != RoleKind::None);
                }
            }
            Cmd::Pick(list, place) => {
                let tax = self.tax;
                if let Some(f) = &mut self.role_form {
                    f.list = list;
                    set_place(tax, &mut f.pick, list, place);
                }
            }
            Cmd::ShowAll => {
                if self.tab == TdsTab::Challans {
                    self.listed = match self.listed {
                        Listed::Pending => Listed::All,
                        Listed::All => Listed::Pending,
                    };
                    self.challan_row = 0;
                }
            }
            Cmd::Reconcile => {
                if self.tab == TdsTab::Challans {
                    self.reconcile(worker);
                }
            }
            Cmd::Alter => self.tab = TdsTab::Details,
            Cmd::Toggle => {
                self.tax = match self.tax {
                    TaxKind::Tds => TaxKind::Tcs,
                    TaxKind::Tcs => TaxKind::Tds,
                };
                self.feed = TdsFeed::Loading;
                self.form_seeded = false;
                self.details_seeded = false;
                self.role_form = None;
                self.challan_form = None;
                self.role_row = 0;
                self.challan_row = 0;
                self.notice = None;
                self.wanted = true;
            }
            Cmd::SetStatus(status) => self.details.status = status,
            Cmd::SetOffice(office) => self.details.office = office,
            Cmd::Save => match self.tab {
                TdsTab::Payment => self.post(worker),
                TdsTab::Details if self.role_form.is_some() => self.save_role(worker),
                TdsTab::Details => self.save_details(worker),
                TdsTab::Outstandings | TdsTab::Return | TdsTab::Challans => {}
            },
        }
        ScreenAction::Stay
    }

    /// The payments the Challans tab lists: the pending ones, or all with F8.
    fn listed_payments<'a>(&self, data: &'a TdsData) -> Vec<&'a StatPayment> {
        match &data.payments {
            Outcome::Value(p) => p
                .iter()
                .filter(|p| self.listed == Listed::All || !p.challan.is_complete())
                .collect(),
            Outcome::Unsupported(_) => Vec::new(),
        }
    }

    /// Moves the cursor of the open list, or of the tab's table, `n` places.
    fn step(&mut self, n: usize, down: bool) {
        let move_by = |at: usize, len: usize| -> usize {
            let last = len.saturating_sub(1);
            if down {
                at.saturating_add(n).min(last)
            } else {
                at.saturating_sub(n).min(last)
            }
        };
        let tax = self.tax;
        if let Some(f) = &mut self.role_form {
            let len = list_len(tax, f.pick.kind, f.list);
            let at = move_by(place_of(f.pick, f.list), len);
            set_place(tax, &mut f.pick, f.list, at);
            return;
        }
        let TdsFeed::Ready(data) = &self.feed else {
            return;
        };
        match self.tab {
            TdsTab::Details => self.role_row = move_by(self.role_row, data.roles.len()),
            TdsTab::Challans if self.challan_form.is_none() => {
                let len = self.listed_payments(data).len();
                self.challan_row = move_by(self.challan_row, len);
            }
            TdsTab::Challans | TdsTab::Outstandings | TdsTab::Payment | TdsTab::Return => {}
        }
    }

    /// Enter: opens the role form, or the challan form, on the cursor's row.
    fn open(&mut self) {
        let TdsFeed::Ready(data) = &self.feed else {
            return;
        };
        match self.tab {
            TdsTab::Details if self.role_form.is_none() => {
                if let Some(row) = data.roles.get(self.role_row) {
                    self.role_form = Some(RoleForm {
                        ledger: row.id,
                        name: row.ledger.clone(),
                        pick: row.pick,
                        list: 0,
                    });
                    self.notice = None;
                }
            }
            TdsTab::Challans if self.challan_form.is_none() => {
                let listed = self.listed_payments(data);
                if let Some(p) = listed.get(self.challan_row) {
                    let c = &p.challan;
                    let form = ChallanForm {
                        payment: p.payment,
                        label: p.number.clone().unwrap_or_else(|| p.payment.0.to_string()),
                        bsr: c.bsr_code.clone().unwrap_or_default(),
                        number: c.challan_number.clone().unwrap_or_default(),
                        date: c.challan_date.map_or_else(String::new, format_entry_date),
                        cheque: c.cheque_number.clone().unwrap_or_default(),
                        cheque_date: c.cheque_date.map_or_else(String::new, format_entry_date),
                        focus: true,
                    };
                    self.challan_form = Some(form);
                    self.notice = None;
                }
            }
            TdsTab::Details
            | TdsTab::Challans
            | TdsTab::Outstandings
            | TdsTab::Payment
            | TdsTab::Return => {}
        }
    }

    fn save_role(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        let Some(f) = self.role_form.clone() else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let (tax, saved) = (
            self.tax,
            self.tr.tf(
                "tds.role.saved",
                &[("tax", self.tax.label()), ("ledger", &f.name)],
            ),
        );
        self.action.start(worker, move |api| {
            fetch::save_role(api, tax, f.ledger, f.pick).map(|()| saved)
        });
    }

    /// Alt+R: checks the challan form's fields and enters them on the payment.
    fn reconcile(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        let Some(f) = self.challan_form.clone() else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let (bsr, number) = (f.bsr.trim(), f.number.trim());
        if bsr.is_empty() || number.is_empty() || f.date.trim().is_empty() {
            self.refuse(self.tr.t("tds.chl.need"));
            return;
        }
        for (what, text) in [("tds.bsr", bsr), ("tds.challan_no", number)] {
            if let Some(problem) = challan_field_problem(text) {
                self.refuse(format!("{}: {problem}", self.tr.t(what)));
                return;
            }
        }
        let Some(challan_date) = self.date(&f.date) else {
            self.refuse(self.tr.t("tds.chl.bad_date"));
            return;
        };
        let (cheque, cheque_on) = (f.cheque.trim(), f.cheque_date.trim());
        let cheque = match (cheque.is_empty(), cheque_on.is_empty()) {
            (true, true) => None,
            (false, false) => {
                if let Some(problem) = challan_field_problem(cheque) {
                    self.refuse(format!("{}: {problem}", self.tr.t("tds.chl.cheque")));
                    return;
                }
                let Some(date) = self.date(cheque_on) else {
                    self.refuse(self.tr.t("tds.chl.bad_date"));
                    return;
                };
                Some(ChequeDetails {
                    number: cheque.to_owned(),
                    date,
                })
            }
            (true, false) | (false, true) => {
                self.refuse(self.tr.t("tds.chl.cheque_partial"));
                return;
            }
        };
        let details = ChallanDetails {
            bsr_code: bsr.to_owned(),
            challan_number: number.to_owned(),
            challan_date,
            cheque,
        };
        let done = self.tr.tf("tds.chl.reconciled", &[("payment", &f.label)]);
        let payment = f.payment;
        self.action.start(worker, move |api| {
            fetch::reconcile(api, payment, &details).map(|()| done)
        });
    }

    fn refuse(&mut self, text: String) {
        self.notice = Some((text, true));
    }

    /// Posts the stat payment, with the challan when all three of its fields are typed.
    fn post(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        if !matches!(self.feed, TdsFeed::Ready(_)) || self.action.is_pending() {
            return;
        }
        let Some(request) = self.request() else {
            self.refuse(self.tr.t("tds.pay.bad_form"));
            return;
        };
        let f = self.form.clone();
        let typed = [&f.bsr, &f.number, &f.challan_date]
            .iter()
            .filter(|s| !s.trim().is_empty())
            .count();
        let challan = match typed {
            0 => None,
            3 => {
                for (what, text) in [("BSR code", &f.bsr), ("Challan No.", &f.number)] {
                    if let Some(problem) = challan_field_problem(text.trim()) {
                        self.refuse(format!("{what}: {problem}"));
                        return;
                    }
                }
                let Some(date) = self.date(&f.challan_date) else {
                    self.refuse(self.tr.t("tds.pay.bad_challan_date"));
                    return;
                };
                Some(fetch::ChallanInput {
                    bsr: f.bsr.trim().to_owned(),
                    number: f.number.trim().to_owned(),
                    date,
                })
            }
            _ => {
                self.refuse(self.tr.t("tds.pay.challan_partial"));
                return;
            }
        };
        let (tax, tr) = (self.tax, self.tr.clone());
        self.action.start(worker, move |api| {
            fetch::post_payment(api, tax, request, challan.as_ref()).map(|(number, paid)| {
                tr.tf(
                    "tds.pay.posted",
                    &[
                        ("number", &number),
                        ("amount", &crate::ui::format::amount(paid)),
                    ],
                )
            })
        });
        self.form.bsr.clear();
        self.form.number.clear();
        self.form.challan_date.clear();
    }

    fn save_details(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let d = &self.details;
        if d.name.trim().is_empty() || d.designation.trim().is_empty() {
            self.refuse(self.tr.t("tds.details.need_person"));
            return;
        }
        let details = DeductorDetails {
            tan: d.tan.trim().to_owned(),
            status: d.status,
            office: d.office,
            responsible_name: d.name.trim().to_owned(),
            responsible_designation: d.designation.trim().to_owned(),
            statement: Box::default(),
        };
        let (tax, saved) = (self.tax, self.tr.t("tds.details.saved"));
        self.action.start(worker, move |api| {
            fetch::save_details(api, tax, &details).map(|()| saved)
        });
        self.details_seeded = false;
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        match &self.feed {
            TdsFeed::Ready(data) => {
                let act = match &data.regime {
                    ledgerly_core::Outcome::Value(r) => r.label().to_owned(),
                    ledgerly_core::Outcome::Unsupported(u) => u.what.clone(),
                };
                tr.tf(
                    "tds.subtitle",
                    &[
                        ("company", &data.company),
                        ("tan", &data.details.tan),
                        ("act", &act),
                    ],
                )
            }
            TdsFeed::NotEnabled { company } => tr.tf(
                "tds.subtitle_off",
                &[("company", company), ("tax", self.tax.label())],
            ),
            TdsFeed::Loading | TdsFeed::Failed(_) => String::new(),
        }
    }
}

/// The natures of the second list for `tax`, in the rule pack's words.
fn natures(tax: TaxKind) -> Vec<&'static str> {
    match tax {
        TaxKind::Tds => TdsNature::ALL.iter().map(|n| n.label()).collect(),
        TaxKind::Tcs => TcsNature::ALL.iter().map(|n| n.label()).collect(),
    }
}

/// How many choices list `list` of the role form has for `kind`.
fn list_len(tax: TaxKind, kind: RoleKind, list: usize) -> usize {
    if list == 0 {
        return RoleKind::ALL.len();
    }
    match kind {
        RoleKind::None => 0,
        RoleKind::Party => DeducteeType::ALL.len(),
        RoleKind::Nature => natures(tax).len(),
        RoleKind::Duty => natures(tax).len().saturating_add(1),
    }
}

/// The place of the chosen item in list `list`.
fn place_of(pick: RolePick, list: usize) -> usize {
    if list == 0 {
        return RoleKind::ALL
            .iter()
            .position(|k| *k == pick.kind)
            .unwrap_or(0);
    }
    match pick.kind {
        RoleKind::None => 0,
        RoleKind::Party => DeducteeType::ALL
            .iter()
            .position(|t| *t == pick.party)
            .unwrap_or(0),
        RoleKind::Nature => pick.nature,
        RoleKind::Duty => pick.duty,
    }
}

/// Chooses the item at `place` of list `list`; a place past the list's end is ignored.
fn set_place(tax: TaxKind, pick: &mut RolePick, list: usize, place: usize) {
    if place >= list_len(tax, pick.kind, list) {
        return;
    }
    if list == 0 {
        if let Some(kind) = RoleKind::ALL.get(place) {
            pick.kind = *kind;
        }
        return;
    }
    match pick.kind {
        RoleKind::None => {}
        RoleKind::Party => {
            if let Some(t) = DeducteeType::ALL.get(place) {
                pick.party = *t;
            }
        }
        RoleKind::Nature => pick.nature = place,
        RoleKind::Duty => pick.duty = place,
    }
}

/// Reads the screen's keys. The number keys and T are not read while a text field has the
/// keyboard; Ctrl+A, Ctrl+Enter and Esc are.
fn read_keys(ui: &Ui, tab: TdsTab, role_open: bool) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let typing = ctx.egui_wants_keyboard_input();
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if !typing {
            for (tab, key) in
                TdsTab::ALL
                    .into_iter()
                    .zip([Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5])
            {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(Cmd::Tab(tab));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::T) {
                out.push(Cmd::Toggle);
            }
            let up = i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp);
            let down = i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown);
            // Tab first, so Tab then an arrow in one frame moves in the second list.
            if role_open && i.consume_key(Modifiers::NONE, Key::Tab) {
                out.push(Cmd::NextList);
            }
            if up > 0 {
                out.push(Cmd::Up(up));
            }
            if down > 0 {
                out.push(Cmd::Down(down));
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                out.push(Cmd::Open);
            }
        }
        if tab == TdsTab::Challans {
            if i.consume_key(Modifiers::NONE, Key::F8) {
                out.push(Cmd::ShowAll);
            }
            if i.consume_key(Modifiers::ALT, Key::R) {
                out.push(Cmd::Reconcile);
            }
        }
        if i.consume_key(Modifiers::COMMAND, Key::Enter) {
            out.push(Cmd::Alter);
        }
        if i.consume_key(Modifiers::COMMAND, Key::A) {
            out.push(Cmd::Save);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
    });
    out
}

impl Screen for TdsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("tds.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        let tax = self.tax.label();
        match self.tab {
            TdsTab::Payment => tr.t("tds.tab.payment"),
            TdsTab::Details if self.role_form.is_some() => tr.tf("tds.col.role", &[("tax", tax)]),
            TdsTab::Details => tr.tf("tds.key.details_name", &[("tax", tax)]),
            TdsTab::Challans if self.challan_form.is_some() => tr.t("tds.challan"),
            TdsTab::Challans => tr.t("tds.tab.challans"),
            TdsTab::Outstandings | TdsTab::Return => tr.t("tds.title"),
        }
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        const TABS: &str = "1 2 3 4 5";
        if matches!(self.feed, TdsFeed::NotEnabled { .. }) && self.tab != TdsTab::Details {
            return vec![
                KeyHint::new("Ctrl+Enter", tr.t("tds.key.record")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ];
        }
        match self.tab {
            TdsTab::Payment => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.post")),
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Details if self.role_form.is_some() => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_list")),
                KeyHint::new("\u{2191} \u{2193}", tr.t("tds.key.choose")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.save")),
                KeyHint::new("Esc", tr.t("tds.key.cancel")),
            ],
            TdsTab::Details => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Enter", tr.t("tds.key.alter_role")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.save")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Challans if self.challan_form.is_some() => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Alt+R", tr.t("tds.key.reconcile")),
                KeyHint::new("Esc", tr.t("tds.key.cancel")),
            ],
            TdsTab::Challans => vec![
                KeyHint::new("Enter", tr.t("tds.key.enter_challan")),
                KeyHint::new("F8", tr.t("tds.key.show_all")),
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Outstandings | TdsTab::Return => vec![
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("T", tr.t("tds.key.toggle")),
                KeyHint::new("Ctrl+Enter", tr.t("tds.alter")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        Some(self.key_bar_name(&self.tr))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        let worker = ctx.api.as_ref();
        let mut action = ScreenAction::Stay;
        for cmd in read_keys(ui, self.tab, self.role_form.is_some()) {
            if matches!(self.apply(cmd, worker), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        self.tick(worker);
        for cmd in self.draw(ui) {
            if matches!(self.apply(cmd, worker), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        if self.busy() {
            ui.ctx().request_repaint();
        }
        action
    }
}
