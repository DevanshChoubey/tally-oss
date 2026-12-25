//! The payroll screen, laid out as the mock's `payroll.*` states (`design/mock-v2/index.html`,
//! `SCREENS.payroll`): the pay sheet, an employee's pay slip, the attendance sheet, the salary
//! processed by the engine's auto-fill, the PF, ESI and professional tax statements, and the
//! Form 24Q and Form 16 data.
//!
//! Every figure is the engine's ([`ledgerly_api::Api::pay_sheet`], [`ledgerly_api::Api::pay_slip`],
//! [`ledgerly_api::Api::payroll_draft`] and the other payroll reports). The screen only lists
//! them; a total the engine does not give is left empty. A company with no payroll settings sees
//! why, and no figure. The first period, group, employee and quarter are picked as
//! `fetch::resolve` documents.
//!
//! The Masters tab (7) shows and alters the payroll settings (`settings_form`), and lists and
//! edits the units of work, the employee groups, the attendance/production types
//! (`masters_tab`), the employees (`employee_form`) and the pay heads with their ledgers
//! (`pay_head_form`). A company with no payroll settings records them with Ctrl+Enter.
//!
//! The Income tax tab (6) also lists the quarter's salary tax payments with their challans
//! (`salary_tax`, `salary_tax_draw`): Alt+C posts the payment of the tax still pending
//! ([`ledgerly_api::Api::salary_tax_payment_draft`]), Enter types a payment's challan
//! ([`ledgerly_api::Api::set_salary_challan`]) and Ctrl+E writes the quarter's Form 138 statement
//! file ([`ledgerly_api::Api::form_138_file`]), or shows the engine's reason for refusing it.

mod alter_voucher;
mod attendance_draw;
mod attendance_form;
mod attendance_tab;
mod draw;
mod employee_claims;
mod employee_draw;
mod employee_form;
mod employee_previous;
mod features;
mod fetch;
mod masters_draw;
mod masters_tab;
mod multi_create;
mod multi_create_draw;
mod opened;
mod pay_head_draw;
mod pay_head_form;
mod process_dates;
mod process_typed;
mod salary_draw;
mod salary_form;
mod salary_tax;
mod salary_tax_draw;
mod screen_pick;
mod settings_draw;
mod settings_form;

pub use alter_voucher::PayrollAlterScreen;

use egui::Ui;
use ledgerly_api::payroll::masters::{PayrollFeatures, PayrollMasters};
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::rules::masters::{EmployeeGroupId, EmployeeId};
use ledgerly_core::{Date, Outcome};

pub use attendance_form::{
    AttPick, AttendanceDraft, AttendanceForm, AttendanceLineDraft, FillDraft,
};
pub use attendance_tab::AttendanceTab;
pub use employee_claims::{ClaimsDraft, DeclarationDraft, RentDraft};
pub use employee_form::{
    BankDraft, EmpPick, EmployeeDraft, EmployeeForm, GeneralDraft, SeparationDraft, StatutoryDraft,
};
pub use employee_previous::PreviousDraft;
pub use features::{FeatureField, FeaturesForm};
pub use fetch::{PayrollData, PayrollFeed, Selection, quarter_dates};
pub use masters_tab::{
    GroupDraft, MasterForm, MastersTab, PayMasterDraft, PayMasterKind, PickField, SettingsForm,
    TypeDraft, UnitDraft,
};
pub use multi_create::{MPick, MultiCreate, MultiKind, MultiRow};
pub use pay_head_form::{
    CalcKind, ComputeKind, HeadPick, PayHeadBooks, PayHeadDraft, PayHeadForm, PerDayKind,
    RevisionDraft, SlabDraft, SlabKind,
};
pub use process_dates::ProcessDates;
pub use process_typed::TypedAmounts;
pub use salary_form::{SalPick, SalaryDraft, SalaryForm, SalaryLineDraft};
pub use salary_tax::{ChallanForm, PayForm, SalaryTaxTab, StatementForm};
pub use screen_pick::{ListKind, ScreenPick};
pub use settings_form::SettingsDraft;

use crate::i18n::Tr;
use crate::screens::wire::{Done, Latest};
use crate::{AppCtx, Screen, ScreenAction};

/// The tabs of the screen, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayrollTab {
    /// The pay sheet (1).
    PaySheet,
    /// One employee's pay slip (2).
    PaySlip,
    /// The attendance sheet (3).
    Attendance,
    /// The salary filled by the engine, to post (4).
    Process,
    /// PF, ESI and professional tax (5).
    Statutory,
    /// Form 24Q and Form 16 (6).
    IncomeTax,
    /// The payroll masters: units of work, employee groups, attendance/production types (7).
    Masters,
}

impl PayrollTab {
    const ALL: [PayrollTab; 7] = [
        PayrollTab::PaySheet,
        PayrollTab::PaySlip,
        PayrollTab::Attendance,
        PayrollTab::Process,
        PayrollTab::Statutory,
        PayrollTab::IncomeTax,
        PayrollTab::Masters,
    ];

    fn index(self) -> usize {
        match self {
            PayrollTab::PaySheet => 0,
            PayrollTab::PaySlip => 1,
            PayrollTab::Attendance => 2,
            PayrollTab::Process => 3,
            PayrollTab::Statutory => 4,
            PayrollTab::IncomeTax => 5,
            PayrollTab::Masters => 6,
        }
    }
}

/// A key or click the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// 1 to 7: that tab.
    Tab(PayrollTab),
    /// Ctrl+F4: the process tab.
    Process,
    /// Enter: the pay slip of the pay sheet's cursor row.
    Open,
    /// J or Down: the next pay sheet row.
    Down,
    /// K or Up: the previous pay sheet row.
    Up,
    /// F4: the list of groups, or of employees on the slip and Form 16.
    Next,
    /// Alt+F2: the list of months.
    Period,
    /// Q: the next quarter of Form 24Q.
    Quarter,
    /// The "process for" box was clicked: the next process.
    NextProcess,
    /// Ctrl+A: post the voucher of the process tab.
    Post,
    /// Enter in, or leaving, the process tab's From or To: process the typed period.
    ProcessDates,
    /// Enter in, or leaving, a typed amount of the process tab: fill the voucher with it.
    Typed,
    /// Alt+L, or a click on its box: the list of payroll ledgers on the process tab.
    Ledgers,
    /// Esc: back.
    Back,
    /// A key or click of the Masters tab.
    Master(masters_tab::MCmd),
    /// Ctrl+Enter on a company with no payroll settings: the settings form.
    Settings,
    /// A key or click of the attendance tab's vouchers.
    Attend(attendance_tab::ACmd),
    /// A key or click of the income tax tab's salary tax.
    Tax(salary_tax::TCmd),
    /// A key or click of the open Multi Create.
    Multi(multi_create::MuCmd),
    /// F11: the company features of payroll.
    Features,
    /// A key or click of the open F11 form.
    Feature(features::FCmd),
}

/// What a post came back with.
type ActionReply = Result<String, String>;

/// The payroll screen.
pub struct PayrollScreen {
    /// Esc on typed text asks first.
    leaving: crate::ui::leave::Typed,
    /// The date the first period falls back to.
    today: Date,
    /// The tab on show.
    tab: PayrollTab,
    /// What the engine said.
    feed: PayrollFeed,
    /// What the reports are asked for; `None` until the first answer picks it.
    selection: Option<Selection>,
    /// The pay sheet row under the cursor.
    row: usize,
    /// The read in flight.
    call: Latest<PayrollFeed>,
    /// A read is wanted.
    wanted: bool,
    /// The post in flight.
    action: Latest<ActionReply>,
    /// What the last post said, and whether it went wrong.
    notice: Option<(String, bool)>,
    /// The Masters tab.
    masters: MastersTab,
    /// The create form to open once the masters are read (a palette row asked for it).
    pending_create: Option<PayMasterKind>,
    /// The attendance tab's vouchers.
    attendance: AttendanceTab,
    /// A new attendance voucher is to open once the vouchers are read (a palette row asked).
    pending_attendance: bool,
    /// The income tax tab's salary tax: its payments, challans and statement file.
    salary_tax: SalaryTaxTab,
    /// The process tab's From and To, as typed.
    dates: ProcessDates,
    /// The process tab's typed amounts.
    typed: TypedAmounts,
    /// The open F4 or Alt+F2 list.
    pick: Option<ScreenPick>,
    /// The open Multi Create (Alt+H on the employee groups or employees).
    multi: Option<MultiCreate>,
    /// The open F11 form.
    features: Option<FeaturesForm>,
    /// The F11 save in flight.
    features_call: Latest<ActionReply>,
    /// The strings of the current language.
    tr: Tr,
}

impl PayrollScreen {
    /// The screen; the period falls back to the month of `today` when no salary is posted.
    #[must_use]
    pub fn new(today: Date) -> Self {
        Self {
            leaving: crate::ui::leave::Typed::default(),
            today,
            tab: PayrollTab::PaySheet,
            feed: PayrollFeed::Loading,
            selection: None,
            row: 0,
            call: Latest::default(),
            wanted: true,
            action: Latest::default(),
            notice: None,
            masters: MastersTab::default(),
            pending_create: None,
            attendance: AttendanceTab::default(),
            pending_attendance: false,
            salary_tax: SalaryTaxTab::default(),
            dates: ProcessDates::default(),
            typed: TypedAmounts::default(),
            pick: None,
            multi: None,
            features: None,
            features_call: Latest::default(),
            tr: crate::i18n::current(),
        }
    }

    /// The screen, opening the Masters tab's create form of `kind` once the masters are read. A
    /// company with no payroll settings sees why, and no form.
    #[must_use]
    pub fn creating(today: Date, kind: PayMasterKind) -> Self {
        Self {
            pending_create: Some(kind),
            ..Self::new(today)
        }
    }

    /// The screen, opening a new attendance voucher on the attendance tab once the vouchers are
    /// read. A company with no payroll settings sees why, and no form.
    #[must_use]
    pub fn creating_attendance(today: Date) -> Self {
        Self {
            pending_attendance: true,
            ..Self::new(today)
        }
    }

    /// The attendance tab's vouchers.
    #[must_use]
    pub fn attendance(&self) -> &AttendanceTab {
        &self.attendance
    }

    /// The attendance tab's vouchers, to change (a test fills the form as typing would).
    pub fn attendance_mut(&mut self) -> &mut AttendanceTab {
        &mut self.attendance
    }

    /// The income tax tab's salary tax.
    #[must_use]
    pub fn salary_tax(&self) -> &SalaryTaxTab {
        &self.salary_tax
    }

    /// The income tax tab's salary tax, to change (a test types in its forms).
    pub fn salary_tax_mut(&mut self) -> &mut SalaryTaxTab {
        &mut self.salary_tax
    }

    /// Opens the pick list of `field` on the attendance voucher form, as a click on its box does.
    pub fn open_attendance_pick(&mut self, field: AttPick) {
        let none = PayrollMasters::default();
        let m = match &self.feed {
            PayrollFeed::Ready(d) => &d.masters,
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => &none,
        };
        self.attendance.open_pick(m, field, &self.tr);
    }

    /// The process tab's From and To, to change (a test types them as typing would).
    pub fn process_dates_mut(&mut self) -> &mut ProcessDates {
        &mut self.dates
    }

    /// Processes the typed From and To, as Enter in either field does: the process tab then
    /// shows the engine's draft, or its refusal, for that period.
    /// The voucher date and the narration are taken with it.
    pub fn fill_process_dates(&mut self) {
        self.read_process_dates();
    }

    /// As [`Self::fill_process_dates`]; whether every date could be read.
    fn read_process_dates(&mut self) -> bool {
        let Some(s) = self.selection.as_mut() else {
            return true;
        };
        match self.dates.fill(s, &self.tr) {
            Ok(()) => true,
            Err(text) => {
                self.notice = Some((text, true));
                false
            }
        }
    }

    /// The process tab's typed amounts, to change (a test types them as typing would).
    pub fn typed_mut(&mut self) -> &mut TypedAmounts {
        &mut self.typed
    }

    /// Fills the voucher with the typed amounts, as Enter in one of the fields does; whether they
    /// could all be read.
    pub fn fill_typed(&mut self) -> bool {
        let read = match self.data() {
            Some(data) => self.typed.read(data, &self.tr),
            None => return true,
        };
        match read {
            Ok(values) => {
                if self.notice.as_ref().is_some_and(|(_, bad)| *bad) {
                    self.notice = None;
                }
                if let Some(s) = self.selection.as_mut() {
                    s.user_values = values;
                }
                true
            }
            Err(text) => {
                self.notice = Some((text, true));
                false
            }
        }
    }

    /// The open F11 form.
    #[must_use]
    pub fn features_form(&self) -> Option<&FeaturesForm> {
        self.features.as_ref()
    }

    /// The open F11 form, to change (a test sets a switch as Space would).
    pub fn features_form_mut(&mut self) -> Option<&mut FeaturesForm> {
        self.features.as_mut()
    }

    /// The company features the engine gave last; `None` before the first answer.
    fn current_features(&self) -> Option<PayrollFeatures> {
        match &self.feed {
            PayrollFeed::Ready(d) => Some(d.features),
            PayrollFeed::NotMaintained { features, .. } => Some(*features),
            // Not set is answered only while payroll and its statutory features are on.
            PayrollFeed::NotSet { .. } => Some(PayrollFeatures {
                maintain: true,
                statutory: true,
            }),
            PayrollFeed::Loading | PayrollFeed::Failed(_) => None,
        }
    }

    /// Acts on F11, a key of its form, or any key while payroll is not maintained (only Esc
    /// and F11 act then); `None` for a key the rest of the screen acts on.
    fn apply_features(
        &mut self,
        cmd: Cmd,
        worker: Option<&crate::worker::ApiWorker>,
    ) -> Option<ScreenAction> {
        if let Cmd::Feature(c) = cmd {
            self.feature(c, worker);
            return Some(ScreenAction::Stay);
        }
        if cmd == Cmd::Features {
            if self.features.is_none()
                && !self.masters.modal()
                && !self.attendance.modal()
                && !self.salary_tax.modal()
                && let Some(f) = self.current_features()
            {
                self.notice = None;
                self.features = Some(FeaturesForm::new(f));
            }
            return Some(ScreenAction::Stay);
        }
        if matches!(self.feed, PayrollFeed::NotMaintained { .. }) {
            return Some(if cmd == Cmd::Back {
                ScreenAction::Pop
            } else {
                ScreenAction::Stay
            });
        }
        None
    }

    /// The key hints of the F11 form, or of a company that does not maintain payroll.
    fn features_keys(&self, tr: &Tr) -> Option<Vec<crate::screen::KeyHint>> {
        use crate::screen::KeyHint;
        if self.features.is_some() {
            return Some(vec![
                KeyHint::new("Up/Down", tr.t("payroll.features.key.field")),
                KeyHint::new("Space", tr.t("payroll.features.key.yes_no")),
                KeyHint::new("Ctrl+A", tr.t("payroll.masters.key.save")),
                KeyHint::new("Esc", tr.t("payroll.masters.key.cancel")),
            ]);
        }
        if matches!(self.feed, PayrollFeed::NotMaintained { .. }) {
            return Some(vec![
                KeyHint::new("F11", tr.t("payroll.features.key.open")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ]);
        }
        None
    }

    /// Acts on a key or click of the F11 form; Ctrl+A saves it through the engine.
    fn feature(&mut self, cmd: features::FCmd, worker: Option<&crate::worker::ApiWorker>) {
        let Some(form) = self.features.as_mut() else {
            return;
        };
        match cmd {
            features::FCmd::Step => form.step(),
            features::FCmd::Toggle => form.toggle(),
            features::FCmd::Click(field) => {
                form.field = field;
                form.toggle();
            }
            features::FCmd::Cancel => self.features = None,
            features::FCmd::Save => {
                let Some(worker) = worker else {
                    return;
                };
                if self.features_call.is_pending() {
                    return;
                }
                let (opened, draft) = (form.opened, form.draft);
                let tr = self.tr.clone();
                self.features_call.start(worker, move |api| {
                    let saved = crate::shell::submit::save_opened(
                        api,
                        "payroll.features.title",
                        &opened,
                        ledgerly_api::Api::payroll_features,
                        |api| Ok(api.set_payroll_features(&draft)),
                    )?;
                    match saved {
                        Ok(Outcome::Value(())) => Ok(tr.t("payroll.features.saved")),
                        Ok(Outcome::Unsupported(u)) => Err(tr.tf(
                            "payroll.masters.not_saved",
                            &[("what", &u.what), ("reason", &u.reason)],
                        )),
                        Err(e) => {
                            Err(tr.tf("payroll.masters.failed", &[("error", &e.to_string())]))
                        }
                    }
                });
            }
        }
    }

    /// The open F4 or Alt+F2 list.
    #[must_use]
    pub fn pick_list(&self) -> Option<&ScreenPick> {
        self.pick.as_ref()
    }

    /// The lines the open F4 or Alt+F2 list shows, after its filter.
    #[must_use]
    pub fn pick_lines(&self) -> Vec<String> {
        self.shown_lines()
    }

    /// The Masters tab.
    #[must_use]
    pub fn masters(&self) -> &MastersTab {
        &self.masters
    }

    /// The Masters tab, to change (a test fills the form's draft as typing would).
    pub fn masters_mut(&mut self) -> &mut MastersTab {
        &mut self.masters
    }

    /// Opens the pick list of `field` on the open form, as a click on its box does.
    pub fn open_pick(&mut self, field: PickField) {
        let none = PayrollMasters::default();
        let m = match &self.feed {
            PayrollFeed::Ready(d) => &d.masters,
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => &none,
        };
        self.masters.open_pick(m, field, &self.tr);
    }

    /// Opens the pick list of `field` on the open employee form, as a click on its box does.
    pub fn open_employee_pick(&mut self, field: EmpPick) {
        let none = PayrollMasters::default();
        let m = match &self.feed {
            PayrollFeed::Ready(d) => &d.masters,
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => &none,
        };
        self.masters.open_employee_pick(m, field, &self.tr);
    }

    /// Opens the pick list of `field` on the open pay head form, as a click on its box does.
    pub fn open_head_pick(&mut self, field: HeadPick) {
        let none = PayrollMasters::default();
        let m = match &self.feed {
            PayrollFeed::Ready(d) => &d.masters,
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => &none,
        };
        self.masters.open_head_pick(m, field, &self.tr);
    }

    /// Opens the pick list of `field` on the open salary details form, as a click on its box
    /// does.
    pub fn open_salary_pick(&mut self, field: SalPick) {
        let none = PayrollMasters::default();
        let m = match &self.feed {
            PayrollFeed::Ready(d) => &d.masters,
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => &none,
        };
        self.masters.open_salary_pick(m, field, &self.tr);
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &PayrollFeed {
        &self.feed
    }

    /// The tab on show.
    #[must_use]
    pub fn tab(&self) -> PayrollTab {
        self.tab
    }

    /// What the reports are asked for, once the first answer has picked it.
    #[must_use]
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// What the last post said.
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
            || self.masters.busy()
            || self.attendance.busy()
            || self.salary_tax.busy()
            || self.multi.as_ref().is_some_and(MultiCreate::busy)
            || self.features_call.is_pending()
            || matches!(self.feed, PayrollFeed::Loading)
    }

    fn data(&self) -> Option<&PayrollData> {
        match &self.feed {
            PayrollFeed::Ready(d) => Some(d),
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => None,
        }
    }

    /// The employee on the pay sheet's cursor row.
    fn sheet_employee(&self) -> Option<EmployeeId> {
        match &self.data()?.sheet {
            Outcome::Value(s) => s
                .rows
                .get(self.row.min(s.rows.len().saturating_sub(1)))
                .map(|r| r.employee),
            Outcome::Unsupported(_) => None,
        }
    }

    fn employee_name(&self, id: Option<EmployeeId>) -> Option<String> {
        let id = id?;
        self.data()?.employees.get(&id).map(|e| e.name.clone())
    }

    /// The keys of the Masters tab, the attendance tab and the screen, in that order.
    fn read_all_keys(&self, ui: &Ui) -> Vec<Cmd> {
        if self.features.is_some() {
            return features::read_keys(ui)
                .into_iter()
                .map(Cmd::Feature)
                .collect();
        }
        let on_masters =
            self.tab == PayrollTab::Masters && matches!(self.feed, PayrollFeed::Ready(_));
        let mut keys: Vec<Cmd> = masters_tab::read_keys(ui, &self.masters, on_masters)
            .into_iter()
            .map(Cmd::Master)
            .collect();
        let on_attendance =
            self.tab == PayrollTab::Attendance && matches!(self.feed, PayrollFeed::Ready(_));
        if on_attendance || self.attendance.modal() {
            keys.extend(
                attendance_tab::read_keys(ui, &self.attendance, on_attendance)
                    .into_iter()
                    .map(Cmd::Attend),
            );
        }
        let on_tax =
            self.tab == PayrollTab::IncomeTax && matches!(self.feed, PayrollFeed::Ready(_));
        if on_tax || self.salary_tax.modal() {
            keys.extend(
                salary_tax::read_keys(ui, &self.salary_tax, on_tax)
                    .into_iter()
                    .map(Cmd::Tax),
            );
        }
        if !self.masters.modal() && !self.attendance.modal() && !self.salary_tax.modal() {
            keys.extend(read_keys(ui));
        }
        keys
    }

    /// Looks at the post and the F11 save in flight.
    fn poll_saves(&mut self) {
        match self.action.poll() {
            Some(Done::Ready(Ok(text))) => {
                self.notice = Some((text, false));
                self.wanted = true;
                // The voucher that took the amounts is posted.
                if let Some(s) = self.selection.as_mut() {
                    self.typed.clear(s);
                    self.leaving.saved();
                }
            }
            Some(Done::Ready(Err(text))) => self.notice = Some((text, true)),
            Some(Done::Lost) => self.notice = Some((self.tr.t("payroll.lost"), true)),
            None => {}
        }
        match self.features_call.poll() {
            Some(Done::Ready(Ok(text))) => {
                self.features = None;
                self.notice = Some((text, false));
                self.wanted = true;
            }
            Some(Done::Ready(Err(text))) => self.notice = Some((text, true)),
            Some(Done::Lost) => self.notice = Some((self.tr.t("payroll.lost"), true)),
            None => {}
        }
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if let Some(s) = self.selection.as_mut() {
            self.typed.follow(s);
        }
        if let Some(worker) = worker {
            if !self.wanted
                && !self.call.is_pending()
                && let Some(data) = self.data()
                && self.selection.as_ref() != Some(&data.selection)
            {
                self.wanted = true;
            }
            if self.wanted || self.call.is_stale() {
                self.wanted = false;
                let (today, selection) = (self.today, self.selection.clone());
                self.call
                    .start(worker, move |api| fetch::fetch(api, today, selection));
            }
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => {
                if let PayrollFeed::Ready(data) = &feed
                    && self.selection.is_none()
                {
                    self.selection = Some(data.selection.clone());
                }
                if matches!(feed, PayrollFeed::Ready(_))
                    && let Some(kind) = self.pending_create.take()
                {
                    self.tab = PayrollTab::Masters;
                    self.masters.create(kind);
                }
                if let PayrollFeed::Ready(data) = &feed {
                    self.masters.set_books(data.pay_head_books.clone());
                    if std::mem::take(&mut self.pending_attendance) {
                        self.tab = PayrollTab::Attendance;
                        let (_, next, last) = attendance_context(data);
                        self.attendance.create(next, last);
                    }
                }
                self.feed = feed;
            }
            Some(Done::Lost) => self.feed = PayrollFeed::Failed(self.tr.t("payroll.lost")),
            None => {}
        }
        self.poll_saves();
        self.poll_multi();
        if let Some((text, bad)) = self.masters.poll(&self.tr) {
            self.wanted |= !bad;
            self.notice = Some((text, bad));
        }
        if let Some((text, bad)) = self.attendance.poll(&self.tr) {
            self.wanted |= !bad;
            self.notice = Some((text, bad));
        }
        if let Some((text, bad)) = self.salary_tax.poll(&self.tr) {
            self.wanted |= !bad;
            self.notice = Some((text, bad));
        }
        if let PayrollFeed::Ready(data) = &self.feed {
            self.salary_tax.follow(&data.banks, worker, &self.tr);
        }
        if let Some(s) = &mut self.selection {
            self.dates.follow(s);
        }
    }

    /// Acts on `cmd` on a company with no payroll settings: only Esc and the settings form.
    fn apply_not_set(
        &mut self,
        cmd: Cmd,
        worker: Option<&crate::worker::ApiWorker>,
    ) -> ScreenAction {
        match cmd {
            Cmd::Back => ScreenAction::Pop,
            Cmd::Settings => {
                if !self.masters.modal() {
                    self.masters.open_settings(None);
                }
                ScreenAction::Stay
            }
            // Only the settings form is open on such a company.
            Cmd::Master(c) => {
                self.master(c, worker);
                ScreenAction::Stay
            }
            Cmd::Tab(_)
            | Cmd::Attend(_)
            | Cmd::Tax(_)
            | Cmd::Process
            | Cmd::Open
            | Cmd::Down
            | Cmd::Up
            | Cmd::Next
            | Cmd::Period
            | Cmd::Quarter
            | Cmd::NextProcess
            | Cmd::ProcessDates
            | Cmd::Typed
            | Cmd::Ledgers
            | Cmd::Multi(_)
            | Cmd::Features
            | Cmd::Feature(_)
            | Cmd::Post => ScreenAction::Stay,
        }
    }

    fn apply(&mut self, cmd: Cmd, worker: Option<&crate::worker::ApiWorker>) -> ScreenAction {
        if let Some(action) = self.apply_features(cmd, worker) {
            return action;
        }
        if matches!(self.feed, PayrollFeed::NotSet { .. }) {
            return self.apply_not_set(cmd, worker);
        }
        match cmd {
            Cmd::Back => return ScreenAction::Pop,
            // The Masters tab reads its own Ctrl+Enter; elsewhere it does nothing. F11 and its
            // form are handled before the match.
            Cmd::Settings | Cmd::Features | Cmd::Feature(_) => {}
            Cmd::Tab(tab) => self.tab = tab,
            Cmd::Process => self.tab = PayrollTab::Process,
            Cmd::Open => {
                if self.tab == PayrollTab::PaySheet
                    && let Some(employee) = self.sheet_employee()
                    && let Some(s) = self.selection.as_mut()
                {
                    s.employee = Some(employee);
                    self.tab = PayrollTab::PaySlip;
                }
            }
            Cmd::Master(c) => self.master(c, worker),
            Cmd::Attend(c) => self.attend(c, worker),
            Cmd::Tax(c) => self.tax(c, worker),
            Cmd::Multi(c) => self.multi_cmd(c, worker),
            Cmd::Down | Cmd::Up if self.tab == PayrollTab::Attendance => {
                let len = self.data().map_or(0, |d| attendance_context(d).0.len());
                self.attendance.step(cmd == Cmd::Down, len);
            }
            Cmd::Down | Cmd::Up if self.tab == PayrollTab::Masters => {
                let len = self
                    .data()
                    .map_or(0, |d| self.masters.row_count(&d.masters, &self.tr));
                self.masters.step(cmd == Cmd::Down, len);
            }
            Cmd::Down => {
                if self.tab == PayrollTab::PaySheet
                    && let Some(Outcome::Value(sheet)) = self.data().map(|d| &d.sheet)
                    && self.row + 1 < sheet.rows.len()
                {
                    self.row += 1;
                }
            }
            Cmd::Up => {
                if self.tab == PayrollTab::PaySheet {
                    self.row = self.row.saturating_sub(1);
                }
            }
            Cmd::Next => self.open_f4(),
            Cmd::Period => self.open_months(),
            Cmd::Quarter => {
                if let Some(s) = self.selection.as_mut() {
                    s.quarter = s.quarter % 4 + 1;
                }
            }
            Cmd::NextProcess => {
                if let Some(s) = self.selection.as_mut() {
                    s.process = match s.process {
                        Process::Salary => Process::PfContribution,
                        Process::PfContribution => Process::EsiContribution,
                        Process::EsiContribution => Process::NpsContribution,
                        Process::NpsContribution => Process::Salary,
                    };
                    // PF, ESI and salary are each payable on a ledger of their own.
                    s.process_ledger = None;
                }
            }
            Cmd::Post => {
                if self.tab == PayrollTab::Process {
                    self.post(worker);
                }
            }
            Cmd::ProcessDates => self.fill_process_dates(),
            Cmd::Typed => {
                self.fill_typed();
            }
            Cmd::Ledgers => self.open_ledgers(),
        }
        ScreenAction::Stay
    }

    /// Acts on a key or click of the Masters tab.
    fn master(&mut self, cmd: masters_tab::MCmd, worker: Option<&crate::worker::ApiWorker>) {
        let none = PayrollMasters::default();
        let m = match &self.feed {
            PayrollFeed::Ready(d) => &d.masters,
            PayrollFeed::Loading
            | PayrollFeed::NotSet { .. }
            | PayrollFeed::NotMaintained { .. }
            | PayrollFeed::Failed(_) => &none,
        };
        if let Some(notice) = self.masters.apply(cmd, m, worker, &self.tr) {
            self.notice = Some(notice);
        }
    }

    /// Acts on a key or click of the attendance tab's vouchers.
    fn attend(&mut self, cmd: attendance_tab::ACmd, worker: Option<&crate::worker::ApiWorker>) {
        let PayrollFeed::Ready(data) = &self.feed else {
            return;
        };
        let (listed, next, last) = attendance_context(data);
        if let Some(notice) =
            self.attendance
                .apply(cmd, &data.masters, (&listed, next, last), worker, &self.tr)
        {
            self.notice = Some(notice);
        }
    }

    /// Acts on a key or click of the income tax tab's salary tax.
    fn tax(&mut self, cmd: salary_tax::TCmd, worker: Option<&crate::worker::ApiWorker>) {
        let PayrollFeed::Ready(data) = &self.feed else {
            return;
        };
        let cx = salary_tax::Context {
            quarter: data.selection.quarter,
            dates: data.quarter_dates,
            payments: &data.salary_tax_payments,
            banks: &data.banks,
        };
        if matches!(
            cmd,
            salary_tax::TCmd::Pay | salary_tax::TCmd::Statement | salary_tax::TCmd::Challan
        ) {
            self.notice = None;
        }
        if let Some(notice) = self
            .salary_tax
            .apply(cmd, &cx, self.today, worker, &self.tr)
        {
            self.notice = Some(notice);
        }
    }

    /// Posts the voucher the process tab shows. After the post the process tab keeps its
    /// choices, so it then shows the engine's reason why the same salary cannot be processed
    /// twice; the reports read again.
    fn post(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        // A date, narration or amount still in its field is read first, and the voucher on show has to be the one
        // filled with it: nothing is posted that was not seen.
        if !self.read_process_dates() || !self.fill_typed() {
            return;
        }
        if self
            .data()
            .is_some_and(|d| Some(&d.selection) != self.selection.as_ref())
        {
            self.notice = Some((self.tr.t("payroll.process.check_again"), true));
            return;
        }
        let Some(data) = self.data() else {
            return;
        };
        if !matches!(data.draft, Some(Outcome::Value(_))) {
            self.notice = Some((self.tr.t("payroll.process.nothing"), true));
            return;
        }
        let Some(selection) = self.selection.clone() else {
            return;
        };
        let shown = match &data.draft {
            Some(Outcome::Value(draft)) if data.selection == selection => {
                Some(draft.voucher.clone())
            }
            Some(Outcome::Value(_) | Outcome::Unsupported(_)) | None => None,
        };
        let tr = self.tr.clone();
        self.action.start_asking(worker, move |api| {
            fetch::post(api, &selection, shown.as_ref())
                .map(|number| tr.tf("payroll.process.posted", &[("number", &number)]))
        });
    }

    /// The group's name in `data`; "All employees" for none, its number when it has no name.
    fn group_name(&self, data: &PayrollData, group: Option<EmployeeGroupId>) -> String {
        match group {
            None => self.tr.t("payroll.all_employees"),
            Some(g) => data
                .groups
                .iter()
                .find(|(id, _)| *id == g)
                .map_or_else(|| g.0.to_string(), |(_, n)| n.clone()),
        }
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        match &self.feed {
            PayrollFeed::NotMaintained { company, .. } => {
                tr.tf("payroll.subtitle_not_maintained", &[("company", company)])
            }
            PayrollFeed::Ready(data) => match &data.config {
                Some(config) if data.features.statutory_on() => tr.tf(
                    "payroll.subtitle",
                    &[
                        ("company", &data.company),
                        ("pf", &config.pf_establishment),
                        ("esi", &config.esi_employer_code),
                    ],
                ),
                Some(_) | None => tr.tf(
                    "payroll.subtitle_statutory_off",
                    &[("company", &data.company)],
                ),
            },
            PayrollFeed::NotSet { company, .. } => {
                tr.tf("payroll.subtitle_off", &[("company", company)])
            }
            PayrollFeed::Loading | PayrollFeed::Failed(_) => String::new(),
        }
    }
}

/// The period's attendance vouchers, the number a new one takes and the date it opens with:
/// the last voucher's date (the help's "last entry date"), else the period's last day.
fn attendance_context(
    data: &PayrollData,
) -> (
    Vec<&ledgerly_api::payroll::vouchers::AttendanceVoucher>,
    u64,
    Date,
) {
    let listed = attendance_tab::in_period(&data.attendance_vouchers, data.selection.period);
    let last = data
        .attendance_vouchers
        .iter()
        .map(|v| v.date)
        .max()
        .unwrap_or(data.selection.period.1);
    (listed, data.next_attendance, last)
}

/// The key hints of the income tax tab while one of its forms is open.
fn tax_keys(tab: &SalaryTaxTab, tr: &Tr) -> Option<Vec<crate::screen::KeyHint>> {
    use crate::screen::KeyHint;
    let primary = if tab.pay_form().is_some() {
        tr.t("payroll.tax.key.post")
    } else if tab.challan_form().is_some() {
        tr.t("payroll.masters.key.save")
    } else if tab.statement_form().is_some() {
        tr.t("payroll.f138.key.write")
    } else {
        return None;
    };
    // The shared form keys (ui::form): Enter moves on, and a pick field's list is its own.
    Some(vec![
        KeyHint::new("Enter", tr.t("payroll.tax.key.field")),
        KeyHint::new("Ctrl+A", primary),
        KeyHint::new("Esc", tr.t("payroll.masters.key.cancel")),
    ])
}

/// The key hints of the attendance tab while its form or question is open.
fn attendance_keys(tab: &AttendanceTab, tr: &Tr) -> Option<Vec<crate::screen::KeyHint>> {
    use crate::screen::KeyHint;
    if tab.picking() {
        return Some(vec![
            KeyHint::new("Up/Down", tr.t("payroll.masters.key.move")),
            KeyHint::new("Enter", tr.t("payroll.masters.key.choose")),
            KeyHint::new("Esc", tr.t("payroll.masters.key.close")),
        ]);
    }
    if let Some(form) = tab.form() {
        let mut keys = vec![KeyHint::new("Ctrl+A", tr.t("payroll.masters.key.save"))];
        if form.fill.is_none() && form.draft.alters.is_none() {
            keys.push(KeyHint::new("Ctrl+F", tr.t("payroll.voucher.key.autofill")));
        }
        keys.push(KeyHint::new("Esc", tr.t("payroll.masters.key.cancel")));
        return Some(keys);
    }
    if tab.asking().is_some() {
        return Some(vec![
            KeyHint::new("Y", tr.t("payroll.masters.key.delete")),
            KeyHint::new("N", tr.t("payroll.masters.key.keep")),
        ]);
    }
    None
}

/// Reads the screen's keys. The letter and number keys and Enter are not read while a text
/// field has the keyboard. Ctrl+F4 is read before F4 and Alt+F2 before anything else on F2,
/// since a key read with fewer modifiers also matches one pressed with more.
fn read_keys(ui: &Ui) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let typing = ctx.egui_wants_keyboard_input();
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        // Before Enter, which also matches Ctrl+Enter.
        if i.consume_key(Modifiers::COMMAND, Key::Enter) {
            out.push(Cmd::Settings);
        }
        if i.consume_key(Modifiers::COMMAND, Key::F4) {
            out.push(Cmd::Process);
        }
        if i.consume_key(Modifiers::ALT, Key::F2) {
            out.push(Cmd::Period);
        }
        if i.consume_key(Modifiers::NONE, Key::F4) {
            out.push(Cmd::Next);
        }
        if i.consume_key(Modifiers::ALT, Key::L) {
            out.push(Cmd::Ledgers);
        }
        if i.consume_key(Modifiers::COMMAND, Key::A) {
            out.push(Cmd::Post);
        }
        if i.consume_key(Modifiers::NONE, Key::F11) {
            out.push(Cmd::Features);
        }
        if !typing {
            for (tab, key) in PayrollTab::ALL.into_iter().zip([
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
            ]) {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(Cmd::Tab(tab));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::Q) {
                out.push(Cmd::Quarter);
            }
            if i.consume_key(Modifiers::NONE, Key::J)
                || i.consume_key(Modifiers::NONE, Key::ArrowDown)
            {
                out.push(Cmd::Down);
            }
            if i.consume_key(Modifiers::NONE, Key::K)
                || i.consume_key(Modifiers::NONE, Key::ArrowUp)
            {
                out.push(Cmd::Up);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                out.push(Cmd::Open);
            }
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
    });
    out
}

/// The key hints of the Masters tab: those of the open pick list, question or form, or the
/// list's.
fn masters_keys(tab: &MastersTab, tr: &Tr) -> Vec<crate::screen::KeyHint> {
    use crate::screen::KeyHint;
    if tab.picking() {
        let mut keys = vec![
            KeyHint::new("Up/Down", tr.t("payroll.masters.key.move")),
            KeyHint::new("Enter", tr.t("payroll.masters.key.choose")),
        ];
        if tab.employee().and_then(EmployeeForm::pick).map(|p| p.0) == Some(EmpPick::Under) {
            keys.push(KeyHint::new("Alt+C", tr.t("payroll.masters.key.create")));
        }
        keys.push(KeyHint::new("Esc", tr.t("payroll.masters.key.close")));
        return keys;
    }
    if tab.salary().is_some() {
        return vec![
            KeyHint::new("Ctrl+A", tr.t("payroll.masters.key.save")),
            KeyHint::new("Alt+Up/Down", tr.t("payroll.salary.key.move_line")),
            KeyHint::new("Esc", tr.t("payroll.masters.key.cancel")),
        ];
    }
    if tab.form().is_some()
        || tab.settings().is_some()
        || tab.employee().is_some()
        || tab.pay_head().is_some()
    {
        return vec![
            KeyHint::new("Ctrl+A", tr.t("payroll.masters.key.save")),
            KeyHint::new("Esc", tr.t("payroll.masters.key.cancel")),
        ];
    }
    if tab.asking().is_some() {
        return vec![
            KeyHint::new("Y", tr.t("payroll.masters.key.delete")),
            KeyHint::new("N", tr.t("payroll.masters.key.keep")),
        ];
    }
    if tab.kind() == PayMasterKind::Settings && tab.statutory_off() {
        return vec![
            KeyHint::new("Alt+Left/Right", tr.t("payroll.masters.key.kind")),
            KeyHint::new("F11", tr.t("payroll.features.key.open")),
            KeyHint::new("1-7", tr.t("payroll.key.tabs")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ];
    }
    if tab.kind() == PayMasterKind::Settings {
        return vec![
            KeyHint::new("Alt+Left/Right", tr.t("payroll.masters.key.kind")),
            KeyHint::new("Ctrl+Enter", tr.t("payroll.masters.key.alter")),
            KeyHint::new("1-7", tr.t("payroll.key.tabs")),
            KeyHint::new("Esc", tr.t("chrome.back")),
        ];
    }
    vec![
        KeyHint::new("Alt+Left/Right", tr.t("payroll.masters.key.kind")),
        KeyHint::new("Alt+C", tr.t("payroll.masters.key.create")),
        KeyHint::new("Ctrl+Enter", tr.t("payroll.masters.key.alter")),
        KeyHint::new("Alt+D", tr.t("payroll.masters.key.delete")),
        KeyHint::new("1-7", tr.t("payroll.key.tabs")),
        KeyHint::new("Esc", tr.t("chrome.back")),
    ]
}

impl Screen for PayrollScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("payroll.title")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        if self.features.is_some() {
            return tr.t("payroll.features.key_name");
        }
        if let Some(pick) = &self.pick {
            return tr.t(screen_pick::caption_key(pick.kind));
        }
        if let Some(mc) = &self.multi {
            return tr.t(mc.title_key());
        }
        if let Some(heading) = self.masters.settings().and(self.masters.form_title(tr)) {
            return heading;
        }
        match self.tab {
            PayrollTab::Process if !matches!(self.feed, PayrollFeed::NotSet { .. }) => {
                tr.t("payroll.key.process_name")
            }
            PayrollTab::IncomeTax if !matches!(self.feed, PayrollFeed::NotSet { .. }) => {
                tr.t("payroll.tab.income_tax")
            }
            PayrollTab::Attendance if !matches!(self.feed, PayrollFeed::NotSet { .. }) => self
                .attendance
                .form_title(tr)
                .unwrap_or_else(|| tr.t("payroll.title")),
            PayrollTab::Masters if !matches!(self.feed, PayrollFeed::NotSet { .. }) => self
                .masters
                .form_title(tr)
                .unwrap_or_else(|| tr.t("payroll.title")),
            PayrollTab::PaySheet
            | PayrollTab::PaySlip
            | PayrollTab::Attendance
            | PayrollTab::Process
            | PayrollTab::Statutory
            | PayrollTab::IncomeTax
            | PayrollTab::Masters => tr.t("payroll.title"),
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one list of hints per tab and open form, as the mock's key bars"
    )]
    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        if let Some(keys) = self.features_keys(tr) {
            return keys;
        }
        if matches!(self.feed, PayrollFeed::NotSet { .. }) {
            if self.masters.modal() {
                return masters_keys(&self.masters, tr);
            }
            return vec![
                KeyHint::new("Ctrl+Enter", tr.t("payroll.settings.title")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ];
        }
        if let Some(mc) = &self.multi {
            return if mc.pick.is_some() {
                vec![
                    KeyHint::new("Up/Down", tr.t("payroll.masters.key.move")),
                    KeyHint::new("Enter", tr.t("payroll.masters.key.choose")),
                    KeyHint::new("Esc", tr.t("payroll.masters.key.close")),
                ]
            } else {
                vec![
                    KeyHint::new("Ctrl+A", tr.t("payroll.masters.key.save")),
                    KeyHint::new("Esc", tr.t("payroll.masters.key.cancel")),
                ]
            };
        }
        if self.pick.is_some() {
            return vec![
                KeyHint::new("Up/Down", tr.t("payroll.masters.key.move")),
                KeyHint::new("Enter", tr.t("payroll.masters.key.choose")),
                KeyHint::new("Esc", tr.t("payroll.masters.key.close")),
            ];
        }
        if self.tab == PayrollTab::Attendance
            && let Some(keys) = attendance_keys(&self.attendance, tr)
        {
            return keys;
        }
        if self.tab == PayrollTab::IncomeTax
            && let Some(keys) = tax_keys(&self.salary_tax, tr)
        {
            return keys;
        }
        match self.tab {
            PayrollTab::Masters => masters_keys(&self.masters, tr),
            PayrollTab::Attendance => vec![
                KeyHint::new("Alt+C", tr.t("payroll.masters.key.create")),
                KeyHint::new("Ctrl+Enter", tr.t("payroll.masters.key.alter")),
                KeyHint::new("Alt+D", tr.t("payroll.masters.key.delete")),
                KeyHint::new("1-7", tr.t("payroll.key.tabs")),
                KeyHint::new("Alt+F2", tr.t("payroll.key.period")),
                KeyHint::new("F4", tr.t("payroll.key.group")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::Process => vec![
                KeyHint::new("F4", tr.t("payroll.key.group")),
                KeyHint::new("Alt+L", tr.t("payroll.key.ledger")),
                KeyHint::new("Ctrl+A", tr.t("payroll.key.post")),
                KeyHint::new("1-7", tr.t("payroll.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::IncomeTax => vec![
                KeyHint::new("Q", tr.t("payroll.key.quarter")),
                KeyHint::new("Alt+C", tr.t("payroll.tax.key.pay")),
                KeyHint::new("Enter", tr.t("payroll.tax.key.challan")),
                KeyHint::new("Ctrl+E", tr.t("payroll.tax.key.statement")),
                KeyHint::new("F4", tr.t("payroll.key.employee")),
                KeyHint::new("1-7", tr.t("payroll.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::PaySlip => vec![
                KeyHint::new("1-7", tr.t("payroll.key.tabs")),
                KeyHint::new("Alt+F2", tr.t("payroll.key.period")),
                KeyHint::new("F4", tr.t("payroll.key.employee")),
                KeyHint::new("Ctrl+F4", tr.t("payroll.key.process")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            PayrollTab::PaySheet | PayrollTab::Statutory => vec![
                KeyHint::new("1-7", tr.t("payroll.key.tabs")),
                KeyHint::new("Alt+F2", tr.t("payroll.key.period")),
                KeyHint::new("F4", tr.t("payroll.key.group")),
                KeyHint::new("Ctrl+F4", tr.t("payroll.key.process")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        let s = self.selection.as_ref();
        let named = match self.tab {
            PayrollTab::PaySheet => self.employee_name(self.sheet_employee()),
            PayrollTab::PaySlip => self.employee_name(s.and_then(|s| s.employee)),
            PayrollTab::IncomeTax => {
                if self.salary_tax.pay_form().is_some() {
                    Some(self.tr.t("payroll.tax.pay_title"))
                } else if let Some(c) = self.salary_tax.challan_form() {
                    Some(
                        self.tr
                            .tf("payroll.tax.challan_title", &[("number", &c.label)]),
                    )
                } else if self.salary_tax.statement_form().is_some() {
                    Some(self.tr.t("payroll.f138.title_bare"))
                } else {
                    self.employee_name(s.and_then(|s| s.form16))
                }
            }
            PayrollTab::Process => {
                let first = match self.data().and_then(|d| d.draft.as_ref()) {
                    Some(Outcome::Value(d)) => d.record.workings.first().map(|w| w.employee),
                    Some(Outcome::Unsupported(_)) | None => None,
                };
                self.employee_name(first)
            }
            // The highlighted row of the attendance sheet and of the PF statement: their first.
            PayrollTab::Attendance => match self.attendance.form_title(&self.tr) {
                Some(heading) => Some(heading),
                None => self.employee_name(
                    self.data()
                        .and_then(|d| d.attendance.rows.first().map(|r| r.0)),
                ),
            },
            PayrollTab::Masters => match (self.masters.form_title(&self.tr), self.data()) {
                (Some(heading), _) => Some(heading),
                (None, Some(d)) => self.masters.cursor_name(&d.masters, &self.tr),
                (None, None) => None,
            },
            PayrollTab::Statutory => {
                let first = match self.data().map(|d| &d.pf) {
                    Some(Outcome::Value(rows)) => rows.first().map(|r| r.employee),
                    Some(Outcome::Unsupported(_)) | None => None,
                };
                self.employee_name(first)
            }
        };
        Some(named.unwrap_or_else(|| self.key_bar_name(&self.tr)))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        let worker = ctx.api.as_ref();
        let mut action = ScreenAction::Stay;
        let mut keys: Vec<Cmd> = Vec::new();
        // A pick list over a form has Esc for itself.
        let picking = self.masters.picking()
            || self.attendance.picking()
            || self.pick.is_some()
            || self.multi.as_ref().is_some_and(|m| m.pick.is_some());
        if !picking {
            let form = self.multi.is_some()
                || self.masters.is_editing()
                || self.attendance.is_editing()
                || self.salary_tax.is_editing()
                // The amounts typed for the voucher, until it is posted.
                || self.tab == PayrollTab::Process;
            self.leaving.guard(ui, form);
        }
        if let Some(mc) = self.multi.as_ref() {
            // The open Multi Create has the keyboard.
            keys = multi_create::read_keys(ui, mc.pick.is_some())
                .into_iter()
                .map(Cmd::Multi)
                .collect();
        } else if self.pick.is_some() {
            // The open F4 or Alt+F2 list has the keyboard.
            for p in screen_pick::read_keys(ui) {
                self.pick_key(p);
            }
        } else {
            self.read_multi_open(ui);
            keys = self.read_all_keys(ui);
        }
        for cmd in keys {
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
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        action
    }
}
