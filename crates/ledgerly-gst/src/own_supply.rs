//! A supply from one of the company's registrations to another, by invoice (round s111).
//!
//! # The law
//!
//! * CGST Act s.25(4) and (5): the registrations of one person, and its establishments in different
//!   States, are distinct persons. Schedule I para 2: a supply between them in the course of
//!   business is a supply even without consideration
//!   (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25). So the one
//!   issues a tax invoice and reports the outward supply, and the other has an inward supply, with
//!   the credit of the tax on the invoice it recorded.
//! * CGST Rules, rule 28 (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>,
//!   read 2026-12-25): the value is (a) the open market value; (b) if that is not available, the
//!   value of supplies of like kind and quality; (c) else by rule 30 (110 per cent of cost) or 31.
//!   First proviso: for goods the recipient will supply on as such, at the supplier's option, 90 per
//!   cent of the price it charges an unrelated customer. Second proviso: "where the recipient is
//!   eligible for full input tax credit, the value declared in the invoice shall be deemed to be
//!   the open market value".
//! * Rule 37(1), first proviso (same page): "the value of supplies made without consideration as
//!   specified in Schedule I ... shall be deemed to have been paid", so the 180-day rule takes no
//!   credit back on such a purchase ([`without_consideration`]). An invoice between two
//!   registrations of one person that charges a price has a consideration: it is under the rule
//!   like any other supplier's, and what is owed on it is read from its bill.
//!
//! The copy of the rules read is of 1 June 2021. Corporate guarantees, for which rule 28 was
//! amended later, are between related persons and are not told apart here.
//!
//! # What is worked out
//!
//! Which of these the value rests on is not in the books, so the supplier's invoice records what
//! the user states ([`Rule28Value`], under [`RULE_28_KEY`]); without it the supply is refused. The
//! value itself is the user's: nothing is valued here. The tax is then that of any invoice. The
//! recipient's purchase, and a credit or debit note on either, need no statement.
//!
//! Refused by name: a delivery note (Rule 55(1)(c) is for goods moved "for reasons other than by
//! way of supply"), a receipt or payment with GST, a supply under reverse charge, and a voucher
//! whose party holds the GSTIN the voucher itself records, which is no supply.

use ledgerly_core::{DrCr, Gstin, LedgerId};
use ledgerly_model::voucher_registration::voucher_name;
use ledgerly_model::{BaseVoucherKind, Company, Masters, ReservedGroup, Voucher, registration_for};

use crate::registration::{own_registration_party, own_supply_reason};
use crate::stray_outward::under_any;

/// The extra field of a sales invoice between two of the company's registrations: what its value
/// rests on ([`Rule28Value::mark`]).
pub const RULE_28_KEY: &str = "gst.rule28_value";

/// What the user states the value of a supply between two of the company's registrations rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule28Value {
    /// The recipient can take full credit, so the value on the invoice is deemed the open market
    /// value (second proviso).
    FullCredit,
    /// The open market value (clause (a)).
    OpenMarket,
    /// The value of supplies of like kind and quality (clause (b)).
    LikeKind,
    /// Ninety per cent of the price the recipient charges (first proviso).
    NinetyPercent,
    /// 110 per cent of cost (clause (c), rule 30).
    Cost,
    /// Reasonable means (clause (c), rule 31).
    Residual,
}

impl Rule28Value {
    /// Every answer, in the order a list offers them.
    pub const ALL: [Self; 6] = [
        Self::FullCredit,
        Self::OpenMarket,
        Self::LikeKind,
        Self::NinetyPercent,
        Self::Cost,
        Self::Residual,
    ];

    /// The word the voucher keeps.
    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            Self::FullCredit => "full_credit",
            Self::OpenMarket => "open_market",
            Self::LikeKind => "like_kind",
            Self::NinetyPercent => "ninety_percent",
            Self::Cost => "cost_110",
            Self::Residual => "residual",
        }
    }

    /// The answer `mark` stands for; `None` for a word this build does not know.
    #[must_use]
    pub fn from_mark(mark: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.mark() == mark)
    }
}

/// Why `v`, whose party is another registration of the company, is not worked out; `None` when it
/// is, and for a voucher with any other party (module docs).
#[must_use]
pub fn own_supply_refusal(v: &Voucher, masters: &Masters, company: &Company) -> Option<String> {
    let party = own_registration_party(v, masters, company)?;
    if registration_for(company, v).is_ok_and(|own| own.gstin == *party) {
        return Some(format!(
            "{} is of GSTIN {party} and its party holds the same GSTIN, which is no supply; choose \
             the GSTIN that supplies, or the party that receives",
            voucher_name(v)
        ));
    }
    let base = masters.voucher_types.get(&v.type_id).map(|t| t.base);
    match base {
        Some(BaseVoucherKind::Sales) if !v.reverse_charge => value_refusal(v, company, party),
        Some(
            BaseVoucherKind::Purchase | BaseVoucherKind::CreditNote | BaseVoucherKind::DebitNote,
        ) if !v.reverse_charge => None,
        Some(
            BaseVoucherKind::Sales
            | BaseVoucherKind::Purchase
            | BaseVoucherKind::CreditNote
            | BaseVoucherKind::DebitNote
            | BaseVoucherKind::Contra
            | BaseVoucherKind::Payment
            | BaseVoucherKind::Receipt
            | BaseVoucherKind::Journal
            | BaseVoucherKind::Memorandum
            | BaseVoucherKind::ReversingJournal
            | BaseVoucherKind::DeliveryNote
            | BaseVoucherKind::ReceiptNote
            | BaseVoucherKind::RejectionIn
            | BaseVoucherKind::RejectionOut
            | BaseVoucherKind::StockJournal
            | BaseVoucherKind::PhysicalStock
            | BaseVoucherKind::SalesOrder
            | BaseVoucherKind::PurchaseOrder,
        )
        | None => Some(own_supply_reason(v, party)),
    }
}

/// Why the value of the invoice `v` to the registration `party` does not stand.
fn value_refusal(v: &Voucher, company: &Company, party: &Gstin) -> Option<String> {
    let name = voucher_name(v);
    let Some(mark) = v.rare.extra.as_map().get(RULE_28_KEY) else {
        return Some(format!(
            "{name} is to {party}, another registration of the company. That is a supply (CGST Act \
             Schedule I para 2), and its value follows rule 28 of the CGST Rules, which the invoice \
             does not say; state on the invoice what the value rests on"
        ));
    };
    let Some(value) = Rule28Value::from_mark(mark) else {
        return Some(format!(
            "{name} is to {party}, another registration of the company, and says its value rests on \
             '{mark}', which this version does not know"
        ));
    };
    let on_composition = company
        .registrations
        .iter()
        .any(|r| r.gstin == *party && r.composition_on(v.date));
    match value {
        // CGST Act s.10(4): a composition taxpayer takes no input credit.
        Rule28Value::FullCredit if on_composition => Some(format!(
            "{name} says that {party} can take full input credit, and it is on composition, which \
             takes none (CGST Act s.10(4)); state another ground for the value"
        )),
        Rule28Value::FullCredit
        | Rule28Value::OpenMarket
        | Rule28Value::LikeKind
        | Rule28Value::NinetyPercent
        | Rule28Value::Cost
        | Rule28Value::Residual => None,
    }
}

/// Whether purchase `v` is a supply without consideration between two registrations of the company
/// (CGST Act Schedule I para 2), which Rule 37(1), first proviso, deems paid: its supplier has the
/// company's PAN under another GSTIN, and the books owe nobody for it, because every credit is on
/// the company's own branch or capital account. A purchase that credits its supplier, a party's
/// ledger, a bill or any other account has a price, or does not say it has none, and is worked out
/// (or refused) as any purchase is.
#[must_use]
pub fn without_consideration(v: &Voucher, masters: &Masters, company: &Company) -> bool {
    let own_account = |id: LedgerId| {
        masters.ledgers.get(&id).is_some_and(|l| {
            l.party.is_none()
                && under_any(
                    masters,
                    l.group,
                    &[
                        ReservedGroup::BranchDivisions,
                        ReservedGroup::CapitalAccount,
                    ],
                )
        })
    };
    let owes_nobody = v
        .ledger_lines
        .iter()
        .filter(|l| l.amount.side == DrCr::Cr && !l.amount.amount.is_zero())
        .all(|l| Some(l.ledger) != v.party && l.bills.is_empty() && own_account(l.ledger));
    owes_nobody && same_person_supplier(v, masters, company)
}

/// Whether the supplier of purchase `v` is the company itself under another GSTIN: the PAN in the
/// GSTIN (its characters 3 to 12) is that of one of the company's registrations. Read by the PAN,
/// as the books of one registration ([`crate::registration::registration_books`]) hold no other.
fn same_person_supplier(v: &Voucher, masters: &Masters, company: &Company) -> bool {
    fn pan(gstin: &Gstin) -> Option<&str> {
        gstin.as_str().get(2..12)
    }
    let Some(party) = masters.party_of_supply(v) else {
        return false;
    };
    let Some(theirs) = party.gstin.as_ref() else {
        return false;
    };
    company
        .registrations
        .iter()
        .any(|own| own.gstin != *theirs && pan(&own.gstin) == pan(theirs))
}
