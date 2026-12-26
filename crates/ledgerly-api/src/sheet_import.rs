//! Import of ledgers and vouchers from a CSV or XLSX sheet through a mapping template (S23, gap
//! report blocker 7: "Excel/CSV import of masters and vouchers with saved column mappings").
//!
//! Modelled on the public help, read 2026-11-27:
//! - <https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/>:
//!   mapping templates are made separately for masters and for transactions; each field is
//!   mapped to a column header or a column letter; for accounting masters Name and Group Name are
//!   mandatory; a template is saved, altered and deleted by name;
//! - <https://help.tallysolutions.com/import-data-using-any-excel-file/>: the masters a row
//!   depends on (the parent group) must exist first, and a Preview Import Summary shows what will
//!   be imported before anything is ([`Api::preview_sheet_import`]).
//!
//! # Our own choices (the pages do not say)
//!
//! - **Rows of one voucher.** The help names an option "Ledger Details from Multiple Rows" but
//!   does not describe it. Here a row with a date starts a voucher, and each following row whose
//!   date, voucher type and number cells are all blank adds a ledger line to it.
//! - **Amounts.** An amount cell is digits with optional western or Indian comma grouping and at
//!   most two decimals; its side is the Dr/Cr column (`Dr` or `Cr`). A negative amount, a third
//!   decimal or any other text is an exception for that row, never a rounded or guessed figure.
//! - **Dates.** A date cell of the workbook, or text as `YYYY-MM-DD`, `DD-MM-YYYY` or
//!   `DD/MM/YYYY`.
//! - **A sheet imported again** (round s110). A row has no identity, and a voucher with no number is
//!   numbered here, so nothing in it says it came in before. One that looks the same as a voucher
//!   already in the books (`crate::repeats`) is left out, named with its row in the preview and the
//!   result, and posted by [`Api::bring_in_sheet_repeats`] when the user says it is another one.
//! - **An existing ledger** of the same name is an exception, not altered: the sheet import does
//!   not offer the XML import's Combine/Ignore/Modify choices yet.
//! - **Bill-wise lines.** A bill reference type (`New Ref`, `Agst Ref`, `Advance`,
//!   `On Account`) and name on a row make one bill of the whole line. A line on a bill-wise
//!   ledger with no reference is one On Account allocation of the whole line, as the XML import
//!   does (On Account records "an amount without linking it to a specific invoice or bill",
//!   <https://help.tallysolutions.com/receivables-payables-tracking-methods/>).
//! - **Saved templates** are kept in the company (as audited settings `sheetmap.<name>`), the
//!   help's "This Company" scope, or for all companies (round s32): "All Companies: Saves the
//!   template in the TallyPrime application folder"
//!   (<https://help.tallysolutions.com/getting-started-with-importing-data-into-tallyprime/>, read
//!   2026-12-06). Here that is the file [`SHARED_TEMPLATES_FILE`] in a folder of this computer
//!   the caller names (the app passes its settings folder), in a format of our own; every company
//!   lists what is in it. The two scopes are kept apart, so one name may be saved in each.
//!
//! - **Groups** (S23, second pass): Name and Under are both mandatory. Under is a group of the
//!   books or of an earlier row; a primary group needs a nature (asset, liability, income or
//!   expense) that a sheet row does not give, so `Primary` is an exception.
//! - **Stock items**: Name and Unit are mandatory, the unit given by its symbol. Under is a stock
//!   group of the books; blank is Primary (no group), as the help says for a stock item with no
//!   group (<https://help.tallysolutions.com/import-data-using-any-excel-file/>, read
//!   2026-11-28). An opening quantity needs a rate and goes to the Godown column's godown, or to
//!   Main Location when the column is blank or not mapped.
//! - **Inventory vouchers**: Receipt Note, Delivery Note, Rejection In and Rejection Out, whose
//!   stock moves in one direction, and (round s111) Stock Journal, when the Side column is mapped:
//!   each row says Consumption or Production, the words of the "Consumption/Production (Stock
//!   Journal)" column in the product's sample workbook of stock journals
//!   (<https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
//!   2026-12-25), or Source or Destination, the names of the two sides on the stock journal page. A
//!   Physical Stock voucher is an exception. Each row is one item
//!   line; its amount is quantity times rate when that is a whole number of paise, and a mapped
//!   Amount cell must equal it. Nothing is rounded.
//! - **Worksheets**: any worksheet of a workbook, by name ([`sheet_names`] lists them; "Select
//!   the Worksheet Name" on the mapping template page).
//!
//! - **Reverse charge** (S24): a sheet row has no column for the purchase's reverse-charge mark
//!   or its supply date, so a purchase through a ledger set "Applicable for Reverse Charge" is an
//!   exception, never saved unmarked. A stock item from a sheet has the GST details its row gives
//!   (round s81, below) and none when the template maps no GST column; tax on a purchase of an
//!   item with no rate is refused until one is set on the item.
//!
//! - **Ledger GST details** (round s80): a masters template may map a Taxability column and, with
//!   it, Rate, HSN, Nature and Reverse Charge columns ([`LedgerGstColumns`]). The two help pages
//!   above (read 2026-12-20) name only Name and Group Name for an accounting masters template and
//!   no GST column, so the column set and the values are our own: Taxability is Taxable, Exempt,
//!   Nil Rated or Non-GST; a taxable row needs its Rate (percent, at most 100), a row that is not
//!   taxable must leave it blank; the HSN or SAC is 4, 6 or 8 digits; the Nature is one of the
//!   product's labels the books know, so a blank Nature leaves a sale to ask the choice (IGST Act
//!   s.16(3)). A row with every GST cell blank has no classification; any other gap or bad value
//!   is an exception on that row. Reverse Charge is Yes or No, and with the column mapped a blank
//!   cell on a row that has GST details is an exception; without the column it is No (as Bill-wise
//!   is). A template saved before this round has no GST columns and loads as before.
//! - **Stock item GST details** (round s81): a stock items template may map HSN/SAC, Taxability,
//!   Rate, Applicable from and Reverse charge columns ([`StockItemColumns`]). The help pages on
//!   importing with any Excel file and with sample Excel files (both read 2026-12-20, at
//!   <https://help.tallysolutions.com/import-data-using-any-excel-file/> and
//!   <https://help.tallysolutions.com/how-to-import-data-using-sample-excel-files/>) name no column
//!   of the stock item sheet, saying only that a sample sheet's columns follow the product's field
//!   names, so the column set is ours and takes the item screen's labels. Rules as for ledgers: a
//!   taxable row needs a rate, a rate on a row that is not taxable is an exception, and all GST
//!   cells blank sets nothing. An item's rates are dated ([`StockItem::gst_history`]) and the item
//!   screen of this program edits no history and offers no default date, so a row with a
//!   taxability and no Applicable from date is an exception naming that column; no date is
//!   assumed. An HSN/SAC alone is allowed, as the item screen takes one with no rate. Each row
//!   sets one history entry, so two items may start their rates on different dates. The preview
//!   ([`SheetMapping::shown_fields`]) lists the values a ready row would set, only when a GST
//!   column is mapped.
//! - **Bank details** (round s32): a line on a bank ledger carries its transaction type, Inst No.
//!   and Inst date, as the product's Bank Allocations ask them
//!   (<https://help.tallysolutions.com/record-payment-transactions/>, read 2026-12-06); the
//!   import pages above do not list the transaction fields a template maps, so the three columns
//!   are our own. The type is one of Cheque, NEFT, RTGS, IMPS, UPI, Card or Other, written out
//!   (any case). No page names a default, so a bank line with no type is an exception for its
//!   voucher, as the voucher entry screen refuses it; a blank Inst No. or Inst date stays blank,
//!   and a type on a ledger that is not a bank account is an exception.
//!
//! Every exception names the 1-based sheet row a spreadsheet program shows.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

use calamine::{Data, Reader, Xlsx};
use ledgerly_core::{
    Date, Decimal, DrCr, GroupId, Hsn, LedgerId, Month, Outcome, Paise, Qty, Rate, SignedAmount,
    StockGroupId, StockItemId, VoucherId,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::{
    BankAllocation, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books,
    GodownAllocation, Group, GstClassification, GstHistory, InstrumentKind, InventoryLine,
    JournalSide, Ledger, LedgerLine, LineRefs, NatureOfTransaction, OpeningStock, StockItem,
    Taxability, Unit, ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_store::{Actor, Event};
use ledgerly_tally_bridge::file_import::{look_alike_note, no_bank_details_note};
use serde::{Deserialize, Serialize};

use crate::import_watch::{refuses_one, stopped};
use crate::repeats::{Repeats, repeat_reason};
use crate::security::{Action, Facility};
use crate::{Api, ApiError, Command};

/// What importing the same sheet again does with what a stopped import saved.
const AGAIN: &str = "Import the same file again for the rest: a master that is in the books is not \
                     made twice, and a voucher that is in the books is refused by its number or \
                     left out and named";

/// The row at `at` when the books cannot be read any more: it is not imported.
fn unreadable(at: u32, u: &ledgerly_core::Unsupported) -> SheetException {
    SheetException {
        row: at,
        reason: format!("{}: {}", u.what, u.reason),
    }
}

/// The settings key prefix of a saved template.
const TEMPLATE_PREFIX: &str = "sheetmap.";

/// The file, in the folder the caller names, that holds the mapping templates saved for all
/// companies: a JSON object of templates by name.
pub const SHARED_TEMPLATES_FILE: &str = "sheet-templates.json";

/// The templates saved for all companies in `dir`, by name. No file is no template.
fn read_shared(dir: &Path) -> Result<BTreeMap<String, MappingTemplate>, ApiError> {
    let path = dir.join(SHARED_TEMPLATES_FILE);
    let bad = |reason: String| ApiError::SharedTemplates {
        path: path.clone(),
        reason,
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(bad(e.to_string())),
    };
    serde_json::from_str(&text).map_err(|e| bad(format!("not a list of templates ({e})")))
}

/// Writes `templates` to `dir`, whole: a new file is written beside the old one and renamed over
/// it, so a failed write leaves the old list.
fn write_shared(dir: &Path, templates: &BTreeMap<String, MappingTemplate>) -> Result<(), ApiError> {
    let path = dir.join(SHARED_TEMPLATES_FILE);
    let bad = |reason: String| ApiError::SharedTemplates {
        path: path.clone(),
        reason,
    };
    let json = serde_json::to_string_pretty(templates).map_err(|e| bad(e.to_string()))?;
    std::fs::create_dir_all(dir).map_err(|e| bad(e.to_string()))?;
    let part = dir.join(format!("{SHARED_TEMPLATES_FILE}.part"));
    std::fs::write(&part, json).map_err(|e| bad(e.to_string()))?;
    std::fs::rename(&part, &path).map_err(|e| bad(e.to_string()))
}

/// `Unsupported` when `template`'s name is blank or has spaces around it.
fn unnamed(template: &MappingTemplate) -> Option<Outcome<()>> {
    let name = template.name.trim();
    (name.is_empty() || name != template.name).then(|| {
        Outcome::unsupported(
            "save mapping template",
            "a template needs a name without leading or trailing spaces",
        )
    })
}

/// Where a field's values are in the sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetColumn {
    /// The column whose cell in the header row holds this text (case and runs of white space
    /// ignored).
    Header(String),
    /// A column letter, `A` for the first; or, when the header row has a column of that name, its
    /// heading (`HSN`, `GST`).
    Letter(String),
}

/// The columns of a masters (ledger) sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasterColumns {
    /// The ledger's name. Mandatory.
    pub name: SheetColumn,
    /// The name of the group it goes under, which must exist. Mandatory.
    pub group: SheetColumn,
    /// The opening balance; blank is zero.
    pub opening: Option<SheetColumn>,
    /// `Dr` or `Cr` for the opening balance; needed when an opening is not zero.
    pub opening_side: Option<SheetColumn>,
    /// `Yes` or `No`: keep balances bill by bill. Without the column, No.
    pub bill_wise: Option<SheetColumn>,
    /// The ledger's GST details (round s80). Templates saved before it have none and load as
    /// `None`; the ledger then comes in without a classification, as before.
    #[serde(default)]
    pub gst: Option<LedgerGstColumns>,
}

/// The GST detail columns of a masters sheet (round s80). The help pages read (see the module
/// docs) name no GST column of a masters template, so the names a template gives are the
/// sheet's own; the values are ours and are spelled out in the checks of `plan_masters`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerGstColumns {
    /// Taxability: `Taxable`, `Exempt`, `Nil Rated` or `Non-GST`. A blank cell means the row has
    /// no GST details, and then every other GST cell of the row must be blank too.
    pub taxability: SheetColumn,
    /// The rate in percent (digits, optional decimals); mandatory for a taxable row, and blank
    /// for any other taxability.
    #[serde(default)]
    pub rate: Option<SheetColumn>,
    /// The HSN or SAC code (4, 6 or 8 digits); blank is none.
    #[serde(default)]
    pub hsn: Option<SheetColumn>,
    /// The nature of transaction, as the product labels it (System Inferred, Exports Taxable,
    /// Exports - LUT/Bond, Sales to SEZ - Taxable, Sales to SEZ - LUT/Bond, Deemed Exports
    /// Taxable, Intrastate Deemed Exports Taxable); blank is none, so a sale through the ledger
    /// asks the choice (IGST Act s.16(3)).
    #[serde(default)]
    pub nature: Option<SheetColumn>,
    /// `Yes` or `No`: "Applicable for Reverse Charge". Without the column, No; with it, a blank
    /// cell on a row that has GST details is an exception.
    #[serde(default)]
    pub reverse_charge: Option<SheetColumn>,
}

/// The columns of a transactions sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherColumns {
    /// The voucher date; a row with a date starts a voucher.
    pub date: SheetColumn,
    /// The voucher type's name, which must exist.
    pub voucher_type: SheetColumn,
    /// The voucher number.
    pub number: Option<SheetColumn>,
    /// The party ledger's name.
    pub party: Option<SheetColumn>,
    /// The ledger of the row's line.
    pub ledger: SheetColumn,
    /// The line's amount.
    pub amount: SheetColumn,
    /// `Dr` or `Cr` for the line.
    pub side: SheetColumn,
    /// The narration.
    pub narration: Option<SheetColumn>,
    /// The bill reference type of the line: `New Ref`, `Agst Ref`, `Advance` or `On Account`.
    pub bill_type: Option<SheetColumn>,
    /// The bill reference name of the line.
    pub bill_name: Option<SheetColumn>,
    /// The transaction type of a line on a bank ledger (round s32).
    #[serde(default)]
    pub transaction_type: Option<SheetColumn>,
    /// The Inst No. of a line on a bank ledger (round s32).
    #[serde(default)]
    pub inst_no: Option<SheetColumn>,
    /// The Inst date of a line on a bank ledger (round s32).
    #[serde(default)]
    pub inst_date: Option<SheetColumn>,
}

/// The columns of an account groups sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupColumns {
    /// The group's name. Mandatory.
    pub name: SheetColumn,
    /// The group it goes under: one of the books or of an earlier row. Mandatory.
    pub under: SheetColumn,
}

/// The columns of a stock items sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockItemColumns {
    /// The item's name. Mandatory.
    pub name: SheetColumn,
    /// The stock group it goes under, which must exist; blank or unmapped is Primary.
    pub under: Option<SheetColumn>,
    /// The symbol of its unit, which must exist. Mandatory.
    pub unit: SheetColumn,
    /// The opening quantity in that unit; blank is none.
    pub opening_qty: Option<SheetColumn>,
    /// The opening rate per unit, in rupees; needed with an opening quantity.
    pub opening_rate: Option<SheetColumn>,
    /// The godown of the opening stock; blank or unmapped is Main Location.
    pub godown: Option<SheetColumn>,
    /// The item's HSN or SAC code (4, 6 or 8 digits); blank is none. May be mapped alone (round
    /// s81): the item screen takes an HSN/SAC with no GST rate. Templates saved before this round
    /// load with no GST columns.
    #[serde(default)]
    pub hsn: Option<SheetColumn>,
    /// The item's taxability: `Taxable`, `Exempt`, `Nil Rated` or `Non-GST`; blank means the row
    /// has no GST rate, and then rate, date and reverse-charge cells must be blank too.
    #[serde(default)]
    pub taxability: Option<SheetColumn>,
    /// The GST rate in percent; mandatory for a taxable row, blank for any other taxability.
    #[serde(default)]
    pub gst_rate: Option<SheetColumn>,
    /// The date the taxability and rate apply from ("Applicable from"); mandatory on a row that
    /// has a taxability, as an item's GST rates are dated and no date is assumed.
    #[serde(default)]
    pub applicable_from: Option<SheetColumn>,
    /// `Yes` or `No`: "Applicable for Reverse Charge" on the item. Without the column, No; with
    /// it, a blank cell on a row with a taxability is an exception.
    #[serde(default)]
    pub reverse_charge: Option<SheetColumn>,
}

impl StockItemColumns {
    /// Whether the template maps any GST column of an item.
    fn maps_gst(&self) -> bool {
        self.hsn.is_some()
            || self.taxability.is_some()
            || self.gst_rate.is_some()
            || self.applicable_from.is_some()
            || self.reverse_charge.is_some()
    }
}

/// The columns of an inventory vouchers sheet (Receipt Note, Delivery Note, Rejection In and
/// Out, Stock Journal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryColumns {
    /// The voucher date; a row with a date starts a voucher.
    pub date: SheetColumn,
    /// The voucher type's name, which must exist.
    pub voucher_type: SheetColumn,
    /// The voucher number.
    pub number: Option<SheetColumn>,
    /// The party ledger's name.
    pub party: Option<SheetColumn>,
    /// The stock item of the row's line.
    pub item: SheetColumn,
    /// The quantity, in the item's unit.
    pub quantity: SheetColumn,
    /// The rate per unit, in rupees.
    pub rate: SheetColumn,
    /// The line's amount; when mapped it must equal quantity times rate.
    pub amount: Option<SheetColumn>,
    /// The godown; blank or unmapped is Main Location.
    pub godown: Option<SheetColumn>,
    /// The narration.
    pub narration: Option<SheetColumn>,
    /// The side of a stock journal's line: Consumption (Source) or Production (Destination). Added
    /// in round s111; templates saved before have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<SheetColumn>,
}

/// What a template maps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetMapping {
    /// Ledgers.
    Masters(MasterColumns),
    /// Accounting vouchers.
    Transactions(VoucherColumns),
    /// Account groups.
    Groups(GroupColumns),
    /// Stock items.
    StockItems(StockItemColumns),
    /// Inventory vouchers.
    Inventory(InventoryColumns),
}

/// A group a sheet row would create; its parent is found by name when it is created, so a group
/// under an earlier row's group goes in after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedGroup {
    /// The new group's name.
    pub name: String,
    /// The name of the group it goes under.
    pub under: String,
}

/// A saved column mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingTemplate {
    /// The template's name.
    pub name: String,
    /// The worksheet of an XLSX file; `None` is the first. Ignored for CSV.
    pub sheet: Option<String>,
    /// The 1-based row holding the column headers; rows after it are data.
    pub header_row: u32,
    /// The columns.
    pub mapping: SheetMapping,
}

/// One row that is not imported, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetException {
    /// The 1-based sheet row (for a voucher, its first row).
    pub row: u32,
    /// Why.
    pub reason: String,
}

/// A voucher of a sheet that looks like one already in the books, left out until the user says it
/// is another one ([`Api::bring_in_sheet_repeats`], round s110).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetRepeat {
    /// Its first row in the sheet.
    pub row: u32,
    /// The voucher in the books it looks like.
    pub reason: String,
    voucher: Voucher,
}

/// What an import would do: the preview.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SheetPlan {
    /// Ledgers that would be created, with their row.
    pub ledgers: Vec<(u32, Ledger)>,
    /// Account groups that would be created, with their row.
    pub groups: Vec<(u32, PlannedGroup)>,
    /// Stock items that would be created, with their row.
    pub stock_items: Vec<(u32, StockItem)>,
    /// Vouchers that would be posted, with their first row.
    pub vouchers: Vec<(u32, Voucher)>,
    /// Rows that would not be imported.
    pub exceptions: Vec<SheetException>,
    /// Vouchers with no number that look like ones already in the books: left out and named.
    pub repeats: Vec<SheetRepeat>,
    /// Things done that the sheet did not say, such as an On Account allocation.
    pub notes: Vec<SheetException>,
    /// Every data row, ready or not, as the sheet holds it ([`SheetMapping::shown_fields`]).
    pub rows: Vec<SheetRow>,
}

/// One data row as the preview lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetRow {
    /// The 1-based sheet row.
    pub row: u32,
    /// The text of the shown columns, in the order of [`SheetMapping::shown_fields`]; an
    /// unmapped column is blank.
    pub cells: Vec<String>,
    /// The row that decides whether this one goes in: the voucher's first row for its later
    /// rows, the row itself otherwise. It goes in when no exception names this row.
    pub owner: u32,
}

impl SheetMapping {
    /// The fields the preview shows for each row, in English, as headings.
    #[must_use]
    pub fn shown_fields(&self) -> &'static [&'static str] {
        match self {
            SheetMapping::Masters(c) if c.gst.is_some() => &[
                "Name",
                "Group",
                "Opening",
                "Dr/Cr",
                "Taxability",
                "GST rate",
                "HSN/SAC",
                "Nature of transaction",
                "Reverse charge",
            ],
            SheetMapping::Masters(_) => &["Name", "Group", "Opening", "Dr/Cr"],
            SheetMapping::Transactions(_) => &["Date", "Type", "Ledger", "Amount", "Dr/Cr"],
            SheetMapping::Groups(_) => &["Name", "Under"],
            SheetMapping::StockItems(c) if c.maps_gst() => &[
                "Name",
                "Group",
                "Unit",
                "Qty",
                "Rate",
                "Taxability",
                "GST rate",
                "HSN/SAC",
                "Applicable from",
                "Reverse charge",
            ],
            SheetMapping::StockItems(_) => &["Name", "Group", "Unit", "Qty", "Rate"],
            SheetMapping::Inventory(c) if c.side.is_some() => {
                &["Date", "Type", "Stock item", "Qty", "Rate", "Side"]
            }
            SheetMapping::Inventory(_) => &["Date", "Type", "Stock item", "Qty", "Rate"],
        }
    }

    /// The columns of [`SheetMapping::shown_fields`].
    fn shown_columns(&self) -> Vec<Option<&SheetColumn>> {
        match self {
            SheetMapping::Masters(c) => vec![
                Some(&c.name),
                Some(&c.group),
                c.opening.as_ref(),
                c.opening_side.as_ref(),
            ],
            SheetMapping::Transactions(c) => vec![
                Some(&c.date),
                Some(&c.voucher_type),
                Some(&c.ledger),
                Some(&c.amount),
                Some(&c.side),
            ],
            SheetMapping::Groups(c) => vec![Some(&c.name), Some(&c.under)],
            SheetMapping::StockItems(c) => vec![
                Some(&c.name),
                c.under.as_ref(),
                Some(&c.unit),
                c.opening_qty.as_ref(),
                c.opening_rate.as_ref(),
            ],
            SheetMapping::Inventory(c) => {
                let mut out = vec![
                    Some(&c.date),
                    Some(&c.voucher_type),
                    Some(&c.item),
                    Some(&c.quantity),
                    Some(&c.rate),
                ];
                if c.side.is_some() {
                    out.push(c.side.as_ref());
                }
                out
            }
        }
    }
}

/// The preview's rows of `rows` after the header: each non-blank row with the text of the shown
/// columns and the row that decides it. A row belongs to the nearest row at or above it that
/// starts a planned voucher or is an exception; ledgers, groups and stock items are one row each.
fn shown_rows(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    mapping: &SheetMapping,
    plan: &SheetPlan,
) -> Result<Vec<SheetRow>, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let columns = mapping
        .shown_columns()
        .into_iter()
        .map(|c| resolve_opt(path, header, c))
        .collect::<Result<Vec<_>, _>>()?;
    let multi_row = match mapping {
        SheetMapping::Transactions(_) | SheetMapping::Inventory(_) => true,
        SheetMapping::Masters(_) | SheetMapping::Groups(_) | SheetMapping::StockItems(_) => false,
    };
    let mut starts: Vec<u32> = plan
        .vouchers
        .iter()
        .map(|(at, _)| *at)
        .chain(plan.exceptions.iter().map(|e| e.row))
        .chain(plan.repeats.iter().map(|r| r.row))
        .collect();
    starts.sort_unstable();
    let mut out = Vec::new();
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if blank_row(row) {
            continue;
        }
        let at = row_no(n);
        let owner = if multi_row {
            starts
                .iter()
                .rev()
                .find(|s| **s <= at)
                .copied()
                .unwrap_or(at)
        } else {
            at
        };
        let mut cells: Vec<String> = columns.iter().map(|c| opt_cell(row, *c)).collect();
        cells.extend(planned_gst_cells(mapping, plan, at));
        out.push(SheetRow {
            row: at,
            cells,
            owner,
        });
    }
    Ok(out)
}

fn taxability_label(t: Taxability) -> &'static str {
    match t {
        Taxability::Taxable => "Taxable",
        Taxability::Exempt => "Exempt",
        Taxability::NilRated => "Nil Rated",
        Taxability::NonGst => "Non-GST",
    }
}

fn nature_label(n: NatureOfTransaction) -> &'static str {
    match n {
        NatureOfTransaction::SystemInferred => "System Inferred",
        NatureOfTransaction::ExportsTaxable => "Exports Taxable",
        NatureOfTransaction::ExportsLutBond => "Exports - LUT/Bond",
        NatureOfTransaction::SalesToSezTaxable => "Sales to SEZ - Taxable",
        NatureOfTransaction::SalesToSezLutBond => "Sales to SEZ - LUT/Bond",
        NatureOfTransaction::DeemedExportsTaxable => "Deemed Exports Taxable",
        NatureOfTransaction::IntrastateDeemedExportsTaxable => "Intrastate Deemed Exports Taxable",
    }
}

fn percent_label(rate: Option<Rate>) -> String {
    rate.map_or_else(String::new, |r| format!("{}%", r.0.normalize()))
}

fn yes_no_label(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}

/// The GST values the plan sets for the row at `at`, as the extra preview cells of
/// [`SheetMapping::shown_fields`]: blank for a row that is an exception or sets none. Empty when
/// the template maps no GST column, so such a template previews exactly as before.
fn planned_gst_cells(mapping: &SheetMapping, plan: &SheetPlan, at: u32) -> Vec<String> {
    match mapping {
        SheetMapping::Masters(c) if c.gst.is_some() => {
            let gst = plan
                .ledgers
                .iter()
                .find(|(row, _)| *row == at)
                .and_then(|(_, l)| l.gst.as_ref());
            vec![
                gst.map_or("", |g| taxability_label(g.taxability))
                    .to_owned(),
                gst.map_or_else(String::new, |g| percent_label(g.rate_percent)),
                gst.and_then(|g| g.hsn.as_ref())
                    .map_or_else(String::new, |h| h.as_str().to_owned()),
                gst.and_then(|g| g.nature)
                    .map_or("", nature_label)
                    .to_owned(),
                gst.map_or("", |g| yes_no_label(g.reverse_charge))
                    .to_owned(),
            ]
        }
        SheetMapping::StockItems(c) if c.maps_gst() => {
            let item = plan
                .stock_items
                .iter()
                .find(|(row, _)| *row == at)
                .map(|(_, i)| i);
            let entry = item.and_then(|i| i.gst_history.first());
            let has_details = item.is_some_and(|i| i.hsn.is_some() || !i.gst_history.is_empty());
            vec![
                entry
                    .map_or("", |e| taxability_label(e.taxability))
                    .to_owned(),
                entry.map_or_else(String::new, |e| percent_label(e.rate_percent)),
                item.and_then(|i| i.hsn.as_ref())
                    .map_or_else(String::new, |h| h.as_str().to_owned()),
                entry.map_or_else(String::new, |e| e.effective_from.to_string()),
                if has_details {
                    yes_no_label(item.is_some_and(|i| i.reverse_charge)).to_owned()
                } else {
                    String::new()
                },
            ]
        }
        SheetMapping::Masters(_)
        | SheetMapping::StockItems(_)
        | SheetMapping::Transactions(_)
        | SheetMapping::Groups(_)
        | SheetMapping::Inventory(_) => Vec::new(),
    }
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SheetImportSummary {
    /// Masters created or vouchers posted.
    pub created: usize,
    /// Rows not imported (planned rows the engine refused included).
    pub exceptions: Vec<SheetException>,
    /// Vouchers left out because they look like ones that were in the books before the import.
    pub repeats: Vec<SheetRepeat>,
    /// Things done that the sheet did not say.
    pub notes: Vec<SheetException>,
}

/// A cell as read.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cell {
    Text(String),
    Date(Date),
}

impl Cell {
    fn text(&self) -> String {
        match self {
            Cell::Text(t) => t.trim().to_owned(),
            Cell::Date(d) => d.to_string(),
        }
    }
}

/// A sheet: rows of cells, row 1 first.
type Rows = Vec<Vec<Cell>>;

fn file_error(path: &Path, reason: impl Into<String>) -> ApiError {
    ApiError::FileImport {
        path: path.to_owned(),
        reason: reason.into(),
    }
}

/// How many empty lines of `bytes` begin at `at`, where the reader stands after a record.
fn empty_lines(bytes: &[u8], at: u64) -> usize {
    let at = usize::try_from(at).unwrap_or(usize::MAX);
    let mut rest = bytes.get(at..).unwrap_or_default();
    if at == 0 {
        rest = rest.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(rest);
    } else if bytes.get(..at).is_some_and(|b| b.ends_with(b"\r")) {
        // The second half of the record's own line end.
        rest = rest.strip_prefix(b"\n").unwrap_or(rest);
    }
    let mut lines = 0usize;
    while let Some(after) = rest
        .strip_prefix(b"\r\n")
        .or_else(|| rest.strip_prefix(b"\n"))
        .or_else(|| rest.strip_prefix(b"\r"))
    {
        lines = lines.saturating_add(1);
        rest = after;
    }
    lines
}

fn read_csv(path: &Path, bytes: &[u8]) -> Result<Rows, ApiError> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    let mut rows = Vec::new();
    for record in reader.records() {
        let record =
            record.map_err(|e| file_error(path, format!("not a readable CSV file: {e}")))?;
        // The reader passes over an empty line, which is a row of the sheet all the same: the
        // header row and the row of every exception are counted with it (round s110).
        let at = record.position().map_or(0, csv::Position::byte);
        rows.extend((0..empty_lines(bytes, at)).map(|_| Vec::new()));
        rows.push(record.iter().map(|c| Cell::Text(c.to_owned())).collect());
    }
    Ok(rows)
}

fn xlsx_cell(cell: &Data) -> Result<Cell, String> {
    Ok(match cell {
        Data::Empty => Cell::Text(String::new()),
        Data::String(s) => Cell::Text(s.clone()),
        Data::Int(i) => Cell::Text(i.to_string()),
        // The shortest text that reads back as the same number, so 2500.75 stays 2500.75 and a
        // value such as 0.30000000000000004 is refused by the amount rule, not rounded.
        Data::Float(f) => Cell::Text(f.to_string()),
        Data::Bool(b) => Cell::Text(if *b { "Yes" } else { "No" }.to_owned()),
        Data::DateTime(dt) => {
            if !dt.is_datetime() {
                return Err("the cell holds a duration, not a date".to_owned());
            }
            let (year, month, day, ..) = dt.to_ymd_hms_milli();
            let month = Month::try_from(month).map_err(|e| e.to_string())?;
            Cell::Date(
                Date::from_calendar_date(i32::from(year), month, day).map_err(|e| e.to_string())?,
            )
        }
        Data::DateTimeIso(s) => Cell::Text(s.split('T').next().unwrap_or_default().to_owned()),
        Data::DurationIso(_) | Data::Error(_) => {
            return Err("the cell holds an error or a duration".to_owned());
        }
    })
}

fn read_xlsx(path: &Path, bytes: &[u8], sheet: Option<&str>) -> Result<Rows, ApiError> {
    let mut book = calamine::open_workbook_from_rs::<Xlsx<_>, _>(Cursor::new(bytes))
        .map_err(|e| file_error(path, format!("not a readable XLSX file: {e}")))?;
    let name = match sheet {
        Some(name) => name.to_owned(),
        None => book
            .sheet_names()
            .first()
            .cloned()
            .ok_or_else(|| file_error(path, "the workbook has no sheets"))?,
    };
    let range = book
        .worksheet_range(&name)
        .map_err(|e| file_error(path, format!("sheet '{name}' cannot be read: {e}")))?;
    let (first_row, first_col) = range.start().unwrap_or((0, 0));
    let col0 = usize::try_from(first_col).map_err(|e| file_error(path, e.to_string()))?;
    let mut rows: Rows = (0..first_row).map(|_| Vec::new()).collect();
    for (n, r) in range.rows().enumerate() {
        let mut cells = vec![Cell::Text(String::new()); col0];
        for (c, cell) in r.iter().enumerate() {
            cells.push(xlsx_cell(cell).map_err(|e| {
                file_error(
                    path,
                    format!(
                        "row {}, column {}: {e}",
                        u64::from(first_row)
                            .saturating_add(n as u64)
                            .saturating_add(1),
                        c.saturating_add(col0).saturating_add(1)
                    ),
                )
            })?);
        }
        rows.push(cells);
    }
    Ok(rows)
}

/// The worksheets of an XLSX workbook, in order. A CSV file has one unnamed sheet: the list is
/// empty.
///
/// # Errors
/// [`ApiError::FileImport`] when the file cannot be read or is neither CSV nor XLSX.
pub fn sheet_names(path: &Path) -> Result<Vec<String>, ApiError> {
    let ext = path
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_str() {
        "csv" => {
            std::fs::metadata(path).map_err(|e| file_error(path, e.to_string()))?;
            Ok(Vec::new())
        }
        "xlsx" => {
            let bytes = std::fs::read(path).map_err(|e| file_error(path, e.to_string()))?;
            let book = calamine::open_workbook_from_rs::<Xlsx<_>, _>(Cursor::new(bytes))
                .map_err(|e| file_error(path, format!("not a readable XLSX file: {e}")))?;
            Ok(book.sheet_names())
        }
        _ => Err(file_error(
            path,
            "only .csv and .xlsx sheets can be imported; save the sheet in one of those",
        )),
    }
}

fn read_sheet(path: &Path, sheet: Option<&str>) -> Result<Rows, ApiError> {
    let bytes = std::fs::read(path).map_err(|e| file_error(path, e.to_string()))?;
    let ext = path
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_str() {
        "csv" => read_csv(path, &bytes),
        "xlsx" => read_xlsx(path, &bytes, sheet),
        _ => Err(file_error(
            path,
            "only .csv and .xlsx sheets can be imported; save the sheet in one of those",
        )),
    }
}

fn normalise(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `A` is 0, `Z` 25, `AA` 26.
fn letter_index(letters: &str) -> Option<usize> {
    let t = letters.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut n: usize = 0;
    for b in t.to_ascii_uppercase().bytes() {
        n = n
            .checked_mul(26)?
            .checked_add(usize::from(b.wrapping_sub(b'A')).checked_add(1)?)?;
    }
    n.checked_sub(1)
}

/// Resolves a column to its 0-based index. Capital letters may be a column letter or a heading
/// such as `HSN` or `GST` ([`letter_or_heading`]).
fn resolve(path: &Path, header: &[Cell], column: &SheetColumn) -> Result<usize, ApiError> {
    match column {
        SheetColumn::Letter(l) => letter_or_heading(path, header, l),
        SheetColumn::Header(h) => match headings(header, h).as_slice() {
            [one] => Ok(*one),
            [] => Err(no_heading(path, h)),
            [_, _, ..] => Err(many_headings(path, h)),
        },
    }
}

/// The columns whose heading is `text` (case and runs of white space ignored).
fn headings(header: &[Cell], text: &str) -> Vec<usize> {
    let want = normalise(text);
    header
        .iter()
        .enumerate()
        .filter(|(_, c)| normalise(&c.text()) == want)
        .map(|(n, _)| n)
        .collect()
}

fn no_heading(path: &Path, text: &str) -> ApiError {
    file_error(
        path,
        format!("the header row has no column '{text}'; check the template's columns"),
    )
}

fn many_headings(path: &Path, text: &str) -> ApiError {
    file_error(
        path,
        format!("the header row has more than one column '{text}'"),
    )
}

/// The column that the capital letters `text` name. `HSN` and `GST` are headings people use and
/// column letters too, far to the right of any sheet, where every cell reads as blank; so a
/// heading with that text is the column, unless the letters also name another column the header
/// row has, which is refused. Three letters past the header row that are no heading are refused
/// too, since the field would be read as blank on every row.
fn letter_or_heading(path: &Path, header: &[Cell], text: &str) -> Result<usize, ApiError> {
    let letter = letter_index(text);
    let in_header = letter.filter(|n| *n < header.len());
    match headings(header, text).as_slice() {
        [one] => match in_header {
            Some(n) if n != *one => Err(file_error(
                path,
                format!(
                    "'{text}' is both a column letter and the heading of another column; use that \
                     column's letter"
                ),
            )),
            Some(_) | None => Ok(*one),
        },
        [] if in_header.is_none() && text.len() > 2 => Err(no_heading(path, text)),
        [] => letter.ok_or_else(|| file_error(path, format!("'{text}' is not a column letter"))),
        [_, _, ..] => Err(many_headings(path, text)),
    }
}

fn resolve_opt(
    path: &Path,
    header: &[Cell],
    column: Option<&SheetColumn>,
) -> Result<Option<usize>, ApiError> {
    column.map(|c| resolve(path, header, c)).transpose()
}

fn cell(row: &[Cell], col: usize) -> String {
    row.get(col).map_or_else(String::new, Cell::text)
}

fn opt_cell(row: &[Cell], col: Option<usize>) -> String {
    col.map_or_else(String::new, |c| cell(row, c))
}

/// Rupees into paise: digits, optional western or Indian grouping, at most two decimals.
pub(crate) fn parse_amount(text: &str) -> Result<Paise, String> {
    let (int_part, frac) = match text.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (text, None),
    };
    let groups: Vec<&str> = int_part.split(',').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let grouped = match groups.split_first() {
        Some((first, [])) => digits(first),
        Some((first, rest)) => {
            let all = groups.iter().all(|g| digits(g));
            let western = first.len() <= 3 && rest.iter().all(|g| g.len() == 3);
            let indian = first.len() <= 2
                && rest
                    .split_last()
                    .is_some_and(|(last, mid)| last.len() == 3 && mid.iter().all(|g| g.len() == 2));
            all && (western || indian)
        }
        None => false,
    };
    if !grouped {
        return Err(format!(
            "'{text}' is not an amount (digits, optional comma grouping, at most two decimals, \
             no sign; the side goes in the Dr/Cr column)"
        ));
    }
    let paise: i64 = match frac {
        None => 0,
        Some(f) if !f.is_empty() && f.len() <= 2 && f.bytes().all(|b| b.is_ascii_digit()) => {
            let v: i64 = f.parse().map_err(|_| format!("'{text}': bad decimals"))?;
            if f.len() == 1 {
                v.saturating_mul(10)
            } else {
                v
            }
        }
        Some(_) => {
            return Err(format!(
                "'{text}' has more than two decimals or bad decimals; nothing is rounded"
            ));
        }
    };
    let rupees: i64 = int_part
        .replace(',', "")
        .parse()
        .map_err(|_| format!("'{text}' is too large"))?;
    rupees
        .checked_mul(100)
        .and_then(|r| r.checked_add(paise))
        .map(Paise::new)
        .ok_or_else(|| format!("'{text}' is too large"))
}

fn parse_side(text: &str) -> Result<DrCr, String> {
    if text.eq_ignore_ascii_case("dr") {
        Ok(DrCr::Dr)
    } else if text.eq_ignore_ascii_case("cr") {
        Ok(DrCr::Cr)
    } else {
        Err(format!("'{text}' in the Dr/Cr column is neither Dr nor Cr"))
    }
}

fn parse_yes_no(text: &str) -> Result<bool, String> {
    if text.is_empty() || text.eq_ignore_ascii_case("no") {
        Ok(false)
    } else if text.eq_ignore_ascii_case("yes") {
        Ok(true)
    } else {
        Err(format!("'{text}' is neither Yes nor No"))
    }
}

fn parse_date(c: Option<&Cell>) -> Result<Date, String> {
    let text = match c {
        Some(Cell::Date(d)) => return Ok(*d),
        Some(Cell::Text(t)) => t.trim(),
        None => "",
    };
    let parts: Vec<&str> = text.split(['-', '/']).collect();
    let num = |s: &str| {
        s.parse::<u16>()
            .map_err(|_| format!("'{text}' is not a date"))
    };
    let (y, m, d) = match parts.as_slice() {
        [y, m, d] if y.len() == 4 && text.contains('-') => (num(y)?, num(m)?, num(d)?),
        [d, m, y] if y.len() == 4 && d.len() <= 2 => (num(y)?, num(m)?, num(d)?),
        _ => {
            return Err(format!(
                "'{text}' is not a date as YYYY-MM-DD, DD-MM-YYYY or DD/MM/YYYY"
            ));
        }
    };
    let month = u8::try_from(m)
        .ok()
        .and_then(|m| Month::try_from(m).ok())
        .ok_or_else(|| format!("'{text}': no month {m}"))?;
    let day = u8::try_from(d).map_err(|_| format!("'{text}': no day {d}"))?;
    Date::from_calendar_date(i32::from(y), month, day).map_err(|e| format!("'{text}': {e}"))
}

pub(crate) fn parse_bill_type(text: &str) -> Result<BillRefKind, String> {
    match normalise(text).as_str() {
        "new ref" => Ok(BillRefKind::New),
        "agst ref" => Ok(BillRefKind::Against),
        "advance" => Ok(BillRefKind::Advance),
        "on account" => Ok(BillRefKind::OnAccount),
        _ => Err(format!(
            "'{text}' is not a reference type (New Ref, Agst Ref, Advance, On Account)"
        )),
    }
}

fn row_no(n: usize) -> u32 {
    u32::try_from(n.saturating_add(1)).unwrap_or(u32::MAX)
}

fn ledger_by_name<'a>(books: &'a Books, name: &str) -> Option<&'a Ledger> {
    books.masters.ledgers.values().find(|l| l.name == name)
}

/// The resolved columns of a masters sheet.
struct MasterCols {
    name: usize,
    group: usize,
    opening: Option<usize>,
    side: Option<usize>,
    bill: Option<usize>,
    gst: Option<GstCols>,
}

/// The ledger one row of a masters sheet gives, or why the row is not imported.
fn ledger_of_row(
    row: &[Cell],
    cols: &MasterCols,
    books: &Books,
    seen: &[String],
) -> Result<Ledger, String> {
    let name = cell(row, cols.name);
    if name.is_empty() {
        return Err("the Name cell is blank".to_owned());
    }
    if ledger_by_name(books, &name).is_some() || seen.contains(&name) {
        return Err(format!(
            "a ledger '{name}' already exists; it is not altered"
        ));
    }
    let group_name = cell(row, cols.group);
    let group = books
        .masters
        .groups
        .values()
        .find(|g| g.name == group_name)
        .ok_or_else(|| {
            format!("there is no group '{group_name}'; create it first, then import again")
        })?;
    let amount_text = opt_cell(row, cols.opening);
    let amount = if amount_text.is_empty() {
        Paise::ZERO
    } else {
        parse_amount(&amount_text)?
    };
    let side_text = opt_cell(row, cols.side);
    let side = if amount == Paise::ZERO && side_text.is_empty() {
        DrCr::Dr
    } else if side_text.is_empty() {
        return Err("the opening balance has no Dr or Cr".to_owned());
    } else {
        parse_side(&side_text)?
    };
    let bill_wise = parse_yes_no(&opt_cell(row, cols.bill))?;
    let gst = cols
        .gst
        .as_ref()
        .map(|g| ledger_gst(row, g))
        .transpose()?
        .flatten();
    Ok(Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name,
        aliases: Vec::new(),
        group: Some(group.id),
        opening: SignedAmount { amount, side },
        bill_wise: bill_wise.then_some(BillWiseConfig {
            default_credit_days: None,
        }),
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    })
}

fn plan_masters(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &MasterColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let cols = MasterCols {
        name: resolve(path, header, &c.name)?,
        group: resolve(path, header, &c.group)?,
        opening: resolve_opt(path, header, c.opening.as_ref())?,
        side: resolve_opt(path, header, c.opening_side.as_ref())?,
        bill: resolve_opt(path, header, c.bill_wise.as_ref())?,
        gst: resolve_gst(path, header, c.gst.as_ref())?,
    };
    let mut plan = SheetPlan::default();
    let mut seen: Vec<String> = Vec::new();
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if row.iter().all(|c| c.text().is_empty()) {
            continue;
        }
        let at = row_no(n);
        match ledger_of_row(row, &cols, books, &seen) {
            Ok(l) => {
                let held = books.masters.ledgers.values().map(|b| b.name.as_str());
                let names = held.chain(seen.iter().map(String::as_str));
                let notes = [
                    look_alike_note(names, &l.name),
                    no_bank_details_note(&books.masters, l.group),
                ];
                plan.notes
                    .extend(notes.into_iter().flatten().map(|note| SheetException {
                        row: at,
                        reason: format!("ledger '{}': {note}", l.name),
                    }));
                seen.push(l.name.clone());
                plan.ledgers.push((at, l));
            }
            Err(reason) => plan.exceptions.push(SheetException { row: at, reason }),
        }
    }
    Ok(plan)
}

/// The resolved GST columns of a masters sheet.
struct GstCols {
    taxability: usize,
    rate: Option<usize>,
    hsn: Option<usize>,
    nature: Option<usize>,
    reverse_charge: Option<usize>,
}

fn resolve_gst(
    path: &Path,
    header: &[Cell],
    columns: Option<&LedgerGstColumns>,
) -> Result<Option<GstCols>, ApiError> {
    let Some(c) = columns else {
        return Ok(None);
    };
    Ok(Some(GstCols {
        taxability: resolve(path, header, &c.taxability)?,
        rate: resolve_opt(path, header, c.rate.as_ref())?,
        hsn: resolve_opt(path, header, c.hsn.as_ref())?,
        nature: resolve_opt(path, header, c.nature.as_ref())?,
        reverse_charge: resolve_opt(path, header, c.reverse_charge.as_ref())?,
    }))
}

pub(crate) fn parse_taxability(text: &str) -> Result<Taxability, String> {
    match normalise(text).replace('-', " ").as_str() {
        "taxable" => Ok(Taxability::Taxable),
        "exempt" => Ok(Taxability::Exempt),
        "nil rated" => Ok(Taxability::NilRated),
        "non gst" => Ok(Taxability::NonGst),
        _ => Err(format!(
            "'{text}' is not a taxability (Taxable, Exempt, Nil Rated, Non-GST)"
        )),
    }
}

/// A rate in percent: digits with optional decimals, at most 100.
pub(crate) fn parse_percent(text: &str) -> Result<Rate, String> {
    let (int_part, frac) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if int_part.is_empty() || !digits(int_part) || !digits(frac) || text.ends_with('.') {
        return Err(format!("'{text}' is not a rate in percent (digits only)"));
    }
    let value = text
        .parse::<Decimal>()
        .map_err(|_| format!("'{text}' is not a rate in percent"))?;
    if value > Decimal::new(100, 0) {
        return Err(format!("the rate '{text}' is over 100 percent"));
    }
    Ok(Rate(value))
}

pub(crate) fn parse_nature(text: &str) -> Result<NatureOfTransaction, String> {
    let words = normalise(&text.replace('\u{2013}', "-").replace('-', " - "));
    match words.as_str() {
        "system inferred" => Ok(NatureOfTransaction::SystemInferred),
        "exports taxable" => Ok(NatureOfTransaction::ExportsTaxable),
        "exports - lut/bond" => Ok(NatureOfTransaction::ExportsLutBond),
        "sales to sez - taxable" => Ok(NatureOfTransaction::SalesToSezTaxable),
        "sales to sez - lut/bond" => Ok(NatureOfTransaction::SalesToSezLutBond),
        "deemed exports taxable" => Ok(NatureOfTransaction::DeemedExportsTaxable),
        "intrastate deemed exports taxable" => {
            Ok(NatureOfTransaction::IntrastateDeemedExportsTaxable)
        }
        _ => Err(format!(
            "'{text}' is not a nature of transaction the books know"
        )),
    }
}

/// The rate a row's taxability and Rate cell give: a taxable row needs one, any other must have
/// none.
pub(crate) fn taxable_rate(
    taxability: Taxability,
    rate_text: &str,
) -> Result<Option<Rate>, String> {
    match (taxability, rate_text.is_empty()) {
        (Taxability::Taxable, true) => {
            Err("a taxable row needs its rate; it is not guessed".to_owned())
        }
        (Taxability::Taxable, false) => Ok(Some(parse_percent(rate_text)?)),
        (Taxability::Exempt | Taxability::NilRated | Taxability::NonGst, true) => Ok(None),
        (Taxability::Exempt | Taxability::NilRated | Taxability::NonGst, false) => Err(format!(
            "a rate '{rate_text}' is given for a row that is not taxable"
        )),
    }
}

/// The GST details one ledger row gives. `None` when every GST cell is blank; a bad value, or
/// details with a gap (no taxability, a taxable row with no rate), is an error for the row.
fn ledger_gst(row: &[Cell], c: &GstCols) -> Result<Option<GstClassification>, String> {
    let taxability_text = cell(row, c.taxability);
    let rate_text = opt_cell(row, c.rate);
    let hsn_text = opt_cell(row, c.hsn);
    let nature_text = opt_cell(row, c.nature);
    let rc_text = opt_cell(row, c.reverse_charge);
    if taxability_text.is_empty() {
        if rate_text.is_empty()
            && hsn_text.is_empty()
            && nature_text.is_empty()
            && rc_text.is_empty()
        {
            return Ok(None);
        }
        return Err("the row gives GST details but its Taxability cell is blank".to_owned());
    }
    let taxability = parse_taxability(&taxability_text)?;
    let rate_percent = taxable_rate(taxability, &rate_text)?;
    let hsn = if hsn_text.is_empty() {
        None
    } else {
        Some(Hsn::parse(&hsn_text).map_err(|e| format!("HSN/SAC '{hsn_text}': {e}"))?)
    };
    let nature = if nature_text.is_empty() {
        None
    } else {
        Some(parse_nature(&nature_text)?)
    };
    if c.reverse_charge.is_some() && rc_text.is_empty() {
        return Err("the Reverse Charge cell is blank; say Yes or No".to_owned());
    }
    Ok(Some(GstClassification {
        hsn,
        taxability,
        rate_percent,
        nature,
        reverse_charge: parse_yes_no(&rc_text)?,
    }))
}

/// The resolved columns of a transactions sheet.
struct VoucherCols {
    date: usize,
    vtype: usize,
    number: Option<usize>,
    party: Option<usize>,
    ledger: usize,
    amount: usize,
    side: usize,
    narration: Option<usize>,
    bill_type: Option<usize>,
    bill_name: Option<usize>,
    transaction_type: Option<usize>,
    inst_no: Option<usize>,
    inst_date: Option<usize>,
}

/// The transaction types a bank line may name, as the voucher entry screen's Mode lists them.
pub(crate) const TRANSACTION_TYPES: [(&str, InstrumentKind); 7] = [
    ("Cheque", InstrumentKind::Cheque),
    ("NEFT", InstrumentKind::Neft),
    ("RTGS", InstrumentKind::Rtgs),
    ("IMPS", InstrumentKind::Imps),
    ("UPI", InstrumentKind::Upi),
    ("Card", InstrumentKind::Card),
    ("Other", InstrumentKind::Other),
];

/// The bank details of a row's line on `ledger`: required on a bank ledger, refused on any other.
fn bank_of(
    row: &[Cell],
    cols: &VoucherCols,
    ledger: &Ledger,
) -> Result<Option<BankAllocation>, String> {
    let kind = opt_cell(row, cols.transaction_type);
    let number = opt_cell(row, cols.inst_no);
    let date_given = !opt_cell(row, cols.inst_date).is_empty();
    if ledger.bank.is_none() {
        if kind.is_empty() && number.is_empty() && !date_given {
            return Ok(None);
        }
        return Err(format!(
            "{} is not a bank account, so the row's transaction type cannot go on it",
            ledger.name
        ));
    }
    if kind.is_empty() {
        return Err(format!(
            "{} is a bank account: the row needs its transaction type (Cheque, NEFT, RTGS, IMPS, UPI, Card or Other)",
            ledger.name
        ));
    }
    let instrument = TRANSACTION_TYPES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(&kind))
        .map(|(_, k)| *k)
        .ok_or_else(|| {
            format!(
                "'{kind}' is none of the transaction types Cheque, NEFT, RTGS, IMPS, UPI, Card or Other"
            )
        })?;
    let instrument_date = if date_given {
        Some(parse_date(cols.inst_date.and_then(|c| row.get(c)))?)
    } else {
        None
    };
    Ok(Some(BankAllocation {
        instrument,
        instrument_number: (!number.is_empty()).then_some(number),
        instrument_date,
        bank_date: None,
        favouring: None,
    }))
}

fn starts_voucher(row: &[Cell], cols: &VoucherCols) -> bool {
    !cell(row, cols.date).is_empty()
        || !cell(row, cols.vtype).is_empty()
        || !opt_cell(row, cols.number).is_empty()
}

fn line_of(
    row: &[Cell],
    at: u32,
    cols: &VoucherCols,
    books: &Books,
    notes: &mut Vec<SheetException>,
) -> Result<LedgerLine, String> {
    let name = cell(row, cols.ledger);
    let ledger = ledger_by_name(books, &name)
        .ok_or_else(|| format!("there is no ledger '{name}'; import or create it first"))?;
    let amount = SignedAmount {
        amount: parse_amount(&cell(row, cols.amount))?,
        side: parse_side(&cell(row, cols.side))?,
    };
    let bill_type = opt_cell(row, cols.bill_type);
    let bill_name = opt_cell(row, cols.bill_name);
    let bills = if !bill_type.is_empty() || !bill_name.is_empty() {
        if ledger.bill_wise.is_none() {
            return Err(format!(
                "'{name}' does not keep balances bill by bill, so the row's reference cannot go on it"
            ));
        }
        let kind = parse_bill_type(&bill_type)?;
        if bill_name.is_empty() && kind != BillRefKind::OnAccount {
            return Err("the reference has no name".to_owned());
        }
        vec![BillAllocation {
            kind,
            name: bill_name,
            due_date: None,
            credit_days: None,
            amount,
        }]
    } else if ledger.bill_wise.is_some() {
        notes.push(SheetException {
            row: at,
            reason: format!(
                "'{name}' keeps balances bill by bill and the row has no reference: the whole \
                 line is recorded On Account"
            ),
        });
        vec![BillAllocation {
            kind: BillRefKind::OnAccount,
            name: String::new(),
            due_date: None,
            credit_days: None,
            amount,
        }]
    } else {
        Vec::new()
    };
    Ok(LedgerLine {
        rare: ledgerly_model::LineRareFields {
            bank: bank_of(row, cols, ledger)?,
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
        ledger: ledger.id,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
    })
}

fn head_of(row: &[Cell], cols: &VoucherCols, books: &Books) -> Result<Voucher, String> {
    let date = parse_date(row.get(cols.date))?;
    let type_name = cell(row, cols.vtype);
    let vt = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == type_name)
        .ok_or_else(|| format!("there is no voucher type '{type_name}'"))?;
    let party_name = opt_cell(row, cols.party);
    let party = if party_name.is_empty() {
        None
    } else {
        Some(
            ledger_by_name(books, &party_name)
                .ok_or_else(|| format!("there is no party ledger '{party_name}'"))?
                .id,
        )
    };
    let number = opt_cell(row, cols.number);
    Ok(Voucher {
        id: VoucherId(0),
        type_id: vt.id,
        number: (!number.is_empty()).then_some(number.into()),
        rare: ledgerly_model::VoucherRare::new(),
        date,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: opt_cell(row, cols.narration).into(),
        ledger_lines: Vec::new().into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    })
}

fn plan_vouchers(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &VoucherColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let cols = VoucherCols {
        date: resolve(path, header, &c.date)?,
        vtype: resolve(path, header, &c.voucher_type)?,
        number: resolve_opt(path, header, c.number.as_ref())?,
        party: resolve_opt(path, header, c.party.as_ref())?,
        ledger: resolve(path, header, &c.ledger)?,
        amount: resolve(path, header, &c.amount)?,
        side: resolve(path, header, &c.side)?,
        narration: resolve_opt(path, header, c.narration.as_ref())?,
        bill_type: resolve_opt(path, header, c.bill_type.as_ref())?,
        bill_name: resolve_opt(path, header, c.bill_name.as_ref())?,
        transaction_type: resolve_opt(path, header, c.transaction_type.as_ref())?,
        inst_no: resolve_opt(path, header, c.inst_no.as_ref())?,
        inst_date: resolve_opt(path, header, c.inst_date.as_ref())?,
    };
    let mut plan = SheetPlan::default();
    // The voucher being built: its first row, and the voucher or why it is refused.
    let mut current: Option<(u32, Result<Voucher, String>)> = None;
    let finish = |plan: &mut SheetPlan, cur: Option<(u32, Result<Voucher, String>)>| match cur {
        Some((at, Ok(v))) => match reverse_charge_refusal(&v, books) {
            None => plan.vouchers.push((at, v)),
            Some(reason) => plan.exceptions.push(SheetException { row: at, reason }),
        },
        Some((at, Err(reason))) => plan.exceptions.push(SheetException { row: at, reason }),
        None => {}
    };
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if row.iter().all(|c| c.text().is_empty()) {
            continue;
        }
        let at = row_no(n);
        if starts_voucher(row, &cols) {
            finish(&mut plan, current.take());
            current = Some((at, head_of(row, &cols, books)));
        }
        let Some((first, state)) = current.as_mut() else {
            plan.exceptions.push(SheetException {
                row: at,
                reason: "the row has no date, voucher type or number and there is no voucher \
                         above it to belong to"
                    .to_owned(),
            });
            continue;
        };
        if let Ok(v) = state {
            match line_of(row, at, &cols, books, &mut plan.notes) {
                Ok(line) => {
                    v.push_ledger_line(line);
                }
                Err(reason) => {
                    let reason = if at == *first {
                        reason
                    } else {
                        format!("row {at}: {reason}")
                    };
                    *state = Err(reason);
                }
            }
        }
    }
    finish(&mut plan, current.take());
    Ok(plan)
}

/// Why a purchase cannot come in from a sheet: a line's ledger is set "Applicable for Reverse
/// Charge", which marks the purchase reverse charge on the purchase screen
/// (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>, read 2026-11-29), and a sheet
/// row has no column for the mark or for the supply date such a purchase needs. Saved unmarked,
/// it would be taken as the supplier's forward charge.
pub(crate) fn reverse_charge_refusal(v: &Voucher, books: &Books) -> Option<String> {
    let purchase = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .is_some_and(|t| t.base == BaseVoucherKind::Purchase);
    if !purchase {
        return None;
    }
    v.ledger_lines.iter().find_map(|line| {
        let ledger = books.masters.ledgers.get(&line.ledger)?;
        ledger
            .gst
            .as_ref()
            .is_some_and(|g| g.reverse_charge)
            .then(|| {
                format!(
                    "'{}' is set \"Applicable for Reverse Charge\", so this purchase is under \
                     reverse charge, and a sheet row cannot give the mark or the supply date: enter \
                     it on the purchase screen",
                    ledger.name
                )
            })
    })
}

/// Whether no cell of `row` holds anything.
fn blank_row(row: &[Cell]) -> bool {
    row.iter().all(|c| c.text().is_empty())
}

fn group_by_name<'a>(books: &'a Books, name: &str) -> Option<&'a Group> {
    books.masters.groups.values().find(|g| g.name == name)
}

fn plan_groups(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &GroupColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let name_col = resolve(path, header, &c.name)?;
    let under_col = resolve(path, header, &c.under)?;
    let mut plan = SheetPlan::default();
    let mut seen: Vec<String> = Vec::new();
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if blank_row(row) {
            continue;
        }
        let at = row_no(n);
        let result = (|| -> Result<PlannedGroup, String> {
            let name = cell(row, name_col);
            if name.is_empty() {
                return Err("the Name cell is blank".to_owned());
            }
            if group_by_name(books, &name).is_some() || seen.contains(&name) {
                return Err(format!(
                    "a group '{name}' already exists; it is not altered"
                ));
            }
            let under = cell(row, under_col);
            if under.is_empty() {
                return Err("the Under cell is blank".to_owned());
            }
            if normalise(&under) == "primary" {
                return Err(
                    "a primary group needs a nature (asset, liability, income or expense), \
                     which a sheet row does not give; create it in Masters"
                        .to_owned(),
                );
            }
            if group_by_name(books, &under).is_none() && !seen.contains(&under) {
                return Err(format!(
                    "there is no group '{under}'; create it first or put it on an earlier row"
                ));
            }
            Ok(PlannedGroup { name, under })
        })();
        match result {
            Ok(g) => {
                seen.push(g.name.clone());
                plan.groups.push((at, g));
            }
            Err(reason) => plan.exceptions.push(SheetException { row: at, reason }),
        }
    }
    Ok(plan)
}

/// A quantity: digits with at most `decimals` decimals, no sign.
fn parse_qty(text: &str, decimals: u8, unit: &str) -> Result<Qty, String> {
    let (int_part, frac) = match text.split_once('.') {
        Some((i, f)) => (i, f),
        None => (text, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if int_part.is_empty() || !digits(int_part) || !digits(frac) || text.ends_with('.') {
        return Err(format!("'{text}' is not a quantity (digits, no sign)"));
    }
    if frac.len() > usize::from(decimals) {
        return Err(format!(
            "'{text}': the unit {unit} allows {decimals} decimal places; nothing is rounded"
        ));
    }
    text.parse::<Decimal>()
        .map(Qty)
        .map_err(|_| format!("'{text}' is not a quantity"))
}

/// A rate in rupees per unit: an amount, with at most two decimals.
fn parse_rate(text: &str) -> Result<Rate, String> {
    let paise = parse_amount(text)?;
    Ok(Rate(Decimal::new(paise.get(), 2)))
}

/// Quantity times rate, when it is a whole number of paise.
fn line_amount(qty: Qty, rate: Rate) -> Result<Paise, String> {
    let rupees = qty
        .0
        .checked_mul(rate.0)
        .ok_or_else(|| "quantity times rate is too large".to_owned())?;
    let paise = rupees
        .checked_mul(Decimal::ONE_HUNDRED)
        .ok_or_else(|| "quantity times rate is too large".to_owned())?;
    if paise.fract() != Decimal::ZERO {
        return Err(format!(
            "{} x {} is {rupees}, not a whole number of paise; nothing is rounded",
            qty.0, rate.0
        ));
    }
    i64::try_from(paise)
        .map(Paise::new)
        .map_err(|_| "quantity times rate is too large".to_owned())
}

/// The godown a cell names; blank is Main Location.
fn godown_of(books: &Books, name: &str) -> Result<ledgerly_core::GodownId, String> {
    if name.is_empty() {
        return Ok(MAIN_LOCATION);
    }
    books
        .masters
        .godowns
        .values()
        .find(|g| g.name == name)
        .map(|g| g.id)
        .ok_or_else(|| format!("there is no godown '{name}'"))
}

/// The resolved GST columns of a stock items sheet.
struct ItemGstCols {
    hsn: Option<usize>,
    taxability: Option<usize>,
    rate: Option<usize>,
    from: Option<usize>,
    reverse_charge: Option<usize>,
}

/// The resolved columns of a stock items sheet.
struct ItemCols {
    name: usize,
    under: Option<usize>,
    unit: usize,
    qty: Option<usize>,
    rate: Option<usize>,
    godown: Option<usize>,
    gst: ItemGstCols,
}

/// What the GST cells of one stock item row set.
struct ItemGst {
    hsn: Option<Hsn>,
    history: Vec<GstHistory>,
    reverse_charge: bool,
}

/// The GST details one stock item row gives. All cells blank sets none. An HSN/SAC alone is
/// allowed, as the item screen takes one with no rate; any other cell with no taxability, a
/// taxability with no date (an item's rates are dated and the item screen offers no default date),
/// a taxable row with no rate, or a rate on a row that is not taxable is an error for the row.
fn item_gst(row: &[Cell], c: &ItemGstCols) -> Result<ItemGst, String> {
    let taxability_text = opt_cell(row, c.taxability);
    let rate_text = opt_cell(row, c.rate);
    let from_text = opt_cell(row, c.from);
    let rc_text = opt_cell(row, c.reverse_charge);
    let hsn_text = opt_cell(row, c.hsn);
    let hsn = if hsn_text.is_empty() {
        None
    } else {
        Some(Hsn::parse(&hsn_text).map_err(|e| format!("HSN/SAC '{hsn_text}': {e}"))?)
    };
    if taxability_text.is_empty() {
        if rate_text.is_empty() && from_text.is_empty() && rc_text.is_empty() {
            return Ok(ItemGst {
                hsn,
                history: Vec::new(),
                reverse_charge: false,
            });
        }
        return Err("the row gives GST details but its Taxability cell is blank".to_owned());
    }
    let taxability = parse_taxability(&taxability_text)?;
    let rate_percent = taxable_rate(taxability, &rate_text)?;
    if from_text.is_empty() {
        return Err(
            "the Applicable from cell is blank; an item's GST rates are dated and no date is assumed"
                .to_owned(),
        );
    }
    let effective_from = parse_date(c.from.and_then(|i| row.get(i)))?;
    if c.reverse_charge.is_some() && rc_text.is_empty() {
        return Err("the Reverse Charge cell is blank; say Yes or No".to_owned());
    }
    Ok(ItemGst {
        hsn,
        history: vec![GstHistory {
            effective_from,
            taxability,
            rate_percent,
        }],
        reverse_charge: parse_yes_no(&rc_text)?,
    })
}

/// The opening stock one row gives: none without a quantity.
fn item_opening(
    row: &[Cell],
    cols: &ItemCols,
    unit: &Unit,
    books: &Books,
) -> Result<Vec<OpeningStock>, String> {
    let qty_text = opt_cell(row, cols.qty);
    let rate_text = opt_cell(row, cols.rate);
    if qty_text.is_empty() {
        if !rate_text.is_empty() {
            return Err("the row has an opening rate and no opening quantity".to_owned());
        }
        return Ok(Vec::new());
    }
    let qty = parse_qty(&qty_text, unit.decimals, &unit.symbol)?;
    if rate_text.is_empty() {
        return Err("the opening quantity has no rate".to_owned());
    }
    let rate = parse_rate(&rate_text)?;
    line_amount(qty, rate)?;
    Ok(vec![OpeningStock {
        godown: godown_of(books, &opt_cell(row, cols.godown))?,
        batch: None,
        qty,
        rate,
    }])
}

/// The stock group a cell names; blank or Primary is none.
fn item_group(books: &Books, under: &str) -> Result<Option<StockGroupId>, String> {
    if under.is_empty() || normalise(under) == "primary" {
        return Ok(None);
    }
    books
        .masters
        .stock_groups
        .values()
        .find(|g| g.name == under)
        .map(|g| Some(g.id))
        .ok_or_else(|| format!("there is no stock group '{under}'; create it first"))
}

/// The stock item one row of a stock items sheet gives, or why the row is not imported.
fn item_of_row(
    row: &[Cell],
    cols: &ItemCols,
    books: &Books,
    seen: &[String],
) -> Result<StockItem, String> {
    let name = cell(row, cols.name);
    if name.is_empty() {
        return Err("the Name cell is blank".to_owned());
    }
    if books.masters.stock_items.values().any(|i| i.name == name) || seen.contains(&name) {
        return Err(format!(
            "a stock item '{name}' already exists; it is not altered"
        ));
    }
    let group = item_group(books, &opt_cell(row, cols.under))?;
    let symbol = cell(row, cols.unit);
    if symbol.is_empty() {
        return Err("the Unit cell is blank".to_owned());
    }
    let unit = books
        .masters
        .units
        .values()
        .find(|u| u.symbol == symbol)
        .ok_or_else(|| format!("there is no unit '{symbol}'; create it first"))?;
    let opening = item_opening(row, cols, unit, books)?;
    let gst = item_gst(row, &cols.gst)?;
    Ok(StockItem {
        id: StockItemId(0),
        name,
        aliases: Vec::new(),
        group,
        unit: unit.id,
        alt_unit: None,
        hsn: gst.hsn,
        gst_history: gst.history,
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: gst.reverse_charge,
        opening,
        standard_costs: Vec::new(),
        ineligible_itc: None,
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    })
}

fn plan_stock_items(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &StockItemColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let cols = ItemCols {
        name: resolve(path, header, &c.name)?,
        under: resolve_opt(path, header, c.under.as_ref())?,
        unit: resolve(path, header, &c.unit)?,
        qty: resolve_opt(path, header, c.opening_qty.as_ref())?,
        rate: resolve_opt(path, header, c.opening_rate.as_ref())?,
        godown: resolve_opt(path, header, c.godown.as_ref())?,
        gst: ItemGstCols {
            hsn: resolve_opt(path, header, c.hsn.as_ref())?,
            taxability: resolve_opt(path, header, c.taxability.as_ref())?,
            rate: resolve_opt(path, header, c.gst_rate.as_ref())?,
            from: resolve_opt(path, header, c.applicable_from.as_ref())?,
            reverse_charge: resolve_opt(path, header, c.reverse_charge.as_ref())?,
        },
    };
    let mut plan = SheetPlan::default();
    let mut seen: Vec<String> = Vec::new();
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if blank_row(row) {
            continue;
        }
        let at = row_no(n);
        match item_of_row(row, &cols, books, &seen) {
            Ok(item) => {
                seen.push(item.name.clone());
                plan.stock_items.push((at, item));
            }
            Err(reason) => plan.exceptions.push(SheetException { row: at, reason }),
        }
    }
    Ok(plan)
}

/// The resolved columns of an inventory vouchers sheet.
struct InventoryCols {
    head: VoucherCols,
    item: usize,
    quantity: usize,
    rate: usize,
    amount: Option<usize>,
    godown: Option<usize>,
    side: Option<usize>,
}

/// The side a row of a stock journal is on.
fn journal_side(text: &str) -> Result<JournalSide, String> {
    match text.trim().to_lowercase().as_str() {
        "consumption" | "source" => Ok(JournalSide::Source),
        "production" | "destination" => Ok(JournalSide::Destination),
        "" => Err("the Side is blank; say Consumption or Production".to_owned()),
        _ => Err(format!(
            "the Side '{}' is not Consumption or Production",
            text.trim()
        )),
    }
}

/// Whether vouchers of `base` can come from an inventory sheet, or why not; `sided` when it has a
/// Side column.
fn inventory_kind(base: BaseVoucherKind, name: &str, sided: bool) -> Result<(), String> {
    match base {
        BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut => Ok(()),
        BaseVoucherKind::StockJournal if sided => Ok(()),
        BaseVoucherKind::StockJournal => Err(format!(
            "'{name}' is a Stock Journal voucher, and no column says which line is the Source side \
             (Consumption) and which the Destination side (Production); map the Side column"
        )),
        BaseVoucherKind::PhysicalStock => Err(format!(
            "'{name}' is a Physical Stock voucher, which the books cannot record yet"
        )),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Err(format!(
            "'{name}' is not an inventory voucher type (Receipt Note, Delivery Note, Rejection \
             In or Out, Stock Journal); use a transactions template for it"
        )),
    }
}

/// The side of a row, for a voucher that is a stock journal (`journal`) or is not.
fn row_side(
    row: &[Cell],
    cols: &InventoryCols,
    journal: bool,
) -> Result<Option<JournalSide>, String> {
    let text = opt_cell(row, cols.side);
    if journal {
        return journal_side(&text).map(Some);
    }
    if text.is_empty() {
        return Ok(None);
    }
    Err(format!(
        "the Side '{text}' is for a Stock Journal line only; leave it blank"
    ))
}

fn inventory_line(
    row: &[Cell],
    cols: &InventoryCols,
    books: &Books,
    journal: bool,
) -> Result<InventoryLine, String> {
    let name = cell(row, cols.item);
    let item = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == name)
        .ok_or_else(|| format!("there is no stock item '{name}'; import or create it first"))?;
    let side = row_side(row, cols, journal)?;
    if journal && item.batches_enabled {
        return Err(format!(
            "'{name}' is kept in batches, and the sheet has no column for the batch; enter the \
             stock journal here"
        ));
    }
    let unit = books
        .masters
        .units
        .get(&item.unit)
        .ok_or_else(|| format!("the unit of '{name}' is missing from the books"))?;
    let qty = parse_qty(&cell(row, cols.quantity), unit.decimals, &unit.symbol)?;
    let rate = parse_rate(&cell(row, cols.rate))?;
    let amount = line_amount(qty, rate)?;
    let given = opt_cell(row, cols.amount);
    if !given.is_empty() && parse_amount(&given)? != amount {
        return Err(format!(
            "the Amount {given} is not {} x {} = {}",
            qty.0,
            rate.0,
            Decimal::new(amount.get(), 2)
        ));
    }
    let godown = godown_of(books, &opt_cell(row, cols.godown))?;
    Ok(InventoryLine {
        refs: LineRefs {
            side,
            ..LineRefs::default()
        },
        item: item.id,
        qty,
        unit: unit.id,
        rate,
        discount_percent: None,
        amount,
        ledger: None,
        godowns: vec![GodownAllocation {
            godown,
            batch: None,
            qty,
            amount,
        }],
    })
}

/// The kind and the name of a voucher's type.
fn kind_of<'a>(books: &'a Books, v: &Voucher) -> Option<(BaseVoucherKind, &'a str)> {
    let vt = books.masters.voucher_types.get(&v.type_id)?;
    Some((vt.base, vt.name.as_str()))
}

fn plan_inventory(
    path: &Path,
    rows: &Rows,
    header_at: usize,
    c: &InventoryColumns,
    books: &Books,
) -> Result<SheetPlan, ApiError> {
    let header = rows.get(header_at).map_or(&[][..], Vec::as_slice);
    let date = resolve(path, header, &c.date)?;
    let vtype = resolve(path, header, &c.voucher_type)?;
    let item = resolve(path, header, &c.item)?;
    let cols = InventoryCols {
        head: VoucherCols {
            date,
            vtype,
            number: resolve_opt(path, header, c.number.as_ref())?,
            party: resolve_opt(path, header, c.party.as_ref())?,
            // An inventory row has no ledger, amount side or bill: these point at the item
            // column and are never read.
            ledger: item,
            amount: item,
            side: item,
            narration: resolve_opt(path, header, c.narration.as_ref())?,
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        },
        item,
        quantity: resolve(path, header, &c.quantity)?,
        rate: resolve(path, header, &c.rate)?,
        amount: resolve_opt(path, header, c.amount.as_ref())?,
        godown: resolve_opt(path, header, c.godown.as_ref())?,
        side: resolve_opt(path, header, c.side.as_ref())?,
    };
    let mut plan = SheetPlan::default();
    let mut current: Option<(u32, Result<Voucher, String>)> = None;
    let finish = |plan: &mut SheetPlan, cur: Option<(u32, Result<Voucher, String>)>| match cur {
        Some((at, Ok(v))) => plan.vouchers.push((at, v)),
        Some((at, Err(reason))) => plan.exceptions.push(SheetException { row: at, reason }),
        None => {}
    };
    for (n, row) in rows.iter().enumerate().skip(header_at.saturating_add(1)) {
        if blank_row(row) {
            continue;
        }
        let at = row_no(n);
        if starts_voucher(row, &cols.head) {
            finish(&mut plan, current.take());
            let head = head_of(row, &cols.head, books).and_then(|v| {
                let (base, name) = kind_of(books, &v)
                    .ok_or_else(|| "the voucher type is missing from the books".to_owned())?;
                inventory_kind(base, name, cols.side.is_some())?;
                Ok(v)
            });
            current = Some((at, head));
        }
        let Some((first, state)) = current.as_mut() else {
            plan.exceptions.push(SheetException {
                row: at,
                reason: "the row has no date, voucher type or number and there is no voucher \
                         above it to belong to"
                    .to_owned(),
            });
            continue;
        };
        if let Ok(v) = state {
            let journal =
                kind_of(books, v).is_some_and(|(b, _)| b == BaseVoucherKind::StockJournal);
            match inventory_line(row, &cols, books, journal) {
                Ok(line) => v.inventory_lines.push(line),
                Err(reason) => {
                    let reason = if at == *first {
                        reason
                    } else {
                        format!("row {at}: {reason}")
                    };
                    *state = Err(reason);
                }
            }
        }
    }
    finish(&mut plan, current.take());
    Ok(plan)
}

/// Moves the vouchers of `plan` that look like ones in `books` to its repeats. A voucher the sheet
/// numbers is left alone: a number used before is refused when it is posted, and another number is
/// another voucher.
fn set_repeats_aside(plan: &mut SheetPlan, books: &Books) {
    let mut held = Repeats::of(books, |_| true);
    let mut kept = Vec::with_capacity(plan.vouchers.len());
    for (row, voucher) in std::mem::take(&mut plan.vouchers) {
        let like = if voucher.number.is_none() {
            held.take(&voucher, None)
        } else {
            None
        };
        match like {
            Some(id) => plan.repeats.push(SheetRepeat {
                row,
                reason: repeat_reason(books, id),
                voucher,
            }),
            None => kept.push((row, voucher)),
        }
    }
    plan.vouchers = kept;
}

/// The settings that hold saved templates, latest value per name.
fn saved_templates(api: &Api) -> Result<BTreeMap<String, String>, ApiError> {
    let mut out = BTreeMap::new();
    for rec in api.journal()?.iter() {
        if let Event::SettingChanged { key, after, .. } = &rec.event
            && let Some(name) = key.strip_prefix(TEMPLATE_PREFIX)
        {
            if after.is_empty() {
                out.remove(name);
            } else {
                out.insert(name.to_owned(), after.clone());
            }
        }
    }
    Ok(out)
}

impl Api {
    /// What importing `path` through `template` would do, without changing the books: the
    /// Preview Import Summary.
    ///
    /// # Errors
    /// [`ApiError::FileImport`] when the file cannot be read, is not CSV or XLSX, or the header
    /// row lacks a mapped column; the errors of [`Api::books`].
    pub fn preview_sheet_import(
        &self,
        template: &MappingTemplate,
        path: &Path,
    ) -> Result<Outcome<SheetPlan>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let rows = read_sheet(path, template.sheet.as_deref())?;
        let header_at = usize::try_from(template.header_row.saturating_sub(1))
            .map_err(|e| file_error(path, e.to_string()))?;
        if template.header_row == 0 || header_at >= rows.len() {
            return Err(file_error(
                path,
                format!(
                    "the sheet has no row {} to read headers from",
                    template.header_row
                ),
            ));
        }
        let mut plan = match &template.mapping {
            SheetMapping::Masters(c) => plan_masters(path, &rows, header_at, c, &books)?,
            SheetMapping::Transactions(c) => plan_vouchers(path, &rows, header_at, c, &books)?,
            SheetMapping::Groups(c) => plan_groups(path, &rows, header_at, c, &books)?,
            SheetMapping::StockItems(c) => plan_stock_items(path, &rows, header_at, c, &books)?,
            SheetMapping::Inventory(c) => plan_inventory(path, &rows, header_at, c, &books)?,
        };
        set_repeats_aside(&mut plan, &books);
        plan.rows = shown_rows(path, &rows, header_at, &template.mapping, &plan)?;
        Ok(Outcome::Value(plan))
    }

    /// Posts `repeats`, vouchers an import through the template called `template` left out as
    /// look-alikes, because the user says each is a voucher of its own. Only these are posted, so
    /// nothing else in the sheet comes in again.
    ///
    /// # Errors
    /// As [`Api::import_sheet`].
    pub fn bring_in_sheet_repeats(
        &mut self,
        template: &str,
        repeats: Vec<SheetRepeat>,
    ) -> Result<Outcome<SheetImportSummary>, ApiError> {
        self.guard_facility(Facility::Vouchers, Action::Create)?;
        let plan = SheetPlan {
            vouchers: repeats.into_iter().map(|r| (r.row, r.voucher)).collect(),
            ..SheetPlan::default()
        };
        self.run_plan_as_job(template, plan)
    }

    /// Imports `path` through `template`: creates each planned ledger or posts each planned
    /// voucher through the engine, one by one, so a refused one is listed and the rest go in.
    ///
    /// # Errors
    /// As [`Api::preview_sheet_import`]; a store error stops the import with what was posted
    /// before it kept, counted in [`ApiError::ImportStopped`].
    pub fn import_sheet(
        &mut self,
        template: &MappingTemplate,
        path: &Path,
    ) -> Result<Outcome<SheetImportSummary>, ApiError> {
        let plan = match self.preview_sheet_import(template, path)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (facility, what) = match &template.mapping {
            SheetMapping::Masters(_) => (Facility::AccountsMasters, "ledger"),
            SheetMapping::Transactions(_) | SheetMapping::Inventory(_) => {
                (Facility::Vouchers, "voucher")
            }
            SheetMapping::Groups(_) => (Facility::AccountsMasters, "group"),
            SheetMapping::StockItems(_) => (Facility::InventoryMasters, "stock item"),
        };
        // Checked before any row goes in, so a user without the right gets one refusal and an
        // unchanged company rather than a partial import.
        self.guard_facility(facility, Action::Create)?;
        tracing::debug!(what, "sheet import");
        self.run_plan_as_job(&template.name, plan)
    }

    /// Runs `plan` as an import job of the signed-in user, named for the template.
    fn run_plan_as_job(
        &mut self,
        template: &str,
        plan: SheetPlan,
    ) -> Result<Outcome<SheetImportSummary>, ApiError> {
        let saved = self.actor().clone();
        let on_behalf_of = match saved.clone() {
            Actor::User(user) => user,
            Actor::Import { on_behalf_of, .. } | Actor::Assistant { on_behalf_of, .. } => {
                on_behalf_of
            }
        };
        self.set_actor(Actor::Import {
            job: format!("sheet-import '{template}' {}", self.clock_date()),
            on_behalf_of,
        });
        let result = self.run_plan(plan);
        self.set_actor(saved);
        result
    }

    /// Runs `plan` as the actor in force, one object at a time.
    pub(crate) fn run_plan(
        &mut self,
        plan: SheetPlan,
    ) -> Result<Outcome<SheetImportSummary>, ApiError> {
        let mut summary = SheetImportSummary {
            created: 0,
            exceptions: plan.exceptions,
            repeats: plan.repeats,
            notes: plan.notes,
        };
        let mut commands: Vec<(u32, Command)> = Vec::new();
        for (at, i) in plan.stock_items {
            commands.push((at, Command::CreateStockItem(i)));
        }
        for (at, l) in plan.ledgers {
            commands.push((at, Command::CreateLedger(l)));
        }
        for (at, v) in plan.vouchers {
            commands.push((at, Command::PostVoucher(v)));
        }
        let total = plan.groups.len().saturating_add(commands.len());
        let first_voucher = commands
            .iter()
            .find(|(_, c)| matches!(c, Command::PostVoucher(_)))
            .map(|(at, _)| *at);
        let before = self.without_gstin()?;
        self.import_begins(total);
        if let Err(why) = self.run_rows(plan.groups, commands, &mut summary) {
            // Only what stopped it is an error; the rows before it are saved (round s110).
            return Err(stopped(why, summary.created, total, AGAIN));
        }
        if let (Some(row), Some(reason)) = (first_voucher, self.note_without_gstin(before)?) {
            summary.notes.push(SheetException { row, reason });
        }
        summary.exceptions.sort_by_key(|e| e.row);
        Ok(Outcome::Value(summary))
    }

    /// Creates `groups` and then runs `commands`, one by one.
    fn run_rows(
        &mut self,
        groups: Vec<(u32, PlannedGroup)>,
        commands: Vec<(u32, Command)>,
        summary: &mut SheetImportSummary,
    ) -> Result<(), ApiError> {
        for (at, g) in groups {
            self.import_steps();
            let books = match self.books()? {
                Outcome::Value(b) => b,
                Outcome::Unsupported(u) => {
                    summary.exceptions.push(unreadable(at, &u));
                    continue;
                }
            };
            let Some(parent) = group_by_name(&books, &g.under).map(|p| p.id) else {
                summary.exceptions.push(SheetException {
                    row: at,
                    reason: format!("the group '{}' it goes under was not created", g.under),
                });
                continue;
            };
            let group = Group {
                id: GroupId(0),
                name: g.name,
                aliases: Vec::new(),
                parent: Some(parent),
                reserved: None,
                nature: None,
                affects_gross_profit: false,
                ineligible_itc: None,
                tally: None,
            };
            self.run_one(at, Command::CreateGroup(group), summary)?;
        }
        // A voucher has no id yet: the command gives it one ([`crate::taken_ids`]).
        for (at, cmd) in commands {
            self.import_steps();
            self.run_one(at, cmd, summary)?;
        }
        Ok(())
    }

    /// Runs one planned command: counted when it goes in, listed against its row when refused.
    fn run_one(
        &mut self,
        at: u32,
        cmd: Command,
        summary: &mut SheetImportSummary,
    ) -> Result<(), ApiError> {
        match self.execute(cmd) {
            Ok(Outcome::Value(_)) => {
                summary.created = summary.created.saturating_add(1);
                summary.notes.extend(
                    self.take_credit_notes()
                        .into_iter()
                        .chain(self.take_stock_notes())
                        .map(|reason| SheetException { row: at, reason }),
                );
            }
            Ok(Outcome::Unsupported(u)) => summary.exceptions.push(SheetException {
                row: at,
                reason: format!("{}: {}", u.what, u.reason),
            }),
            // A level may refuse one voucher type or a back-dated entry: that row is listed and
            // the others go in.
            Err(ApiError::AccessDenied(reason)) => {
                summary.exceptions.push(SheetException { row: at, reason });
            }
            Err(e) if refuses_one(&e) => {
                // The stock was gone through first; what it noted is of a voucher not taken.
                drop(self.take_stock_notes());
                summary.exceptions.push(SheetException {
                    row: at,
                    reason: e.to_string(),
                });
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// The templates saved in this company, by name.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] when the company uses security control and nobody is signed
    /// in; [`ApiError::Store`] when the log cannot be read.
    pub fn mapping_templates(&self) -> Result<Outcome<Vec<MappingTemplate>>, ApiError> {
        self.guard_signed_in()?;
        let mut out = Vec::new();
        for (name, json) in saved_templates(self)? {
            match serde_json::from_str::<MappingTemplate>(&json) {
                Ok(t) => out.push(t),
                Err(e) => {
                    return Ok(Outcome::unsupported(
                        "mapping templates",
                        format!("the saved template '{name}' cannot be read: {e}"),
                    ));
                }
            }
        }
        Ok(Outcome::Value(out))
    }

    /// Saves `template` in this company under its name, replacing one of the same name. The
    /// change is an audited setting.
    ///
    /// # Errors
    /// The guard errors under security control; [`ApiError::Store`]. A blank name is
    /// `Unsupported`.
    pub fn save_mapping_template(
        &mut self,
        template: &MappingTemplate,
    ) -> Result<Outcome<()>, ApiError> {
        if let Some(refused) = unnamed(template) {
            return Ok(refused);
        }
        let name = template.name.as_str();
        let json = serde_json::to_string(template)
            .map_err(|e| ApiError::Security(format!("the template cannot be saved: {e}")))?;
        let before = saved_templates(self)?.remove(name).unwrap_or_default();
        if before == json {
            return Ok(Outcome::Value(()));
        }
        let event = Event::SettingChanged {
            key: format!("{TEMPLATE_PREFIX}{name}"),
            before,
            after: json,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// Deletes the saved template `name`. Deleting one that is not saved does nothing.
    ///
    /// # Errors
    /// As [`Api::save_mapping_template`].
    pub fn delete_mapping_template(&mut self, name: &str) -> Result<Outcome<()>, ApiError> {
        let Some(before) = saved_templates(self)?.remove(name) else {
            return Ok(Outcome::Value(()));
        };
        let event = Event::SettingChanged {
            key: format!("{TEMPLATE_PREFIX}{name}"),
            before,
            after: String::new(),
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// The templates saved for all companies in the folder `dir`, by name (round s32; see the
    /// module notes). Guarded as [`Api::mapping_templates`].
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`]; [`ApiError::SharedTemplates`] when the file cannot be read
    /// or is not a list of templates.
    pub fn shared_mapping_templates(
        &self,
        dir: &Path,
    ) -> Result<Outcome<Vec<MappingTemplate>>, ApiError> {
        self.guard_signed_in()?;
        Ok(Outcome::Value(read_shared(dir)?.into_values().collect()))
    }

    /// Saves `template` for all companies in the folder `dir`, replacing one of the same name
    /// there; a company's own template of that name is left as it is. Allowed to whoever may
    /// change the company's settings, as a company's template is.
    ///
    /// # Errors
    /// [`ApiError::SignInRequired`] or [`ApiError::AccessDenied`]; [`ApiError::SharedTemplates`]
    /// when the file cannot be read or written. A blank name is `Unsupported`.
    pub fn save_shared_mapping_template(
        &mut self,
        dir: &Path,
        template: &MappingTemplate,
    ) -> Result<Outcome<()>, ApiError> {
        self.guard_facility(Facility::CompanySettings, Action::Alter)?;
        if let Some(refused) = unnamed(template) {
            return Ok(refused);
        }
        let mut saved = read_shared(dir)?;
        saved.insert(template.name.clone(), template.clone());
        write_shared(dir, &saved)?;
        Ok(Outcome::Value(()))
    }

    /// Deletes the template `name` saved for all companies in the folder `dir`. Deleting one
    /// that is not saved does nothing.
    ///
    /// # Errors
    /// As [`Api::save_shared_mapping_template`].
    pub fn delete_shared_mapping_template(
        &mut self,
        dir: &Path,
        name: &str,
    ) -> Result<Outcome<()>, ApiError> {
        self.guard_facility(Facility::CompanySettings, Action::Alter)?;
        let mut saved = read_shared(dir)?;
        if saved.remove(name).is_some() {
            write_shared(dir, &saved)?;
        }
        Ok(Outcome::Value(()))
    }
}
