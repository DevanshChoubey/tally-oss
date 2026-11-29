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
use ledgerly_api::tds::rules::{DeductorOffice, DeductorStatus};
use ledgerly_core::{Date, FinancialYear};

pub use fetch::{PayRequest, RoleRow, TdsData, TdsFeed, last_quarter, month_of};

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
}

impl TdsTab {
    const ALL: [TdsTab; 4] = [
        TdsTab::Outstandings,
        TdsTab::Payment,
        TdsTab::Return,
        TdsTab::Details,
    ];

    fn index(self) -> usize {
        match self {
            TdsTab::Outstandings => 0,
            TdsTab::Payment => 1,
            TdsTab::Return => 2,
            TdsTab::Details => 3,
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
    /// The deductor type box was clicked: the next type.
    NextStatus,
    /// The office box was clicked: the other office.
    NextOffice,
    /// Esc: back.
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
                self.wanted = true;
            }
            Some(Done::Ready(Err(text))) => self.notice = Some((text, true)),
            Some(Done::Lost) => self.notice = Some((self.tr.t("tds.lost"), true)),
            None => {}
        }
    }

    fn apply(&mut self, cmd: Cmd, worker: Option<&crate::worker::ApiWorker>) -> ScreenAction {
        match cmd {
            Cmd::Back => return ScreenAction::Pop,
            Cmd::Tab(tab) => self.tab = tab,
            Cmd::Alter => self.tab = TdsTab::Details,
            Cmd::Toggle => {
                self.tax = match self.tax {
                    TaxKind::Tds => TaxKind::Tcs,
                    TaxKind::Tcs => TaxKind::Tds,
                };
                self.feed = TdsFeed::Loading;
                self.form_seeded = false;
                self.details_seeded = false;
                self.notice = None;
                self.wanted = true;
            }
            Cmd::NextStatus => {
                self.details.status = match self.details.status {
                    DeductorStatus::NotIndividualHuf => DeductorStatus::IndividualHufAboveLimit,
                    DeductorStatus::IndividualHufAboveLimit => {
                        DeductorStatus::IndividualHufWithinLimit
                    }
                    DeductorStatus::IndividualHufWithinLimit => DeductorStatus::NotIndividualHuf,
                };
            }
            Cmd::NextOffice => {
                self.details.office = match self.details.office {
                    DeductorOffice::Other => DeductorOffice::Government,
                    DeductorOffice::Government => DeductorOffice::Other,
                };
            }
            Cmd::Save => match self.tab {
                TdsTab::Payment => self.post(worker),
                TdsTab::Details => self.save_details(worker),
                TdsTab::Outstandings | TdsTab::Return => {}
            },
        }
        ScreenAction::Stay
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

/// Reads the screen's keys. The number keys and T are not read while a text field has the
/// keyboard; Ctrl+A, Ctrl+Enter and Esc are.
fn read_keys(ui: &Ui) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let typing = ctx.egui_wants_keyboard_input();
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if !typing {
            for (tab, key) in
                TdsTab::ALL
                    .into_iter()
                    .zip([Key::Num1, Key::Num2, Key::Num3, Key::Num4])
            {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(Cmd::Tab(tab));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::T) {
                out.push(Cmd::Toggle);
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
        match self.tab {
            TdsTab::Payment => tr.t("tds.tab.payment"),
            TdsTab::Details => tr.tf("tds.key.details_name", &[("tax", self.tax.label())]),
            TdsTab::Outstandings | TdsTab::Return => tr.t("tds.title"),
        }
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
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
                KeyHint::new("1 2 3 4", tr.t("tds.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Details => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.save")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Outstandings | TdsTab::Return => vec![
                KeyHint::new("1 2 3 4", tr.t("tds.key.tabs")),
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
        for cmd in read_keys(ui) {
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
