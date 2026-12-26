use ledgerly_core::{Date, DrCr, LedgerId, Paise, Period, Qty, Rate, StockItemId, VoucherId};
use ledgerly_gst::recon2b::DifferenceCause;
use ledgerly_model::BaseVoucherKind;
use serde::{Deserialize, Serialize};

/// What the assistant proposes. Proposals are never posted directly: the engine recomputes and a
/// person confirms (spec 6.8, rule A10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Proposal {
    /// A voucher to review.
    VoucherDraft(Box<VoucherDraft>),
    /// A bank line match.
    MatchSuggestion(MatchSuggestion),
    /// A report to run.
    ReportQuery(ReportQuery),
    /// An import column mapping.
    MappingSuggestion(MappingSuggestion),
    /// A cause for a GSTR-2B value difference. It carries no figure: the explanation is a
    /// template filled from the engine's reconciliation each time it is shown.
    ReconExplanation(ReconExplanation),
}

/// A value read or inferred by the assistant, with where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcribed<T> {
    /// The value.
    pub value: T,
    /// Where it came from.
    pub source: SourceRef,
    /// Confidence in per-mille (0..=1000). No floats (rule A3).
    pub confidence_permille: u16,
}

impl<T> Transcribed<T> {
    /// Whether the confidence reaches `threshold_permille` (equal counts). Below it the value is
    /// blank: callers treat it as not read.
    pub fn is_confident(&self, threshold_permille: u16) -> bool {
        self.confidence_permille >= threshold_permille
    }

    /// The same reading with its value in another type.
    pub(crate) fn map<U>(self, f: impl FnOnce(T) -> U) -> Transcribed<U> {
        Transcribed {
            value: f(self.value),
            source: self.source,
            confidence_permille: self.confidence_permille,
        }
    }
}

/// Where a transcribed value came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceRef {
    /// Text the user typed.
    Typed {
        /// Character range in the input.
        start: usize,
        /// End (exclusive).
        end: usize,
    },
    /// A region of a document.
    Document {
        /// SHA-256 of the document, hex.
        doc_hash: String,
        /// Page (1-based).
        page: u32,
        /// Bounding box `[x, y, width, height]` in pixels.
        bbox: [u32; 4],
    },
    /// A bank statement line.
    StatementLine {
        /// Row (1-based).
        row: u32,
    },
    /// Entered or confirmed by the person reviewing the draft (for example the voucher date the
    /// form offers). Not a transcription; recorded as the person's edit.
    Edited,
}

/// A proposed voucher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherDraft {
    /// Suggested voucher kind.
    pub kind: BaseVoucherKind,
    /// Date.
    pub date: Option<Transcribed<Date>>,
    /// Party name as read.
    pub party_name: Option<Transcribed<String>>,
    /// Party resolved against masters, when it exists.
    pub party: Option<LedgerId>,
    /// Supplier invoice number.
    pub invoice_number: Option<Transcribed<String>>,
    /// Supplier GSTIN as read (validated before use).
    pub supplier_gstin: Option<Transcribed<String>>,
    /// Accounting lines.
    pub lines: Vec<DraftLine>,
    /// Item lines.
    pub items: Vec<DraftItem>,
    /// Document total as read; checked against the engine's recomputation.
    pub document_total: Option<Transcribed<Paise>>,
    /// Document tax total as read; checked against the engine's recomputation.
    pub document_tax: Option<Transcribed<Paise>>,
    /// Ledgers the user would need to create (never invented ids).
    pub create_ledgers: Vec<String>,
    /// Narration.
    pub narration: String,
    /// Place of supply exactly as the document prints it (such as `Karnataka (29)`). It is the
    /// supplier's statement, not a decision: the person confirms the place, the engine uses
    /// that. Added in round s112; older drafts read with `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_of_supply: Option<Transcribed<String>>,
    /// Round-off as printed: negative when the document takes it off the total. Read only when
    /// the document prints which way it goes. Added in round s112; older drafts read with `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_off: Option<Transcribed<Paise>>,
    /// How many item rows the reader saw in the document's item table; `None` when it found no
    /// table. More than `items.len()` means a row is on the document but not in `items`, so the
    /// items are incomplete. Added in round s112; older drafts read with `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_rows_seen: Option<u32>,
}

/// A proposed accounting line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftLine {
    /// Ledger name as read or inferred.
    pub ledger_name: Transcribed<String>,
    /// Ledger resolved against masters, when it exists.
    pub ledger: Option<LedgerId>,
    /// Side.
    pub side: DrCr,
    /// Amount.
    pub amount: Transcribed<Paise>,
}

/// A proposed item line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftItem {
    /// Item name as read.
    pub name: Transcribed<String>,
    /// Quantity.
    pub qty: Option<Transcribed<Qty>>,
    /// Rate per unit, rupees.
    pub rate: Option<Transcribed<Rate>>,
    /// Line amount as read: the row's taxable amount, before tax and after its discount.
    pub amount: Option<Transcribed<Paise>>,
    /// HSN or SAC as printed, digits only. Added in round s112, as are the fields below; drafts
    /// stored before read them all as `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hsn: Option<Transcribed<String>>,
    /// Unit as printed (`Nos`, `kg`), not matched to a unit of the company.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Transcribed<String>>,
    /// GST rate in per cent, only where the row prints the whole rate. A row that prints a
    /// central and a State rate has none here: the reader never adds them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gst_rate: Option<Transcribed<Rate>>,
    /// The row's discount as printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount: Option<Transcribed<DraftDiscount>>,
    /// The one stock item whose name or alias is exactly the name read (case and spacing
    /// ignored). `None` when no item or more than one fits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_item: Option<StockItemId>,
}

/// A row's discount, in the form the document prints it. One is never turned into the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftDiscount {
    /// A percentage of the row's value.
    Percent(Rate),
    /// An amount in rupees.
    Amount(Paise),
}

/// A proposed bank match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSuggestion {
    /// Statement row (1-based).
    pub statement_row: u32,
    /// Candidate vouchers, best first.
    pub vouchers: Vec<VoucherId>,
    /// Ledger to post to when no voucher exists.
    pub ledger_name: Option<String>,
    /// Why.
    pub reason: String,
    /// Confidence in per-mille.
    pub confidence_permille: u16,
}

/// A statement line the exact matcher left unclaimed, as the assistant is asked about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankLineQuestion {
    /// Statement row (1-based), as the file numbers it.
    pub row: u32,
    /// The date the bank gives.
    pub date: Date,
    /// The bank's description of the line.
    pub description: String,
    /// The amount, never negative.
    pub amount: Paise,
    /// Money in (true) or money out.
    pub deposit: bool,
}

/// A voucher on the bank ledger with no bank date, that the exact matcher left open: one the
/// assistant may name for a [`BankLineQuestion`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenVoucher {
    /// The voucher.
    pub id: VoucherId,
    /// Voucher date.
    pub date: Date,
    /// The other side of the voucher (its first ledger that is not the bank).
    pub ledger_name: String,
    /// The net amount on the bank ledger, never negative.
    pub amount: Paise,
    /// A debit to the bank (money in, true) or a credit.
    pub deposit: bool,
}

/// The report names a [`ReportQuery`] may give, each one a report the engine runs. The cloud
/// prompt lists them, and `ledgerly_api::Api::ask_books` maps each to its report.
pub const REPORT_NAMES: [&str; 8] = [
    "trial_balance",
    "balance_sheet",
    "profit_and_loss",
    "day_book",
    "receivables",
    "payables",
    "ledger_vouchers",
    "stock_summary",
];

/// The report name a provider gives when no report answers the question (a forecast, say).
pub const UNSUPPORTED_REPORT: &str = "unsupported";

/// A report the user asked for in words. The engine runs it; the answer shows this query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportQuery {
    /// Report name, such as `trial_balance` or `ledger_vouchers`.
    pub report: String,
    /// From date.
    pub from: Option<Date>,
    /// To date.
    pub to: Option<Date>,
    /// Ledger names mentioned.
    pub ledger_names: Vec<String>,
}

/// A proposed column mapping for an import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingSuggestion {
    /// `(source column, target field)` pairs.
    pub columns: Vec<(String, String)>,
    /// Confidence in per-mille.
    pub confidence_permille: u16,
}

/// The assistant's explanation of one 2B record's value difference: which record, and the cause
/// it named. No amount is kept; the figures shown with it are recomputed by the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconExplanation {
    /// The company's GSTIN the 2B file is for.
    pub gstin: String,
    /// The return period the 2B file is for.
    pub period: Period,
    /// The supplier's GSTIN as the 2B file writes it.
    pub supplier_gstin: String,
    /// The document number as the 2B file writes it.
    pub doc_number: String,
    /// The cause the assistant named, one the engine found consistent with the figures.
    pub cause: DifferenceCause,
}

/// Which way a 2B figure differs from the books.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// 2B is higher than the books.
    Higher,
    /// 2B is lower than the books.
    Lower,
    /// Both sides are equal.
    Same,
}

impl Direction {
    /// The direction of a gap (2B less books).
    pub fn of(gap: Paise) -> Direction {
        match gap.get() {
            g if g > 0 => Direction::Higher,
            g if g < 0 => Direction::Lower,
            _ => Direction::Same,
        }
    }

    /// The word the prompt uses.
    pub fn word(self) -> &'static str {
        match self {
            Direction::Higher => "higher",
            Direction::Lower => "lower",
            Direction::Same => "the same",
        }
    }
}

/// What the assistant is asked about a 2B value difference: only the direction of each figure
/// and the causes the engine found consistent with the figures. No amount, GSTIN, name or number
/// is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferenceQuestion {
    /// The taxable value in 2B compared with the books.
    pub taxable: Direction,
    /// The tax in 2B compared with the books.
    pub tax: Direction,
    /// The causes the assistant may name, in the order the prompt lists them.
    pub causes: Vec<DifferenceCause>,
}
