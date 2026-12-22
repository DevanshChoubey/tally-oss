//! Reports of a group company (round s108): the Trial Balance, the Balance Sheet and the Profit &
//! Loss A/c of a group, from the reports of its member companies.
//!
//! Sources, read 2026-12-21:
//! - the group company page (<https://help.tallysolutions.com/tally-prime/tally-company/group-company-tally/>):
//!   a group company is "a single entity" whose reports consolidate its members "without affecting
//!   their individual transactions"; the Balance Sheet, the Profit & Loss A/c and the Trial
//!   Balance are the reports it names; "Alt+N (Auto Column)" then "Member Companies" compares the
//!   members; members should have "uniform ledger accounts and masters"; the page is silent on
//!   ledgers of one name in two members, on balances between members and on financial years;
//! - the Balance Sheet page (<https://help.tallysolutions.com/balance-sheet-tally/>): "You can also
//!   compare the Balance Sheet of your Group company along with its member companies";
//! - the older product's page (<https://help.tallysolutions.com/docs/te9rel53/Maintaining_Company_Data/Maintaining_Group_Company/Creating_and_Altering_Group_Company.htm>):
//!   the group gives summary (report) consolidation, not voucher consolidation.
//!
//! Ours, because the pages are silent:
//! - the group's report is the sum of the member companies' own reports for the same dates: this
//!   module is given each member's report and adds the cells of the rows that stand in the same
//!   place. It values nothing and reads no books;
//! - a row stands in the same place in two members when it has the same kind and the same names
//!   from the top row down to it. A ledger of one name under different groups in two members is
//!   two rows, never one; a row only one member has shows that member's figure alone;
//! - two rows with one place in one member, a row with no row above it to belong to, a column
//!   layout that differs between members, or a cell that cannot be added refuse the report and
//!   name the member;
//! - the Trial Balance is added side by side: a row's debit is the sum of the members' debits and
//!   its credit the sum of their credits, and so are the totals, so nothing is set off. A group
//!   with ledgers on both sides keeps both totals, as in a member's own report, and a ledger that
//!   is a debit in one member and a credit in another shows both (netting it would remove a
//!   balance between the members, which [`BETWEEN_NOTE`] says is not done);
//! - a Balance Sheet row that takes its side from its sign (the Profit & Loss A/c and difference
//!   rows) takes it from the sum; a row that stands on a side because of its group stays on that
//!   side;
//! - the Profit & Loss A/c words its balancing rows by sign ("Gross profit c/o" or "Gross loss
//!   c/o"); the group's rows are worded by the sum, and in the columns of the members the row
//!   reads each wording once. Its two totals are not the sum of the members' totals when one
//!   member makes a profit and another a loss, so they are worked from the members' totals and
//!   profits (see [`consolidate`]);
//! - balances between the members are not removed (no page describes it): [`BETWEEN_NOTE`] says so
//!   on the report;
//! - a member's figure that is provisional makes the sum provisional, with every reason.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{MoneyError, Outcome, Paise, SignedAmount, Unsupported};

use crate::{
    Cell, ColumnHeader, Report, ReportError, ReportKind, ReportParams, ReportRow, RowKind,
};

/// The note every group report carries: balances between the members are not removed.
pub const BETWEEN_NOTE: &str = "Balances between the member companies are not removed; what one member owes another shows in both.";

/// The heading of the group's column among the members' columns.
pub const TOTAL_LABEL: &str = "Total";

/// One member company's own report, as its own books show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberReport {
    /// The member company's name.
    pub name: String,
    /// Its report for the dates asked.
    pub report: Report,
}

/// How the group's report is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberLayout {
    /// The group alone: the columns of one member's report, holding the sums.
    Total,
    /// Auto Column, Member Companies: the columns of each member, then the group's.
    ByMember,
}

/// Why the members' reports cannot be added up. Each names the member, so a screen can say it in
/// any language; [`MemberRefusal::to_unsupported`] has the English words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberRefusal {
    /// The member's report has other columns than the first member's.
    OtherColumns {
        /// The member.
        member: String,
    },
    /// A row of the member's report has no row above it to belong to.
    NoRowAbove {
        /// The member.
        member: String,
        /// The row's label.
        row: String,
    },
    /// Two rows of the member's report stand in one place.
    TwoRows {
        /// The member.
        member: String,
        /// The label the rows share.
        row: String,
    },
    /// A row of the member's report holds a figure that cannot be added to the others.
    NotAddable {
        /// The member.
        member: String,
        /// The row's label.
        row: String,
    },
    /// The member's report holds a cell that cannot be worked out.
    CannotWorkOut {
        /// The member.
        member: String,
        /// What the cell could not give.
        what: String,
        /// Why not, in the words of the report that gave it.
        reason: String,
    },
    /// The member's report has no row of this name where one is needed.
    NoRow {
        /// The member.
        member: String,
        /// The row's label.
        row: String,
    },
    /// The member's row of this name has no figure.
    NoFigure {
        /// The member.
        member: String,
        /// The row's label.
        row: String,
    },
}

impl MemberRefusal {
    /// The member the refusal names.
    #[must_use]
    pub fn member(&self) -> &str {
        match self {
            MemberRefusal::OtherColumns { member }
            | MemberRefusal::NoRowAbove { member, .. }
            | MemberRefusal::TwoRows { member, .. }
            | MemberRefusal::NotAddable { member, .. }
            | MemberRefusal::CannotWorkOut { member, .. }
            | MemberRefusal::NoRow { member, .. }
            | MemberRefusal::NoFigure { member, .. } => member,
        }
    }

    /// The refusal in English: what could not be had and why.
    #[must_use]
    pub fn to_unsupported(&self) -> Unsupported {
        let member = self.member();
        match self {
            MemberRefusal::OtherColumns { .. } => Unsupported {
                what: member.to_owned(),
                reason: format!(
                    "the report of {member} has other columns than the first member's, so the figures cannot be added"
                ),
            },
            MemberRefusal::NoRowAbove { row, .. } => Unsupported {
                what: member.to_owned(),
                reason: format!(
                    "the report of {member} has the row {row} with no row above it to belong to, so its figure cannot be matched"
                ),
            },
            MemberRefusal::TwoRows { row, .. } => Unsupported {
                what: member.to_owned(),
                reason: format!(
                    "the report of {member} has two rows named {row} in one place, so the figures cannot be matched; give them different names"
                ),
            },
            MemberRefusal::NotAddable { row, .. } => Unsupported {
                what: member.to_owned(),
                reason: format!(
                    "the row {row} of {member} holds a figure that cannot be added to the others"
                ),
            },
            MemberRefusal::CannotWorkOut { what, reason, .. } => Unsupported {
                what: format!("{what} ({member})"),
                reason: format!(
                    "the report of {member} cannot be worked out, so the group's cannot: {reason}"
                ),
            },
            MemberRefusal::NoRow { row, .. } => Unsupported {
                what: member.to_owned(),
                reason: format!("the report of {member} has no {row} row"),
            },
            MemberRefusal::NoFigure { row, .. } => Unsupported {
                what: member.to_owned(),
                reason: format!("the {row} row of {member} has no figure"),
            },
        }
    }
}

/// Why the sum stopped: the report is refused, or something is wrong with the call.
enum Stop {
    Refused(MemberRefusal),
    Failed(ReportError),
}

impl From<ReportError> for Stop {
    fn from(error: ReportError) -> Self {
        Stop::Failed(error)
    }
}

impl From<MoneyError> for Stop {
    fn from(error: MoneyError) -> Self {
        Stop::Failed(ReportError::Money(error))
    }
}

fn invalid(field: &str, reason: impl Into<String>) -> Stop {
    Stop::Failed(ReportError::Invalid {
        field: field.to_owned(),
        reason: reason.into(),
    })
}

/// The three reports a group has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    TrialBalance,
    BalanceSheet,
    ProfitAndLoss,
}

impl Shape {
    /// The number of columns the report has.
    fn width(self) -> usize {
        match self {
            Shape::TrialBalance | Shape::BalanceSheet => 2,
            Shape::ProfitAndLoss => 1,
        }
    }
}

fn shape_of(kind: &ReportKind) -> Option<Shape> {
    if matches!(kind, ReportKind::TrialBalance) {
        Some(Shape::TrialBalance)
    } else if matches!(kind, ReportKind::BalanceSheet) {
        Some(Shape::BalanceSheet)
    } else if matches!(kind, ReportKind::ProfitAndLoss) {
        Some(Shape::ProfitAndLoss)
    } else {
        None
    }
}

/// The report of the group, from the reports of its members, all run for `params` (which must be
/// the Trial Balance, the Balance Sheet or the Profit & Loss A/c).
///
/// Each row is the sum of the members' rows in the same place (see the module notes). The totals
/// are the sums of the members' totals; in the Balance Sheet, less what a row standing on
/// different sides in two members sets off, which comes off both sides alike. The Profit & Loss A/c's "Trading total" and "Profit and
/// loss total" are each side's sum once the balancing figure is on it, so with one member in
/// profit and another in loss they are worked from the members' own totals and profits: the sum
/// of the members' sides, plus the balancing figure of the group's profit or loss, less the
/// balancing figure each member carried.
///
/// With [`MemberLayout::ByMember`] every member's cells are set as its own report has them, each
/// under the member's name, then the group's. A row a member does not have is blank in its
/// columns.
///
/// `Outcome::Unsupported` names the member and why when the reports cannot be added.
///
/// # Errors
/// [`ReportError::Invalid`] for fewer than two members, a member named twice, or a report that is
/// not one of the three; [`ReportError::Money`] on overflow.
pub fn consolidate(
    params: &ReportParams,
    members: &[MemberReport],
    layout: MemberLayout,
) -> Result<Outcome<Report>, ReportError> {
    Ok(match consolidate_typed(params, members, layout)? {
        Merged::Report(report) => Outcome::Value(*report),
        Merged::Refused(refused) => Outcome::Unsupported(refused.to_unsupported()),
    })
}

/// What [`consolidate_typed`] gives: the group's report, or the refusal naming the member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    /// The group's report.
    Report(Box<Report>),
    /// The reports cannot be added up; the member is named.
    Refused(MemberRefusal),
}

/// The same as [`consolidate`], with the refusal as a [`MemberRefusal`] that a screen can word in
/// any language, instead of English text.
///
/// # Errors
/// The errors of [`consolidate`].
pub fn consolidate_typed(
    params: &ReportParams,
    members: &[MemberReport],
    layout: MemberLayout,
) -> Result<Merged, ReportError> {
    match build(params, members, layout) {
        Ok(report) => Ok(Merged::Report(Box::new(report))),
        Err(Stop::Refused(refused)) => Ok(Merged::Refused(refused)),
        Err(Stop::Failed(error)) => Err(error),
    }
}

/// A member's row, with where it stands.
struct Placed<'a> {
    key: String,
    row: &'a ReportRow,
    canon: String,
}

/// What the merged report knows of one place.
struct Spot {
    depth: u8,
    kind: RowKind,
    canon: String,
    labels: Vec<String>,
}

fn kind_code(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Group => "group",
        RowKind::Ledger => "ledger",
        RowKind::Voucher => "voucher",
        RowKind::Item => "item",
        RowKind::Bill => "bill",
        RowKind::Difference => "difference",
        RowKind::Subtotal => "subtotal",
        RowKind::Text => "text",
    }
}

fn key_of(kind: RowKind, path: &[String]) -> String {
    format!("{}\u{1f}{}", kind_code(kind), path.join("\u{1e}"))
}

/// The name of a row for matching: the Profit & Loss A/c's balancing rows are worded by sign, so
/// both wordings are one place.
fn canonical(shape: Shape, row: &ReportRow) -> String {
    if shape != Shape::ProfitAndLoss || row.kind != RowKind::Item || row.depth != 0 {
        return row.label.clone();
    }
    match row.label.as_str() {
        "Gross profit c/o" | "Gross loss c/o" => "Gross result c/o".to_owned(),
        "Gross profit b/f" | "Gross loss b/f" => "Gross result b/f".to_owned(),
        "Net profit c/o" | "Net loss c/o" => "Net result c/o".to_owned(),
        other => other.to_owned(),
    }
}

/// The wording of a balancing row by the sign of the group's gross and net profit.
fn wording(canon: &str, gross: Paise, net: Paise) -> Option<&'static str> {
    match canon {
        "Gross result c/o" if gross.is_negative() => Some("Gross loss c/o"),
        "Gross result c/o" => Some("Gross profit c/o"),
        "Gross result b/f" if gross.is_negative() => Some("Gross loss b/f"),
        "Gross result b/f" => Some("Gross profit b/f"),
        "Net result c/o" if net.is_negative() => Some("Net loss c/o"),
        "Net result c/o" => Some("Net profit c/o"),
        _ => None,
    }
}

fn positive(value: Paise) -> Paise {
    if value.is_negative() {
        Paise::ZERO
    } else {
        value
    }
}

fn build(
    params: &ReportParams,
    members: &[MemberReport],
    layout: MemberLayout,
) -> Result<Report, Stop> {
    let shape = shape_of(&params.kind).ok_or_else(|| {
        invalid(
            "kind",
            "only the Trial Balance, the Balance Sheet and the Profit & Loss A/c have a group report",
        )
    })?;
    let Some(first) = members.first() else {
        return Err(invalid("members", "a group report needs member companies"));
    };
    if members.len() < 2 {
        return Err(invalid(
            "members",
            "a group needs at least two member companies",
        ));
    }
    check_members(shape, members)?;
    let listed = members
        .iter()
        .map(|m| place_rows(shape, m))
        .collect::<Result<Vec<_>, Stop>>()?;
    let (order, spots) = merge_order(&listed);
    let maps: Vec<BTreeMap<&str, &ReportRow>> = listed
        .iter()
        .map(|rows| rows.iter().map(|p| (p.key.as_str(), p.row)).collect())
        .collect();
    let mut sums = sum_rows(shape, members, &maps, (&order, &spots))?;
    let gross_net = if shape == Shape::ProfitAndLoss {
        fix_pnl(members, &maps, &order, &mut sums.cells)?
    } else {
        (Paise::ZERO, Paise::ZERO)
    };
    let rows = layout_rows(
        shape,
        &maps,
        (&order, &spots),
        &sums.cells,
        gross_net,
        layout,
    );
    let group_totals = sum_totals(shape, members, &sums.shift)?;
    let (columns, totals) = match layout {
        MemberLayout::Total => (first.report.columns.clone(), group_totals),
        MemberLayout::ByMember => {
            let mut all: Vec<Cell> = members
                .iter()
                .flat_map(|m| m.report.totals.iter().cloned())
                .collect();
            all.extend(group_totals);
            (by_member_columns(&first.report.columns, members), all)
        }
    };
    Ok(Report {
        title: first.report.title.clone(),
        params: params.clone(),
        columns,
        rows,
        totals,
        notes: notes_of(members),
    })
}

/// The sums of the members' cells of each place, and how far they moved the totals.
struct Sums {
    /// The cells of each place, in the order of the places.
    cells: Vec<Vec<Cell>>,
    /// For each column, what the sum of the members' totals is to be moved by: a Balance Sheet row
    /// that takes its side from its sign is on the side each member gives it in that member's
    /// total, and on the side its sum says in the group's. Nil for the other reports.
    shift: Vec<Paise>,
}

/// The sum of the members' cells of each place, in the order of `placing`.
fn sum_rows(
    shape: Shape,
    members: &[MemberReport],
    maps: &[BTreeMap<&str, &ReportRow>],
    placing: (&[String], &BTreeMap<String, Spot>),
) -> Result<Sums, Stop> {
    let (order, spots) = placing;
    let mut sums = Sums {
        cells: Vec::with_capacity(order.len()),
        shift: vec![Paise::ZERO; shape.width()],
    };
    for key in order {
        let spot = spots
            .get(key)
            .ok_or_else(|| invalid("rows", "a row has no place"))?;
        let profit = is_profit_row(shape, spot);
        let mut cells = Vec::new();
        for (member, map) in members.iter().zip(maps) {
            if let Some(row) = map.get(key.as_str()) {
                cells.push((member.name.as_str(), row.cells.as_slice()));
            }
        }
        let merged = sum_row(shape, profit, &spot.canon, &cells)?;
        if spot.depth == 0 && shape == Shape::BalanceSheet {
            let moved = row_shift(&cells, &merged, shape.width())?;
            for (slot, delta) in sums.shift.iter_mut().zip(moved) {
                *slot = slot.checked_add(delta)?;
            }
        }
        sums.cells.push(merged);
    }
    Ok(sums)
}

/// How much more each column of a row holds once summed than the members' cells in it do.
fn row_shift(cells: &[(&str, &[Cell])], merged: &[Cell], width: usize) -> Result<Vec<Paise>, Stop> {
    let mut out = Vec::with_capacity(width);
    for column in 0..width {
        let mut own = Paise::ZERO;
        for (_, row) in cells {
            if let Some(cell) = row.get(column) {
                own = own.checked_add(signed_of(cell)?)?;
            }
        }
        let summed = match merged.get(column) {
            Some(cell) => signed_of(cell)?,
            None => Paise::ZERO,
        };
        out.push(summed.checked_sub(own)?);
    }
    Ok(out)
}

/// A cell's debit-positive amount, nil for a cell with none.
fn signed_of(cell: &Cell) -> Result<Paise, Stop> {
    Ok(match cell {
        Cell::Amount(amount) | Cell::Provisional { amount, .. } => amount.to_signed()?,
        Cell::Signed(_)
        | Cell::Qty(_)
        | Cell::Text(_)
        | Cell::Date(_)
        | Cell::Empty
        | Cell::Unsupported(_) => Paise::ZERO,
    })
}

/// Every member has the same title, columns and cell counts, one the report should have.
fn check_members(shape: Shape, members: &[MemberReport]) -> Result<(), Stop> {
    let Some(first) = members.first() else {
        return Ok(());
    };
    let mut names = BTreeSet::new();
    for member in members {
        if !names.insert(member.name.as_str()) {
            return Err(invalid(
                "members",
                format!("{} is a member twice", member.name),
            ));
        }
        let report = &member.report;
        let same = report.title == first.report.title
            && report.columns.len() == shape.width()
            && report
                .columns
                .iter()
                .zip(&first.report.columns)
                .all(|(a, b)| a.label == b.label)
            && report.totals.len() == shape.width()
            && report.rows.iter().all(|r| r.cells.len() == shape.width());
        if !same {
            return Err(Stop::Refused(MemberRefusal::OtherColumns {
                member: member.name.clone(),
            }));
        }
    }
    Ok(())
}

/// The rows of a member with the place of each: its kind and the names from the top row down.
fn place_rows(shape: Shape, member: &MemberReport) -> Result<Vec<Placed<'_>>, Stop> {
    let mut stack: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(member.report.rows.len());
    let mut seen = BTreeSet::new();
    for row in &member.report.rows {
        if usize::from(row.depth) > stack.len() {
            return Err(Stop::Refused(MemberRefusal::NoRowAbove {
                member: member.name.clone(),
                row: row.label.clone(),
            }));
        }
        stack.truncate(usize::from(row.depth));
        let canon = canonical(shape, row);
        stack.push(canon.clone());
        let key = key_of(row.kind, &stack);
        if !seen.insert(key.clone()) {
            return Err(Stop::Refused(MemberRefusal::TwoRows {
                member: member.name.clone(),
                row: row.label.clone(),
            }));
        }
        out.push(Placed { key, row, canon });
    }
    Ok(out)
}

/// The places of every member's rows in one order: each member's rows keep their order, and a
/// row new to the list goes after the row before it in its member's report, past the rows that
/// stand under that row's place and are deeper than the new one, so no row is put between a group
/// and its own rows.
fn merge_order(listed: &[Vec<Placed<'_>>]) -> (Vec<String>, BTreeMap<String, Spot>) {
    let mut order: Vec<String> = Vec::new();
    let mut spots: BTreeMap<String, Spot> = BTreeMap::new();
    for rows in listed {
        let mut anchor: Option<usize> = None;
        for entry in rows {
            if let Some(at) = order.iter().position(|k| *k == entry.key) {
                anchor = Some(at);
            } else {
                let mut at = anchor.map_or(0, |a| a.saturating_add(1));
                while order
                    .get(at)
                    .and_then(|key| spots.get(key))
                    .is_some_and(|spot| spot.depth > entry.row.depth)
                {
                    at = at.saturating_add(1);
                }
                order.insert(at, entry.key.clone());
                anchor = Some(at);
            }
            let spot = spots.entry(entry.key.clone()).or_insert_with(|| Spot {
                depth: entry.row.depth,
                kind: entry.row.kind,
                canon: entry.canon.clone(),
                labels: Vec::new(),
            });
            if !spot.labels.contains(&entry.row.label) {
                spot.labels.push(entry.row.label.clone());
            }
        }
    }
    (order, spots)
}

/// The Profit & Loss A/c's profit rows, whose cells are profits and not debit or credit amounts.
fn is_profit_row(shape: Shape, spot: &Spot) -> bool {
    shape == Shape::ProfitAndLoss
        && spot.depth == 0
        && spot.kind == RowKind::Subtotal
        && (spot.canon == GROSS_PROFIT || spot.canon == NET_PROFIT)
}

const GROSS_PROFIT: &str = "Gross profit";
const NET_PROFIT: &str = "Net profit";
const TRADING_TOTAL: &str = "Trading total";
const ACCOUNT_TOTAL: &str = "Profit and loss total";

/// The running sum of the cells of one place.
struct Sum {
    value: Paise,
    reasons: Vec<String>,
    amount: bool,
    signed: bool,
    provisional: bool,
    columns: BTreeSet<usize>,
}

impl Sum {
    fn new() -> Self {
        Sum {
            value: Paise::ZERO,
            reasons: Vec::new(),
            amount: false,
            signed: false,
            provisional: false,
            columns: BTreeSet::new(),
        }
    }

    /// Adds one cell of `member`'s row named `label`. A profit row's provisional cell holds the
    /// profit as a credit balance, so it is turned back into a profit.
    fn add(
        &mut self,
        cell: &Cell,
        column: usize,
        profit: bool,
        site: (&str, &str),
    ) -> Result<(), Stop> {
        let (member, label) = site;
        match cell {
            Cell::Empty => return Ok(()),
            Cell::Amount(amount) => {
                self.value = self.value.checked_add(amount.to_signed()?)?;
                self.amount = true;
            }
            Cell::Signed(figure) => {
                self.value = self.value.checked_add(*figure)?;
                self.signed = true;
            }
            Cell::Provisional { amount, reason } => {
                let figure = amount.to_signed()?;
                let figure = if profit {
                    figure.checked_neg()?
                } else {
                    figure
                };
                self.value = self.value.checked_add(figure)?;
                self.provisional = true;
                if !self.reasons.contains(reason) {
                    self.reasons.push(reason.clone());
                }
            }
            Cell::Qty(_) | Cell::Text(_) | Cell::Date(_) => {
                return Err(Stop::Refused(MemberRefusal::NotAddable {
                    member: member.to_owned(),
                    row: label.to_owned(),
                }));
            }
            Cell::Unsupported(refused) => {
                return Err(Stop::Refused(MemberRefusal::CannotWorkOut {
                    member: member.to_owned(),
                    what: refused.what.clone(),
                    reason: refused.reason.clone(),
                }));
            }
        }
        self.columns.insert(column);
        Ok(())
    }

    fn any(&self) -> bool {
        self.amount || self.signed || self.provisional
    }

    fn amount_cell(&self, value: Paise) -> Result<Cell, Stop> {
        Ok(self.tagged(SignedAmount::from_signed(value)?))
    }

    /// `amount` as a cell, provisional when a figure in the sum is.
    fn tagged(&self, amount: SignedAmount) -> Cell {
        if self.provisional {
            Cell::Provisional {
                amount,
                reason: self.reasons.join("; "),
            }
        } else {
            Cell::Amount(amount)
        }
    }

    /// The sum as the one cell of a one-column report.
    fn one(&self, profit: bool, label: &str) -> Result<Cell, Stop> {
        if !self.any() {
            return Ok(Cell::Empty);
        }
        if profit {
            if self.amount {
                return Err(mixed(label));
            }
            if self.provisional {
                let amount = SignedAmount::from_signed(self.value.checked_neg()?)?;
                return Ok(Cell::Provisional {
                    amount,
                    reason: self.reasons.join("; "),
                });
            }
            return Ok(Cell::Signed(self.value));
        }
        if self.signed {
            return Err(mixed(label));
        }
        self.amount_cell(self.value)
    }

    /// The sum as the two cells of a Balance Sheet row: on the side the members have it, or by its
    /// sign when they have it on different sides.
    fn sheet_cells(&self, label: &str) -> Result<Vec<Cell>, Stop> {
        if self.signed {
            return Err(mixed(label));
        }
        if !self.any() {
            return Ok(vec![Cell::Empty, Cell::Empty]);
        }
        let kept = if self.columns.len() == 1 {
            self.columns.iter().next().copied()
        } else {
            None
        };
        let column = if let Some(column) = kept {
            column
        } else if self.value.is_zero() && !self.provisional {
            return Ok(vec![Cell::Empty, Cell::Empty]);
        } else {
            // Liabilities are the first column, assets the second. A nil that is provisional is
            // shown, so its mark is not lost; it goes where the sheet puts a nil, with the assets.
            usize::from(!self.value.is_negative())
        };
        let cell = self.amount_cell(self.value)?;
        Ok(if column == 0 {
            vec![cell, Cell::Empty]
        } else {
            vec![Cell::Empty, cell]
        })
    }
}

fn mixed(label: &str) -> Stop {
    invalid(
        "rows",
        format!("the row {label} has cells of different kinds in the members' reports"),
    )
}

/// The cells of one place, summed over the members that have it.
fn sum_row(
    shape: Shape,
    profit: bool,
    label: &str,
    cells: &[(&str, &[Cell])],
) -> Result<Vec<Cell>, Stop> {
    if shape.width() == 1 {
        let mut sum = Sum::new();
        for (member, row) in cells {
            for cell in *row {
                sum.add(cell, 0, profit, (*member, label))?;
            }
        }
        return Ok(vec![sum.one(profit, label)?]);
    }
    if shape == Shape::TrialBalance {
        return trial_cells(label, cells);
    }
    let mut sum = Sum::new();
    for (member, row) in cells {
        for (column, cell) in row.iter().enumerate() {
            sum.add(cell, column, false, (*member, label))?;
        }
    }
    sum.sheet_cells(label)
}

/// The debit and the credit cell of a Trial Balance row: each the sum of the members' cells in that
/// column, blank when no member has one.
fn trial_cells(label: &str, cells: &[(&str, &[Cell])]) -> Result<Vec<Cell>, Stop> {
    let mut out = Vec::with_capacity(Shape::TrialBalance.width());
    for column in 0..Shape::TrialBalance.width() {
        let mut sum = Sum::new();
        for (member, row) in cells {
            if let Some(cell) = row.get(column) {
                sum.add(cell, column, false, (*member, label))?;
            }
        }
        if sum.signed {
            return Err(mixed(label));
        }
        out.push(if sum.any() {
            trial_side(&sum, column)?
        } else {
            Cell::Empty
        });
    }
    Ok(out)
}

/// The members' totals summed column by column, each corrected by `shift` (see [`Sums`]).
fn sum_totals(shape: Shape, members: &[MemberReport], shift: &[Paise]) -> Result<Vec<Cell>, Stop> {
    let mut out = Vec::with_capacity(shape.width());
    for column in 0..shape.width() {
        let mut sum = Sum::new();
        for member in members {
            if let Some(cell) = member.report.totals.get(column) {
                sum.add(
                    cell,
                    column,
                    shape == Shape::ProfitAndLoss,
                    (member.name.as_str(), "total"),
                )?;
            }
        }
        if let Some(moved) = shift.get(column) {
            sum.value = sum.value.checked_add(*moved)?;
        }
        out.push(match shape {
            Shape::ProfitAndLoss => sum.one(true, "total")?,
            Shape::BalanceSheet => sum.one(false, "total")?,
            Shape::TrialBalance => trial_side(&sum, column)?,
        });
    }
    Ok(out)
}

/// A Trial Balance figure: the debit column holds a debit, the credit column a credit.
fn trial_side(sum: &Sum, column: usize) -> Result<Cell, Stop> {
    let amount = if column == 0 {
        SignedAmount::dr(sum.value)
    } else {
        SignedAmount::cr(sum.value.checked_neg()?)
    };
    if amount.amount.is_negative() {
        return Err(invalid(
            "totals",
            "a figure of the Trial Balance is on the wrong side",
        ));
    }
    Ok(sum.tagged(amount))
}

/// A member's figure in the row at `key`, as a debit-positive amount or, in a profit row, a profit.
fn member_figures(
    members: &[MemberReport],
    maps: &[BTreeMap<&str, &ReportRow>],
    label: &str,
    profit: bool,
) -> Result<Vec<Paise>, Stop> {
    let key = key_of(RowKind::Subtotal, &[label.to_owned()]);
    let mut out = Vec::with_capacity(members.len());
    for (member, map) in members.iter().zip(maps) {
        let row = map.get(key.as_str()).ok_or_else(|| {
            Stop::Refused(MemberRefusal::NoRow {
                member: member.name.clone(),
                row: label.to_owned(),
            })
        })?;
        let mut sum = Sum::new();
        for cell in &row.cells {
            sum.add(cell, 0, profit, (member.name.as_str(), label))?;
        }
        if !sum.any() {
            return Err(Stop::Refused(MemberRefusal::NoFigure {
                member: member.name.clone(),
                row: label.to_owned(),
            }));
        }
        out.push(sum.value);
    }
    Ok(out)
}

fn total_of(values: &[Paise]) -> Result<Paise, Stop> {
    let mut sum = Paise::ZERO;
    for value in values {
        sum = sum.checked_add(*value)?;
    }
    Ok(sum)
}

/// Works the two totals of the Profit & Loss A/c from the members' totals and profits, as
/// [`consolidate`] says, puts them in `sums`, and gives the group's gross and net profit.
fn fix_pnl(
    members: &[MemberReport],
    maps: &[BTreeMap<&str, &ReportRow>],
    order: &[String],
    sums: &mut [Vec<Cell>],
) -> Result<(Paise, Paise), Stop> {
    let gross = member_figures(members, maps, GROSS_PROFIT, true)?;
    let net = member_figures(members, maps, NET_PROFIT, true)?;
    let trading = member_figures(members, maps, TRADING_TOTAL, false)?;
    let account = member_figures(members, maps, ACCOUNT_TOTAL, false)?;
    let group_gross = total_of(&gross)?;
    let group_net = total_of(&net)?;
    let mut trading_sum = positive(group_gross);
    let mut account_sum = positive(group_gross.checked_neg()?).checked_add(positive(group_net))?;
    for (index, figure) in trading.iter().enumerate() {
        let own_gross = gross.get(index).copied().unwrap_or(Paise::ZERO);
        let own_net = net.get(index).copied().unwrap_or(Paise::ZERO);
        let debit_side = figure.checked_sub(positive(own_gross))?;
        trading_sum = trading_sum.checked_add(debit_side)?;
        let carried = positive(own_gross.checked_neg()?).checked_add(positive(own_net))?;
        let own_account = account.get(index).copied().unwrap_or(Paise::ZERO);
        account_sum = account_sum.checked_add(own_account.checked_sub(carried)?)?;
    }
    set_total(order, sums, TRADING_TOTAL, trading_sum)?;
    set_total(order, sums, ACCOUNT_TOTAL, account_sum)?;
    Ok((group_gross, group_net))
}

/// Puts `value` in the total row named `label`, keeping whether the figure is provisional.
fn set_total(
    order: &[String],
    sums: &mut [Vec<Cell>],
    label: &str,
    value: Paise,
) -> Result<(), Stop> {
    let key = key_of(RowKind::Subtotal, &[label.to_owned()]);
    let at = order
        .iter()
        .position(|k| *k == key)
        .ok_or_else(|| invalid("rows", format!("the {label} row is missing")))?;
    let cells = sums
        .get_mut(at)
        .ok_or_else(|| invalid("rows", format!("the {label} row has no cells")))?;
    let amount = SignedAmount::from_signed(value)?;
    let replaced = match cells.first() {
        Some(Cell::Provisional { reason, .. }) => Cell::Provisional {
            amount,
            reason: reason.clone(),
        },
        Some(Cell::Amount(_)) => Cell::Amount(amount),
        Some(
            Cell::Empty
            | Cell::Signed(_)
            | Cell::Qty(_)
            | Cell::Text(_)
            | Cell::Date(_)
            | Cell::Unsupported(_),
        )
        | None => return Err(mixed(label)),
    };
    *cells = vec![replaced];
    Ok(())
}

fn by_member_columns(first: &[ColumnHeader], members: &[MemberReport]) -> Vec<ColumnHeader> {
    let single = first.len() == 1;
    let mut out = Vec::new();
    for member in members {
        for sub in first {
            out.push(ColumnHeader {
                label: if single {
                    member.name.clone()
                } else {
                    format!("{} {}", member.name, sub.label)
                },
                period: sub.period,
            });
        }
    }
    for sub in first {
        out.push(ColumnHeader {
            label: if single {
                TOTAL_LABEL.to_owned()
            } else {
                format!("{TOTAL_LABEL} {}", sub.label)
            },
            period: sub.period,
        });
    }
    out
}

/// The rows of the group's report: the sums, and with [`MemberLayout::ByMember`] the members'
/// own cells before them.
fn layout_rows(
    shape: Shape,
    maps: &[BTreeMap<&str, &ReportRow>],
    placing: (&[String], &BTreeMap<String, Spot>),
    sums: &[Vec<Cell>],
    gross_net: (Paise, Paise),
    layout: MemberLayout,
) -> Vec<ReportRow> {
    let (order, spots) = placing;
    let mut rows = Vec::with_capacity(order.len());
    for (key, group_cells) in order.iter().zip(sums) {
        let Some(spot) = spots.get(key) else {
            continue;
        };
        let worded = if shape == Shape::ProfitAndLoss && spot.kind == RowKind::Item {
            wording(&spot.canon, gross_net.0, gross_net.1)
        } else {
            None
        };
        let mut cells: Vec<Cell> = Vec::new();
        if layout == MemberLayout::ByMember {
            for map in maps {
                match map.get(key.as_str()) {
                    Some(row) => cells.extend(row.cells.iter().cloned()),
                    None => cells.extend(std::iter::repeat_n(Cell::Empty, shape.width())),
                }
            }
        }
        cells.extend(group_cells.iter().cloned());
        rows.push(ReportRow {
            key: None,
            label: row_label(spot, worded, layout),
            depth: spot.depth,
            kind: spot.kind,
            cells,
        });
    }
    rows
}

/// The label of a row: the group's wording alone, or each wording the members use.
fn row_label(spot: &Spot, worded: Option<&'static str>, layout: MemberLayout) -> String {
    match (worded, layout) {
        (Some(group_wording), MemberLayout::Total) => group_wording.to_owned(),
        (Some(group_wording), MemberLayout::ByMember) => {
            let mut labels = spot.labels.clone();
            if !labels.iter().any(|l| l == group_wording) {
                labels.push(group_wording.to_owned());
            }
            labels.join(" / ")
        }
        (None, MemberLayout::Total | MemberLayout::ByMember) => spot
            .labels
            .first()
            .cloned()
            .unwrap_or_else(|| spot.canon.clone()),
    }
}

/// The notes of the report: those every member has once, the others with the member's name, then
/// [`BETWEEN_NOTE`].
fn notes_of(members: &[MemberReport]) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    for member in members {
        for note in &member.report.notes {
            let common = members.iter().all(|m| m.report.notes.contains(note));
            let shown = if common {
                note.clone()
            } else {
                format!("{}: {note}", member.name)
            };
            if !notes.contains(&shown) {
                notes.push(shown);
            }
        }
    }
    notes.push(BETWEEN_NOTE.to_owned());
    notes
}
