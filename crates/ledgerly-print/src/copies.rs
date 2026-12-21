//! The words each copy of a tax invoice or a delivery challan is marked with (round s110).
//!
//! Source: the CGST Rules, 2017, Part A, as amended up to 1 June 2021
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-21):
//! * rule 48(1), goods, "in triplicate": "the original copy being marked as ORIGINAL FOR
//!   RECIPIENT; the duplicate copy being marked as DUPLICATE FOR TRANSPORTER; and the triplicate
//!   copy being marked as TRIPLICATE FOR SUPPLIER";
//! * rule 48(2), services, "in duplicate": ORIGINAL FOR RECIPIENT and DUPLICATE FOR SUPPLIER;
//! * rule 48(6): sub-rules (1) and (2) do not apply to an invoice prepared under sub-rule (4), an
//!   e-invoice, so an invoice with an IRN prints without a mark unless one is chosen. Any other
//!   tax invoice has its copies marked in the rule's order when nothing is chosen: one copy is the
//!   original, a second the duplicate, a third the triplicate. The product's help pages offer a
//!   "Type of Copy" and name no default (help.tallysolutions.com/configure-for-print-export-share/
//!   and /print-documents/, read 2026-12-21);
//! * rule 55(2), the delivery challan, "in triplicate, in case of supply of goods": ORIGINAL FOR
//!   CONSIGNEE, DUPLICATE FOR TRANSPORTER, TRIPLICATE FOR CONSIGNER.

use ledgerly_model::{Books, Voucher};

use crate::setup::setup_error;
use crate::template::PrintError;

/// Whose copy a printed document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyLabel {
    /// Rule 48(1)(a) and 48(2)(a).
    OriginalForRecipient,
    /// Rule 48(1)(b) and 55(2)(b).
    DuplicateForTransporter,
    /// Rule 48(1)(c).
    TriplicateForSupplier,
    /// Rule 48(2)(b): an invoice for services only.
    DuplicateForSupplier,
    /// Rule 55(2)(a).
    OriginalForConsignee,
    /// Rule 55(2)(c).
    TriplicateForConsigner,
}

/// The copies of an invoice for goods.
const GOODS: &[CopyLabel] = &[
    CopyLabel::OriginalForRecipient,
    CopyLabel::DuplicateForTransporter,
    CopyLabel::TriplicateForSupplier,
];

/// The copies of an invoice for services.
const SERVICES: &[CopyLabel] = &[
    CopyLabel::OriginalForRecipient,
    CopyLabel::DuplicateForSupplier,
];

/// The copies of a delivery challan.
pub const CHALLAN_COPIES: &[CopyLabel] = &[
    CopyLabel::OriginalForConsignee,
    CopyLabel::DuplicateForTransporter,
    CopyLabel::TriplicateForConsigner,
];

impl CopyLabel {
    /// The words printed on the copy, as the rule writes them.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::OriginalForRecipient => "ORIGINAL FOR RECIPIENT",
            Self::DuplicateForTransporter => "DUPLICATE FOR TRANSPORTER",
            Self::TriplicateForSupplier => "TRIPLICATE FOR SUPPLIER",
            Self::DuplicateForSupplier => "DUPLICATE FOR SUPPLIER",
            Self::OriginalForConsignee => "ORIGINAL FOR CONSIGNEE",
            Self::TriplicateForConsigner => "TRIPLICATE FOR CONSIGNER",
        }
    }

    /// Who the copy is for, in one word: `recipient`, `transporter`, `supplier`, `consignee` or
    /// `consigner`. Within one document's copies each word names one copy.
    #[must_use]
    pub const fn whose(self) -> &'static str {
        match self {
            Self::OriginalForRecipient => "recipient",
            Self::DuplicateForTransporter => "transporter",
            Self::TriplicateForSupplier | Self::DuplicateForSupplier => "supplier",
            Self::OriginalForConsignee => "consignee",
            Self::TriplicateForConsigner => "consigner",
        }
    }
}

/// The copies a tax invoice can be marked as: rule 48(2)'s two when every item line is a service,
/// rule 48(1)'s three otherwise. A service is an item whose code is a SAC, heading 99 of the
/// scheme of classification of services; an item with no code is taken as goods (its invoice is
/// refused for want of the code before it prints).
#[must_use]
pub fn invoice_copies(books: &Books, voucher: &Voucher) -> &'static [CopyLabel] {
    let service = |item| {
        books
            .masters
            .stock_items
            .get(item)
            .and_then(|i| i.hsn.as_ref())
            .is_some_and(|code| code.as_str().starts_with("99"))
    };
    let lines = &voucher.inventory_lines;
    if !lines.is_empty() && lines.iter().all(|l| service(&l.item)) {
        SERVICES
    } else {
        GOODS
    }
}

/// The chosen copies in the order of `allowed`, each once.
///
/// # Errors
/// [`PrintError::Setup`] for a copy the document does not have; `allowed` is empty for a document
/// no rule marks.
pub(crate) fn chosen(
    asked: &[CopyLabel],
    allowed: &[CopyLabel],
) -> Result<Vec<CopyLabel>, PrintError> {
    if let Some(wrong) = asked.iter().find(|l| !allowed.contains(l)) {
        let have: Vec<&str> = allowed.iter().map(|l| l.words()).collect();
        return Err(setup_error(if have.is_empty() {
            "this document has no marked copies".to_owned()
        } else {
            format!(
                "this document has no copy marked {}; its copies are {}",
                wrong.words(),
                have.join(", ")
            )
        }));
    }
    Ok(allowed
        .iter()
        .copied()
        .filter(|l| asked.contains(l))
        .collect())
}
