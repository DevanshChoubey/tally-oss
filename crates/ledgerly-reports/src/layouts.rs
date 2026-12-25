//! Layouts that one kind of report has and the others do not (round s111), behind the one
//! [`crate::ColumnSpec::Layout`] so that every other report refuses them in one place.
//!
//! Sources, read 2026-12-25:
//! - ageing: <https://help.tallysolutions.com/manage-receivables-outstanding-tally-2/>, "Press F6
//!   (Ageing Method) to configure the report view as per ageing by bill dates or by due dates";
//!   "Ageing indicates the period for which an amount has remained outstanding, based on the
//!   invoice date or due date selected in the report";
//! - registers: <https://help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/>,
//!   "View columnar sales register" and "View sales register extract" (quoted in
//!   [`crate::register_layouts`]).

use ledgerly_core::{GroupId, LedgerId, Outcome};
use serde::{Deserialize, Serialize};

/// A layout of one kind of report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportLayout {
    /// Bills outstanding aged from the bill date in place of the due date.
    AgeByBillDate,
    /// A register with the ledgers of its vouchers in columns.
    Columnar(Columnar),
    /// A register's extract: the ledgers its vouchers used, by group.
    Extract,
}

/// What a columnar register shows beside each voucher.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Columnar {
    /// The groups and ledgers given a column of their own, in this order.
    pub picked: Vec<ColumnarPick>,
    /// How the ledgers of no picked column are shown.
    pub rest: RestColumns,
    /// The details of the party and the voucher shown, in this order.
    pub details: Vec<ColumnarDetail>,
}

/// One column the user picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColumnarPick {
    /// The ledgers under a group, at any depth, in one column.
    Group(GroupId),
    /// One ledger.
    Ledger(LedgerId),
}

/// The ledgers not in a picked column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RestColumns {
    /// A column for each ("All items (automatic columns)").
    #[default]
    Each,
    /// One column for all of them ("All items (in one column)").
    One,
    /// No column.
    Hidden,
}

/// A detail shown in a column of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColumnarDetail {
    /// The party's address on the voucher's date.
    Address,
    /// The party's GSTIN on the voucher's date.
    Gstin,
    /// The party's PAN.
    Pan,
    /// The order numbers on the voucher's item lines.
    OrderNumbers,
    /// The voucher's external reference.
    Reference,
    /// The narration.
    Narration,
}

impl ColumnarDetail {
    /// Every detail, in the order a columnar register offers them.
    pub const ALL: [ColumnarDetail; 6] = [
        ColumnarDetail::Address,
        ColumnarDetail::Gstin,
        ColumnarDetail::Pan,
        ColumnarDetail::OrderNumbers,
        ColumnarDetail::Reference,
        ColumnarDetail::Narration,
    ];

    /// The heading of its column.
    #[must_use]
    pub fn heading(self) -> &'static str {
        match self {
            ColumnarDetail::Address => "Address",
            ColumnarDetail::Gstin => "GSTIN",
            ColumnarDetail::Pan => "PAN",
            ColumnarDetail::OrderNumbers => "Order no.",
            ColumnarDetail::Reference => "Reference",
            ColumnarDetail::Narration => "Narration",
        }
    }
}

/// The refusal of a report that was asked for the layout of another kind.
pub(crate) fn not_here<T>() -> Outcome<T> {
    Outcome::unsupported(
        "report layout",
        "ageing by bill date is a layout of bills outstanding; the columnar view and the extract \
         are layouts of a register",
    )
}
