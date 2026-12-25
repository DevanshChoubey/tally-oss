//! Printing the receipt voucher and the refund voucher of an advance (round s111).
//!
//! The product prints them from the receipt and the payment when the user asks: "Set Print GST Advance
//! Payment to Yes" and "set Print Refund Voucher to Yes"
//! (<https://help.tallysolutions.com/advances-received/>, read 2026-12-25). So does
//! [`PrintSetup::advance_voucher`]; without it both print as the accounting vouchers they are. The
//! facts are [`ledgerly_gst::advance_voucher`]'s and the particulars of rules 50 and 51 of the CGST
//! Rules are in `ledgerly_print`.

use ledgerly_core::{DrCr, LedgerId, Outcome, Rate};
use ledgerly_gst::advance_voucher::{
    AdvanceCharge, AdvanceDocument, receipt_document, refund_document,
};
use ledgerly_gst::pack::load_pack;
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Voucher, registrations_for};
use ledgerly_print::pdf::{AdvanceHead, AdvanceVoucher, PrintedDocument, render_advance_pages};
use ledgerly_print::setup::PrintSetup;
use ledgerly_print::template::PrintError;

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::BUNDLED_RATE_PACK;

/// Which of the two vouchers of an advance a voucher can print as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceVoucherKind {
    /// A receipt that takes an advance: a receipt voucher (rule 50).
    Receipt,
    /// A payment set against an advance: a refund voucher (rule 51).
    Refund,
}

fn base_of(books: &Books, v: &Voucher) -> Option<BaseVoucherKind> {
    books.masters.voucher_types.get(&v.type_id).map(|t| t.base)
}

/// Whether `v` opens an advance: of `named` when given, else any.
fn takes_advance(v: &Voucher, named: Option<(LedgerId, &str)>) -> bool {
    v.ledger_lines.iter().any(|line| {
        line.bills.iter().any(|b| {
            b.kind == BillRefKind::Advance
                && named.is_none_or(|(ledger, name)| ledger == line.ledger && *b.name == *name)
        })
    })
}

/// The GST voucher of an advance that `v` can print as, so a print card can offer it; `None` when it
/// takes or refunds none, or the company has no GST registration. Whether every particular is
/// recorded is said when it prints.
#[must_use]
pub fn advance_voucher_choice(books: &Books, v: &Voucher) -> Option<AdvanceVoucherKind> {
    if !books.company.features.gst || books.company.registrations.is_empty() {
        return None;
    }
    let base = base_of(books, v)?;
    if base == BaseVoucherKind::Receipt {
        return takes_advance(v, None).then_some(AdvanceVoucherKind::Receipt);
    }
    if base != BaseVoucherKind::Payment {
        return None;
    }
    let against: Vec<(LedgerId, &str)> = v
        .ledger_lines
        .iter()
        .flat_map(|l| l.bills.iter().map(move |b| (l.ledger, b)))
        .filter(|(_, b)| b.kind == BillRefKind::Against && b.amount.side == DrCr::Dr)
        .map(|(ledger, b)| (ledger, &*b.name))
        .collect();
    if against.is_empty() {
        return None;
    }
    let refunds = books
        .vouchers
        .values()
        .filter(|r| base_of(books, r) == Some(BaseVoucherKind::Receipt))
        .any(|r| against.iter().any(|named| takes_advance(r, Some(*named))));
    refunds.then_some(AdvanceVoucherKind::Refund)
}

/// The rate and tax of each head of `facts`: the integrated tax of an inter-State supply, else the
/// central tax with the State's or the union territory's.
fn heads(facts: &AdvanceDocument) -> Vec<AdvanceHead> {
    let Some(rates) = facts.rates else {
        return Vec::new();
    };
    if facts.inter {
        return vec![AdvanceHead {
            name: "IGST",
            rate: Rate(rates.integrated),
            tax: facts.tax.integrated,
        }];
    }
    vec![
        AdvanceHead {
            name: "CGST",
            rate: Rate(rates.central),
            tax: facts.tax.central,
        },
        AdvanceHead {
            name: if facts.place.is_utgst_territory() {
                "UTGST"
            } else {
                "SGST"
            },
            rate: Rate(rates.state_ut),
            tax: facts.tax.state_ut,
        },
    ]
}

/// Why no tax is on the voucher, when none is.
fn untaxed(charge: AdvanceCharge) -> Option<&'static str> {
    match charge {
        AdvanceCharge::Taxed => None,
        AdvanceCharge::Goods => Some(
            "No tax is charged on an advance for goods: it is payable at the time of supply \
             (Notification No. 66/2017-Central Tax).",
        ),
        AdvanceCharge::NotTaxable => {
            Some("Rate of tax: none. The supply is exempt or not taxable, and no tax is charged.")
        }
    }
}

/// The facts of the voucher `v` prints as, or why it does not.
fn facts_of(books: &Books, v: &Voucher) -> Result<Result<AdvanceDocument, String>, ApiError> {
    let own = match registrations_for(&books.company, v) {
        Ok(own) => own.first().filter(|r| r.effective_from <= v.date),
        Err(e) => return Ok(Err(e.to_string())),
    };
    let Some(own) = own.filter(|_| books.company.features.gst) else {
        return Ok(Err(
            "the company has no GST registration in force on its date, and only a registered person \
             issues a receipt or refund voucher (CGST Act s.31(3)(d) and (e))"
                .to_owned(),
        ));
    };
    let pack = load_pack(BUNDLED_RATE_PACK)?;
    let found = match base_of(books, v) {
        Some(BaseVoucherKind::Receipt) => receipt_document(books, &own.gstin, &pack, v.id),
        Some(BaseVoucherKind::Payment) => refund_document(books, &own.gstin, &pack, v.id),
        Some(_) | None => {
            return Ok(Err(
                "only a receipt that takes an advance, and a payment that refunds one, print as the \
                 GST voucher of an advance"
                    .to_owned(),
            ));
        }
    };
    Ok(match found {
        Ok(Outcome::Value(facts)) => Ok(facts),
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => Err(e.to_string()),
    })
}

impl Api {
    /// Renders receipt `v` as the receipt voucher of its advance, or payment `v` as a refund
    /// voucher, with the company's own printed matter.
    pub(crate) fn render_advance_voucher(
        &self,
        books: &Books,
        v: &Voucher,
        setup: &PrintSetup,
    ) -> Result<Result<PrintedDocument, PrintError>, ApiError> {
        let refuse = |reason| Ok(Err(PrintError::Unsupported { reason }));
        let facts = match facts_of(books, v)? {
            Ok(facts) => facts,
            Err(reason) => return refuse(reason),
        };
        let own = match self.letterhead(books, false)? {
            Ok(own) => own,
            Err(reason) => return refuse(reason),
        };
        let refund_of = if facts.receipt == v.id {
            None
        } else {
            let receipt = books.vouchers.get(&facts.receipt);
            let Some((number, date)) = receipt.and_then(|r| Some((r.number.as_deref()?, r.date)))
            else {
                return refuse(
                    "the receipt of the advance has no number, and rule 51(e) of the CGST Rules asks \
                     for the number of the receipt voucher"
                        .to_owned(),
                );
            };
            Some((number, date))
        };
        let heads = heads(&facts);
        let page = AdvanceVoucher {
            refund_of,
            party: facts.party,
            amount: facts.amount,
            description: &facts.description,
            place: facts.place,
            heads: &heads,
            untaxed: untaxed(facts.charge),
        };
        Ok(render_advance_pages(v, books, &page, &own, setup))
    }
}
