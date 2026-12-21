//! Security control: security levels and what each one permits (s23, gap report blocker 7).
//!
//! # Sources (read 2026-11-27)
//!
//! - Create company, "Use User Access Control" / "Control User Access to Company Data" with a
//!   "Username (Administrator)" and "Password": <https://help.tallysolutions.com/create-company/>.
//! - Two default security levels, Owner and Data Entry. "The owner has full access rights ...
//!   except for Tally Audit and Company Alteration which are reserved for the Administrator";
//!   "Data Entry has restricted access but the administrator can assign or restrict the access on
//!   need basis"; "Only active users are allowed to log in to the company"; "Alteration or
//!   Insertion of backdated vouchers can be done within the number of days mentioned from the
//!   Date of Last Entry of vouchers"; the cut-off date: the program "does not allow you to record
//!   a transaction prior to the date mentioned"; voucher type security per voucher type with
//!   Create, Alter, Print or Full Access:
//!   <https://help.tallysolutions.com/docs/te9rel66/Data_Management/security-tally.htm>.
//! - The security level screen: "Basic facilities of", "Disallow the following Facilities" and
//!   "Allow the following Facilities", the access types Full Access, Display, Display/Print,
//!   Create/Alter and Alter, "Days Allowed for Back Dated Vouchers" and "Cut-off Date for Back
//!   Dated Vouchers"; view only is "Disallow Full Access > Vouchers" with "Allow Display >
//!   Vouchers"; reports such as Day Book, Trial Balance and Profit & Loss A/c are restricted the
//!   same way: <https://help.tallysolutions.com/security-levels/>.
//! - "To block ... deleting vouchers or masters, disallow Full Access and allow only Create (or
//!   Create/Alter)", and the Tally.NET auditor "has the Owner's rights by default":
//!   <https://help.tallysolutions.com/data-security-faq/>.
//!
//! # Derived rules
//!
//! - A level answers for a facility and an action by its own lists first, the allow list before
//!   the disallow list (the documented view-only recipe disallows Full Access and allows Display on
//!   the same facility, and must leave Display allowed). A rule on one voucher type is read before
//!   a rule on all vouchers. When neither list of the level answers, the level of "Basic
//!   facilities of" answers. Owner allows everything.
//! - Deleting or cancelling a voucher, and deleting a master, needs Full Access (the FAQ blocks
//!   deletion by allowing Create or Create/Alter only).
//! - Exporting a report is printing it (both put the report outside the program).
//! - A voucher is back-dated when its date is before the date of the last entry, the latest
//!   voucher date in the books before the change. With "Days Allowed" set above zero, a back-dated
//!   date more than that many days before the last entry is refused; zero (the default) sets no
//!   day limit. A date before the cut-off date is always refused for that level.
//! - The administrator is not a level: user management and company changes are the
//!   administrator's only, and the administrator may do everything else.
//!
//! # Deliberate difference
//!
//! The predefined Auditor level is read-only (Display and Print on everything, no change). The
//! documented Tally.NET auditor has the Owner's rights; Ledgerly's auditor mode is read-only by
//! the owner's request (gap report blocker 6). Recorded in `design/PARITY-GAPS.md`.

use ledgerly_core::{Date, VoucherTypeId};
use serde::{Deserialize, Serialize};

/// The name of the predefined level with every right.
pub const OWNER: &str = "Owner";
/// The name of the predefined data entry level.
pub const DATA_ENTRY: &str = "Data Entry";
/// The name of the predefined read-only auditor level.
pub const AUDITOR: &str = "Auditor";

/// What a user is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Creating a voucher or master.
    Create,
    /// Altering one.
    Alter,
    /// Deleting or cancelling one.
    Delete,
    /// Showing a report.
    Display,
    /// Printing or exporting a report.
    Print,
}

/// A type of access, as the security level screen lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Access {
    /// Every action.
    FullAccess,
    /// Creating only.
    Create,
    /// Altering only.
    Alter,
    /// Creating and altering.
    CreateAlter,
    /// Showing only.
    Display,
    /// Printing only.
    Print,
    /// Showing and printing.
    DisplayPrint,
}

impl Access {
    /// Whether this access covers `action`.
    #[must_use]
    pub fn covers(self, action: Action) -> bool {
        match self {
            Self::FullAccess => true,
            Self::Create => matches!(action, Action::Create),
            Self::Alter => matches!(action, Action::Alter),
            Self::CreateAlter => matches!(action, Action::Create | Action::Alter),
            Self::Display => matches!(action, Action::Display),
            Self::Print => matches!(action, Action::Print),
            Self::DisplayPrint => matches!(action, Action::Display | Action::Print),
        }
    }

    /// The label the security level screen shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::FullAccess => "Full Access",
            Self::Create => "Create",
            Self::Alter => "Alter",
            Self::CreateAlter => "Create/Alter",
            Self::Display => "Display",
            Self::Print => "Print",
            Self::DisplayPrint => "Display/Print",
        }
    }
}

/// A report, as a facility of a security level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportFacility {
    /// Balance Sheet.
    BalanceSheet,
    /// Profit & Loss A/c.
    ProfitAndLoss,
    /// Trial Balance.
    TrialBalance,
    /// Day Book.
    DayBook,
    /// Ledger vouchers.
    Ledger,
    /// Group summary and group ledgers.
    GroupSummary,
    /// Voucher registers.
    Registers,
    /// Bills receivable and payable.
    Outstandings,
    /// Stock summary.
    StockSummary,
    /// The cost-centre reports (cost category summary, cost centre and ledger break-up).
    CostCentres,
    /// The edit log and the other audit reports.
    EditLog,
    /// GST returns and their exports.
    GstReports,
    /// Tax deducted and collected at source: what is outstanding, the payments and the returns
    /// ("select the required statutory report, such as TDS Reports, TCS Reports",
    /// <https://help.tallysolutions.com/security-levels/>, read 2026-12-21).
    TdsReports,
    /// Employees, their salaries, pay slips and the payroll statements ("such as Day Book, Trial
    /// Balance, Profit & Loss A/c, or Payroll Reports", the same page).
    Payroll,
    /// The analysis reports of round s26 (Ratio Analysis and those built after it), which show
    /// figures of the Balance Sheet and the Profit & Loss A/c.
    Analysis,
}

impl ReportFacility {
    /// The report's name on the security level screen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::BalanceSheet => "Balance Sheet",
            Self::ProfitAndLoss => "Profit & Loss A/c",
            Self::TrialBalance => "Trial Balance",
            Self::DayBook => "Day Book",
            Self::Ledger => "Ledger",
            Self::GroupSummary => "Group Summary",
            Self::Registers => "Registers",
            Self::Outstandings => "Outstandings",
            Self::StockSummary => "Stock Summary",
            Self::CostCentres => "Cost Centres",
            Self::EditLog => "Edit Log",
            Self::GstReports => "GST Reports",
            Self::TdsReports => "TDS and TCS Reports",
            Self::Payroll => "Payroll Reports",
            Self::Analysis => "Analysis Reports",
        }
    }
}

/// Something a security level allows or disallows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Facility {
    /// Every voucher type.
    Vouchers,
    /// One voucher type.
    VoucherType(VoucherTypeId),
    /// Vouchers dated before the date of the last entry.
    BackDatedVouchers,
    /// Groups, ledgers, voucher types, cost categories and cost centres.
    AccountsMasters,
    /// Units, stock groups, stock items, godowns and batches.
    InventoryMasters,
    /// Bank statements and reconciliation.
    Banking,
    /// GST return work: 2B imports, IMS actions, filing records, IRN and e-way bill records.
    GstReturns,
    /// Company settings other than security, and the period lock.
    CompanySettings,
    /// Every report.
    Reports,
    /// One report.
    Report(ReportFacility),
}

/// One line of a facility list: an access type on a facility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// The access type.
    pub access: Access,
    /// The facility.
    pub facility: Facility,
}

/// A security level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityLevel {
    /// Its name.
    pub name: String,
    /// "Basic facilities of": the level that answers what this one's lists do not. `None` for
    /// Owner only.
    pub base: Option<String>,
    /// "Disallow the following Facilities".
    pub disallow: Vec<Rule>,
    /// "Allow the following Facilities".
    pub allow: Vec<Rule>,
    /// "Days Allowed for Back Dated Vouchers"; zero sets no limit.
    pub back_dated_days: u32,
    /// "Cut-off Date for Back Dated Vouchers".
    pub cut_off: Option<Date>,
}

impl SecurityLevel {
    /// The predefined levels: Owner, Data Entry and Auditor.
    ///
    /// Data Entry starts with the Owner's facilities and no list of its own: the sources say only
    /// that its access is restricted by the administrator "on need basis", and give no default
    /// list (recorded in PARITY-GAPS). Auditor is Display/Print on every facility.
    #[must_use]
    pub fn predefined() -> Vec<Self> {
        let all_change = [
            Facility::Vouchers,
            Facility::AccountsMasters,
            Facility::InventoryMasters,
            Facility::Banking,
            Facility::GstReturns,
            Facility::CompanySettings,
            Facility::BackDatedVouchers,
        ];
        vec![
            Self {
                name: OWNER.to_owned(),
                base: None,
                disallow: Vec::new(),
                allow: Vec::new(),
                back_dated_days: 0,
                cut_off: None,
            },
            Self {
                name: DATA_ENTRY.to_owned(),
                base: Some(OWNER.to_owned()),
                disallow: Vec::new(),
                allow: Vec::new(),
                back_dated_days: 0,
                cut_off: None,
            },
            Self {
                name: AUDITOR.to_owned(),
                base: Some(OWNER.to_owned()),
                disallow: all_change
                    .iter()
                    .map(|f| Rule {
                        access: Access::FullAccess,
                        facility: *f,
                    })
                    .collect(),
                allow: all_change
                    .iter()
                    .chain(std::iter::once(&Facility::Reports))
                    .map(|f| Rule {
                        access: Access::DisplayPrint,
                        facility: *f,
                    })
                    .collect(),
                back_dated_days: 0,
                cut_off: None,
            },
        ]
    }

    /// Whether this is one of the predefined levels.
    #[must_use]
    pub fn is_predefined(name: &str) -> bool {
        [OWNER, DATA_ENTRY, AUDITOR].contains(&name)
    }
}

/// The facilities to read, most specific first: a voucher type before all vouchers, one report
/// before all reports.
fn chain(facility: Facility) -> Vec<Facility> {
    match facility {
        Facility::VoucherType(_) => vec![facility, Facility::Vouchers],
        Facility::Report(_) => vec![facility, Facility::Reports],
        Facility::Vouchers
        | Facility::BackDatedVouchers
        | Facility::AccountsMasters
        | Facility::InventoryMasters
        | Facility::Banking
        | Facility::GstReturns
        | Facility::CompanySettings
        | Facility::Reports => vec![facility],
    }
}

/// The answer of `level`'s own lists, or `None` when they say nothing.
fn own_answer(level: &SecurityLevel, facility: Facility, action: Action) -> Option<bool> {
    for f in chain(facility) {
        let hits = |rules: &[Rule]| {
            rules
                .iter()
                .any(|r| r.facility == f && r.access.covers(action))
        };
        if hits(&level.allow) {
            return Some(true);
        }
        if hits(&level.disallow) {
            return Some(false);
        }
    }
    None
}

/// Whether `level` permits `action` on `facility`, following "Basic facilities of" through
/// `levels`. A base that is missing, or a loop of bases, permits nothing.
#[must_use]
pub fn permits(
    levels: &[SecurityLevel],
    level: &SecurityLevel,
    facility: Facility,
    action: Action,
) -> bool {
    let mut current = level;
    for _ in 0..=levels.len() {
        if let Some(answer) = own_answer(current, facility, action) {
            return answer;
        }
        match &current.base {
            None => return current.name == OWNER,
            Some(base) => match levels.iter().find(|l| &l.name == base) {
                Some(next) => current = next,
                None => return false,
            },
        }
    }
    false
}

/// Why a back-dated voucher date is refused for a level, or `None` when it is not.
/// `last_entry` is the latest voucher date in the books before the change.
#[must_use]
pub fn back_dated_refusal(
    level: &SecurityLevel,
    date: Date,
    last_entry: Option<Date>,
) -> Option<String> {
    if let Some(cut_off) = level.cut_off
        && date < cut_off
    {
        return Some(format!(
            "the {} level may not enter or alter a voucher dated before its cut-off date {cut_off}",
            level.name
        ));
    }
    let last = last_entry?;
    if date >= last || level.back_dated_days == 0 {
        return None;
    }
    let days = (last - date).whole_days();
    if days > i64::from(level.back_dated_days) {
        return Some(format!(
            "the {} level may enter or alter back-dated vouchers up to {} day(s) before the last entry ({last}); {date} is {days} day(s) before it",
            level.name, level.back_dated_days
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(name: &str, disallow: Vec<Rule>, allow: Vec<Rule>) -> SecurityLevel {
        SecurityLevel {
            name: name.to_owned(),
            base: Some(OWNER.to_owned()),
            disallow,
            allow,
            back_dated_days: 0,
            cut_off: None,
        }
    }

    fn rule(access: Access, facility: Facility) -> Rule {
        Rule { access, facility }
    }

    /// provenance: derived, security-levels page: view only is Disallow Full Access > Vouchers
    /// with Allow Display > Vouchers.
    #[test]
    fn the_documented_view_only_recipe_allows_display_and_nothing_else() {
        let mut levels = SecurityLevel::predefined();
        let view = level(
            "View",
            vec![rule(Access::FullAccess, Facility::Vouchers)],
            vec![rule(Access::Display, Facility::Vouchers)],
        );
        levels.push(view.clone());
        let sales = Facility::VoucherType(VoucherTypeId(9));
        assert!(permits(&levels, &view, sales, Action::Display));
        assert!(!permits(&levels, &view, sales, Action::Create));
        assert!(!permits(&levels, &view, sales, Action::Alter));
        assert!(!permits(&levels, &view, sales, Action::Delete));
    }

    /// provenance: derived, data-security FAQ: disallow Full Access and allow only Create/Alter
    /// blocks deleting.
    #[test]
    fn create_alter_without_full_access_blocks_deleting() {
        let levels = SecurityLevel::predefined();
        let clerk = level(
            "Clerk",
            vec![rule(Access::FullAccess, Facility::Vouchers)],
            vec![rule(Access::CreateAlter, Facility::Vouchers)],
        );
        assert!(permits(&levels, &clerk, Facility::Vouchers, Action::Create));
        assert!(permits(&levels, &clerk, Facility::Vouchers, Action::Alter));
        assert!(!permits(
            &levels,
            &clerk,
            Facility::Vouchers,
            Action::Delete
        ));
    }

    /// provenance: derived, voucher type security (ERP 9 security page): a user may create Sales
    /// and Receipt only.
    #[test]
    fn a_rule_on_one_voucher_type_wins_over_all_vouchers() {
        let levels = SecurityLevel::predefined();
        let sales = VoucherTypeId(3);
        let arun = level(
            "Sales desk",
            vec![rule(Access::FullAccess, Facility::Vouchers)],
            vec![rule(Access::CreateAlter, Facility::VoucherType(sales))],
        );
        assert!(permits(
            &levels,
            &arun,
            Facility::VoucherType(sales),
            Action::Create
        ));
        assert!(!permits(
            &levels,
            &arun,
            Facility::VoucherType(VoucherTypeId(4)),
            Action::Create
        ));
    }

    #[test]
    fn a_report_rule_restricts_that_report_only() {
        let levels = SecurityLevel::predefined();
        let no_pl = level(
            "No P&L",
            vec![rule(
                Access::FullAccess,
                Facility::Report(ReportFacility::ProfitAndLoss),
            )],
            vec![],
        );
        let pl = Facility::Report(ReportFacility::ProfitAndLoss);
        let tb = Facility::Report(ReportFacility::TrialBalance);
        assert!(!permits(&levels, &no_pl, pl, Action::Display));
        assert!(permits(&levels, &no_pl, tb, Action::Display));
    }

    #[test]
    fn the_auditor_reads_and_prints_but_changes_nothing() {
        let levels = SecurityLevel::predefined();
        let auditor = levels.iter().find(|l| l.name == AUDITOR).unwrap();
        for f in [
            Facility::Vouchers,
            Facility::VoucherType(VoucherTypeId(1)),
            Facility::AccountsMasters,
            Facility::InventoryMasters,
            Facility::Banking,
            Facility::GstReturns,
            Facility::CompanySettings,
        ] {
            for a in [Action::Create, Action::Alter, Action::Delete] {
                assert!(!permits(&levels, auditor, f, a), "{f:?} {a:?}");
            }
        }
        let bs = Facility::Report(ReportFacility::BalanceSheet);
        assert!(permits(&levels, auditor, bs, Action::Display));
        assert!(permits(&levels, auditor, bs, Action::Print));
    }

    #[test]
    fn owner_and_data_entry_start_with_every_right() {
        let levels = SecurityLevel::predefined();
        for l in &levels[..2] {
            assert!(permits(&levels, l, Facility::Vouchers, Action::Delete));
        }
    }

    #[test]
    fn a_missing_base_or_a_loop_permits_nothing() {
        let mut a = level("A", vec![], vec![]);
        a.base = Some("B".to_owned());
        let mut b = level("B", vec![], vec![]);
        b.base = Some("A".to_owned());
        let levels = vec![a.clone(), b];
        assert!(!permits(&levels, &a, Facility::Vouchers, Action::Create));
        let mut lost = level("Lost", vec![], vec![]);
        lost.base = Some("Nobody".to_owned());
        assert!(!permits(&[], &lost, Facility::Vouchers, Action::Create));
    }

    /// provenance: derived, ERP 9 security page: back-dated vouchers within N days of the date
    /// of the last entry; a cut-off date refuses anything earlier.
    #[test]
    fn back_dated_days_and_cut_off() {
        let d = |y, m, day| {
            Date::from_calendar_date(y, time::Month::try_from(m).unwrap(), day).unwrap()
        };
        let mut l = level("Desk", vec![], vec![]);
        l.back_dated_days = 3;
        let last = Some(d(2026, 6, 10));
        // 10 June - 7 June = 3 days: allowed. 10 June - 6 June = 4 days: refused.
        assert_eq!(back_dated_refusal(&l, d(2026, 6, 7), last), None);
        assert!(back_dated_refusal(&l, d(2026, 6, 6), last).is_some());
        assert_eq!(back_dated_refusal(&l, d(2026, 6, 11), last), None);
        l.back_dated_days = 0;
        assert_eq!(back_dated_refusal(&l, d(2026, 1, 1), last), None);
        l.cut_off = Some(d(2026, 3, 31));
        assert!(back_dated_refusal(&l, d(2026, 3, 30), last).is_some());
        assert_eq!(back_dated_refusal(&l, d(2026, 3, 31), last), None);
    }
}
