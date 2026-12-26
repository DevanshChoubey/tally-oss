//! The same bill, or the same file, met before.

use ledgerly_assist::VoucherDraft;
use ledgerly_core::{Date, FinancialYear, LedgerId, Outcome};
use ledgerly_model::{AiActivityKind, AiFeature, BaseVoucherKind, Books, Voucher, VoucherStatus};

use super::{EarlierRead, SameBill};
use crate::ai_drafts::AI_CONFIDENCE_THRESHOLD_PERMILLE;
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::voucher::shown_name;

impl Api {
    /// The latest read of the file with this SHA-256 whose draft still waits or became a voucher
    /// that is in the books. A draft that was rejected, or whose voucher was deleted or cancelled,
    /// is no reason to stop.
    pub(crate) fn earlier_read(&self, input_hash: &str) -> Result<Option<EarlierRead>, ApiError> {
        let entries = self.ai_activity()?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(_) => return Ok(None),
        };
        for entry in entries.iter().rev() {
            let stored = matches!(entry.activity.kind, AiActivityKind::DraftStored { .. })
                && entry.activity.feature == AiFeature::BillReading
                && entry.activity.input_hash == input_hash;
            if !stored {
                continue;
            }
            let decided = entries.iter().find_map(|e| match &e.activity.kind {
                AiActivityKind::DraftAccepted { draft, voucher, .. } if *draft == entry.seq => {
                    Some(*voucher)
                }
                AiActivityKind::DraftRejected { draft, .. } if *draft == entry.seq => Some(None),
                AiActivityKind::DraftAccepted { .. }
                | AiActivityKind::DraftRejected { .. }
                | AiActivityKind::DraftStored { .. }
                | AiActivityKind::Answered { .. }
                | AiActivityKind::ReadFailed { .. }
                | AiActivityKind::CloudConsent { .. }
                | AiActivityKind::NotRun { .. } => None,
            });
            let voucher = match decided {
                None => None,
                Some(became) => {
                    let kept = became
                        .and_then(|id| books.vouchers.get(&id))
                        .filter(|v| v.status != VoucherStatus::Cancelled);
                    let Some(v) = kept else { continue };
                    Some(same_bill(books, v))
                }
            };
            return Ok(Some(EarlierRead {
                draft: entry.seq,
                label: entry.activity.input_label.clone(),
                at: entry.at,
                voucher,
            }));
        }
        Ok(None)
    }
}

/// An invoice number as two documents are compared: letters and digits, in one case.
fn number_key(number: &str) -> String {
    number
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// The purchases in the books with the draft's supplier and invoice number, in the financial year
/// of its date.
pub(super) fn same_bills(books: &Books, draft: &VoucherDraft) -> Vec<SameBill> {
    let mut gstins: Vec<String> = draft
        .supplier_gstin
        .iter()
        .filter(|g| g.is_confident(AI_CONFIDENCE_THRESHOLD_PERMILLE))
        .map(|g| g.value.trim().to_ascii_uppercase())
        .collect();
    gstins.extend(gstins_of(books, draft.party));
    Sought {
        number: draft.invoice_number.as_ref().map(|n| n.value.as_str()),
        date: draft.date.as_ref().map(|d| d.value),
        party: draft.party,
        gstins,
    }
    .among(books)
}

/// The bill looked for among the purchases in the books.
pub(super) struct Sought<'a> {
    pub(super) number: Option<&'a str>,
    /// The bill's date; without one it is compared with every year and the person decides.
    pub(super) date: Option<Date>,
    pub(super) party: Option<LedgerId>,
    pub(super) gstins: Vec<String>,
}

impl Sought<'_> {
    pub(super) fn among(&self, books: &Books) -> Vec<SameBill> {
        let Some(number) = self.number.map(number_key).filter(|n| !n.is_empty()) else {
            return Vec::new();
        };
        let year = |date: Date| FinancialYear::containing(date).ok();
        let sought = self.date.and_then(year);
        books
            .vouchers
            .values()
            .filter(|v| match v.status {
                VoucherStatus::Cancelled => false,
                VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => true,
            })
            .filter(|v| {
                books
                    .masters
                    .voucher_types
                    .get(&v.type_id)
                    .is_some_and(|t| t.base == BaseVoucherKind::Purchase)
            })
            .filter(|v| {
                v.reference
                    .as_deref()
                    .is_some_and(|r| number_key(r) == number)
            })
            .filter(|v| sought.is_none() || year(v.reference_date.unwrap_or(v.date)) == sought)
            .filter(|v| {
                (v.party.is_some() && v.party == self.party)
                    || gstins_of(books, v.party)
                        .iter()
                        .any(|g| self.gstins.contains(g))
            })
            .map(|v| same_bill(books, v))
            .collect()
    }
}

fn same_bill(books: &Books, v: &Voucher) -> SameBill {
    SameBill {
        voucher: v.id,
        name: shown_name(books, v.id),
        date: v.date,
    }
}

pub(super) fn gstins_of(books: &Books, party: Option<LedgerId>) -> Vec<String> {
    party
        .and_then(|id| books.masters.ledgers.get(&id))
        .and_then(|l| l.party.as_ref())
        .map_or_else(Vec::new, |p| p.gstins().map(ToString::to_string).collect())
}
