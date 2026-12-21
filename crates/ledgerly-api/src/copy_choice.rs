//! The marked copies a voucher can print as (round s110): what a print card or a command offers.
//! The marks and the rules they come from are in `ledgerly_print::copies`.

use ledgerly_model::{BaseVoucherKind, Books, Voucher, VoucherStatus};
use ledgerly_print::copies::{CHALLAN_COPIES, CopyLabel, invoice_copies};

/// Each copy `voucher` can be marked as, in the rule's order, with whether it prints when nobody
/// chooses; empty for a voucher whose copies no rule marks.
///
/// One copy of a tax invoice prints as the original (rule 48(1)(a) and (2)(a)). An e-invoice, which
/// rule 48(6) asks for no mark, and a bill of supply print unmarked: this reads the voucher alone,
/// so what printed is in [`ledgerly_print::pdf::PrintedDocument::marks`]. A delivery challan prints all three of rule 55(2)'s copies.
#[must_use]
pub fn copy_choices(books: &Books, voucher: &Voucher) -> Vec<(CopyLabel, bool)> {
    let base = books
        .masters
        .voucher_types
        .get(&voucher.type_id)
        .map(|t| t.base);
    let regular = match voucher.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        // An optional sale prints as a proforma invoice, and a cancelled voucher not at all.
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    if !regular {
        Vec::new()
    } else if base == Some(BaseVoucherKind::Sales) {
        let labels = invoice_copies(books, voucher).iter();
        labels
            .map(|l| (*l, *l == CopyLabel::OriginalForRecipient))
            .collect()
    } else if base == Some(BaseVoucherKind::DeliveryNote) {
        CHALLAN_COPIES.iter().map(|l| (*l, true)).collect()
    } else {
        Vec::new()
    }
}
