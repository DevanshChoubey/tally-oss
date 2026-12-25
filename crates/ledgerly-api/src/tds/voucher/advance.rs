//! TDS on an advance payment (round s98).
//!
//! A payment that debits a deductee party with an Advance reference is a sum paid before any bill
//! credits it. Both Acts deduct "at the time of credit ... or at the time of payment ...,
//! whichever is earlier" (1961 s.194C(1), s.194J(1); 2025 s.393(1)(c); the sections' pages on
//! `wm.incometaxindia.gov.in`), so the payment is where the tax on that sum falls. The product's
//! help shows the advance voucher with the party in Particulars and the TDS tax ledger calculated
//! (`help.tallysolutions.com/tally/tds-on-advance-payments/`); it does not say how the later bill
//! is treated, which this module works out from the Acts' words (the sum is taxed once).
//!
//! What a payment needs to be worked: one party line with Advance references (and, besides them,
//! only Against references), one cash or bank line credited, and the nature of payment the user
//! chose for the advance, kept under [`ADVANCE_TDS_KEY`]. The party stays debited with the
//! advance; the cash or bank line is credited with the advance less the tax, the TDS duty ledger
//! with the tax. Rates, thresholds, PAN and certificate rules are those of `deduct_tds`; the
//! sums of the year it counts include the advance once.
//!
//! An advance with GST in it is worked on the amount without that GST when the user gives the GST
//! that the agreement (or the proforma it was asked for on) shows separately (round s111; the
//! `gst` module has the source and what it does to the bill).
//!
//! Where no source settles a case the payment is refused naming itself: an advance that includes
//! GST not shown separately, or GST on goods, a party outside India, an advance for goods that takes the year past Rs 50 lakh, a nature
//! other than contractors, commission, professional fees, technical fees, director remuneration
//! and goods, a payment with other debit lines.

use std::collections::BTreeMap;

use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, Unsupported};
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Voucher};
use ledgerly_tds::{TdsNature, TdsWorking};
use serde::{Deserialize, Serialize};

use super::several::{ItemLines, has_marked_items, item_lines};
use super::{
    Residence, TdsShape, books_or, foreign_currency_refusal, residence, tds_shape, unsupported,
};
use crate::error::ApiError;
use crate::facade::Api;
use crate::tds::masters::TdsLedgerRole;

/// `Voucher::extra` key of what the user said about an advance payment (JSON of
/// [`AdvanceTds`]).
pub const ADVANCE_TDS_KEY: &str = "tds.advance";

/// What the user says about an advance payment: its nature of payment, and whether the amount
/// paid includes GST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvanceTds {
    /// The nature of payment the advance is for.
    pub nature: TdsNature,
    /// Whether the amount of the advance includes GST.
    pub includes_gst: bool,
}

impl AdvanceTds {
    /// Reads the text kept under [`ADVANCE_TDS_KEY`]; `Err` holds what could not be read.
    ///
    /// # Errors
    /// The reader's message when `text` is not the JSON of an [`AdvanceTds`].
    pub fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// The text to keep under [`ADVANCE_TDS_KEY`] with `gst`, the GST in the advance that the
    /// agreement shows separately ([`stored_advance_gst`] reads it back). It is kept beside the
    /// answers, so a payment saved before round s111 reads as one with no such figure.
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] when the value cannot be written.
    pub fn to_text_with_gst(&self, gst: Option<Paise>) -> Result<String, ApiError> {
        let answers = WithGst {
            answers: *self,
            gst: gst.filter(|_| self.includes_gst),
        };
        serde_json::to_string(&answers).map_err(|e| ApiError::BadSetting {
            key: ADVANCE_TDS_KEY.to_owned(),
            value: e.to_string(),
        })
    }

    /// The text to keep under [`ADVANCE_TDS_KEY`].
    ///
    /// # Errors
    /// [`ApiError::BadSetting`] when the value cannot be written.
    pub fn to_text(&self) -> Result<String, ApiError> {
        serde_json::to_string(self).map_err(|e| ApiError::BadSetting {
            key: ADVANCE_TDS_KEY.to_owned(),
            value: e.to_string(),
        })
    }
}

/// What the user said about the advance payment `voucher`, if anything; `Err` holds the text that
/// could not be read.
#[must_use]
pub fn stored_advance_tds(voucher: &Voucher) -> Option<Result<AdvanceTds, String>> {
    voucher
        .rare
        .extra
        .get(ADVANCE_TDS_KEY)
        .map(|s| AdvanceTds::parse(s))
}

/// The answers with the GST beside them, as they are kept.
#[derive(Serialize, Deserialize)]
struct WithGst {
    #[serde(flatten)]
    answers: AdvanceTds,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gst: Option<Paise>,
}

/// The GST in the advance payment `voucher` that its agreement shows separately, when the user
/// said the amount includes GST and gave it.
#[must_use]
pub fn stored_advance_gst(voucher: &Voucher) -> Option<Paise> {
    let text = voucher.rare.extra.get(ADVANCE_TDS_KEY)?;
    let kept: WithGst = serde_json::from_str(text).ok()?;
    kept.gst.filter(|_| kept.answers.includes_gst)
}

/// How a voucher is named in a refusal: its number, else its id, else "this payment".
pub(super) fn voucher_name(v: &Voucher) -> String {
    match (v.number.as_deref(), v.id.0) {
        (Some(number), _) => number.to_owned(),
        (None, 0) => "this payment".to_owned(),
        (None, id) => format!("id {id}"),
    }
}

/// The debit lines of `v` on deductee ledgers that carry an Advance reference: each line's
/// position and the sum of its Advance references.
pub(super) fn advance_parts(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Vec<(usize, Paise)>, ApiError> {
    let mut out = Vec::new();
    for (i, line) in v.ledger_lines.iter().enumerate() {
        let deductee = matches!(
            roles.get(&line.ledger),
            Some(TdsLedgerRole::Deductee { .. })
        );
        if !deductee || line.amount.side != DrCr::Dr {
            continue;
        }
        let mut sum = Paise::ZERO;
        for b in &line.bills {
            if b.kind == BillRefKind::Advance && b.amount.side == DrCr::Dr {
                sum = sum
                    .checked_add(b.amount.amount)
                    .map_err(ledgerly_tds::TdsError::from)?;
            }
        }
        if !sum.is_zero() {
            out.push((i, sum));
        }
    }
    Ok(out)
}

/// Whether `v` is a payment voucher.
fn is_payment(books: &Books, v: &Voucher) -> bool {
    books.masters.voucher_types.get(&v.type_id).map(|t| t.base) == Some(BaseVoucherKind::Payment)
}

/// The nature and the sum of the advance `v` pays to `party`, without the GST its agreement shows
/// separately, when `v` is a payment the user chose a nature for.
pub(super) fn advance_amount(
    books: &Books,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    v: &Voucher,
    party: LedgerId,
) -> Result<Option<(TdsNature, Paise)>, ApiError> {
    let Some(Ok(details)) = stored_advance_tds(v) else {
        return Ok(None);
    };
    if !is_payment(books, v) {
        return Ok(None);
    }
    let mut total = Paise::ZERO;
    for (i, amount) in advance_parts(v, roles)? {
        if v.ledger_lines.get(i).is_some_and(|l| l.ledger == party) {
            total = total
                .checked_add(amount)
                .map_err(ledgerly_tds::TdsError::from)?;
        }
    }
    if total.is_zero() {
        return Ok(None);
    }
    let sum = total
        .checked_sub(stored_advance_gst(v).unwrap_or(Paise::ZERO))
        .map_err(ledgerly_tds::TdsError::from)?;
    Ok(Some((details.nature, sum)))
}

/// The natures an advance is worked for, as a refusal names them.
pub(super) const ADVANCE_NATURES: &str = "contractors, commission, professional fees, technical \
     fees, director remuneration and, while the year's purchases stay within Rs 50 lakh, goods";

/// Whether an advance can be worked for `nature`: those whose threshold the working tests on
/// the whole sum, and the purchase of goods, which [`goods_advance_refusal`] stops once tax is
/// due on it. The others (interest, benefits and perquisites, virtual digital assets) have a
/// payer rule, a limit or a base the advance's timing is not worked out for.
fn nature_supported(nature: TdsNature) -> bool {
    match nature {
        TdsNature::Contractor
        | TdsNature::Commission
        | TdsNature::ProfessionalFees
        | TdsNature::TechnicalFees
        | TdsNature::DirectorRemuneration
        | TdsNature::PurchaseOfGoods => true,
        TdsNature::Perquisite
        | TdsNature::VirtualDigitalAsset
        | TdsNature::Interest
        | TdsNature::RentMachinery
        | TdsNature::RentLandBuilding => false,
    }
}

/// The refusal of an advance for goods that `worked` takes tax on: the tax is only on what the
/// year's purchases exceed Rs 50 lakh by, so a bill set against the advance would be paid partly
/// by a taxed and partly by an untaxed sum, which the books do not tell apart. `None` for any
/// other voucher and for an advance no tax is due on.
pub(super) fn goods_advance_refusal(
    v: &Voucher,
    shape: &TdsShape,
    worked: &[TdsWorking],
) -> Option<Unsupported> {
    shape.bank?;
    let w = worked
        .iter()
        .find(|w| w.nature == TdsNature::PurchaseOfGoods && !w.total_tax.is_zero())?;
    Some(Unsupported {
        what: format!(
            "TDS on an advance for goods above Rs 50 lakh ({})",
            voucher_name(v)
        ),
        reason: format!(
            "With this advance the year's purchases from the party come to {}, above Rs 50 lakh, \
             so tax is due on the part above it, and an advance taxed in part is not worked out. \
             Enter the party's bill first and pay against it, or pay in advance only what keeps \
             the year within Rs 50 lakh.",
            w.year_total.to_rupees()
        ),
    })
}

/// The user's answers for the advance, or the refusal that says what to do.
fn answers(v: &Voucher) -> Option<Outcome<AdvanceTds>> {
    let name = voucher_name(v);
    let text = v.rare.extra.get(ADVANCE_TDS_KEY)?;
    let Ok(details) = AdvanceTds::parse(text) else {
        return Some(Outcome::unsupported(
            format!("TDS on an advance payment ({name})"),
            "The nature of payment saved with this advance cannot be read. Choose it again.",
        ));
    };
    if details.includes_gst {
        let what = format!("TDS on an advance that includes GST ({name})");
        if details.nature == TdsNature::PurchaseOfGoods {
            return Some(Outcome::unsupported(
                what,
                "Tax on goods paid for before the bill is on the whole amount, the GST included, \
                 and tax at the bill is on the amount without it, so how much of the bill such an \
                 advance covers is not settled. Pay the advance without the GST, or enter the \
                 party's bill first and pay against it.",
            ));
        }
        if stored_advance_gst(v).is_none() {
            return Some(Outcome::unsupported(
                what,
                "The GST is left out of the tax only when the agreement with the party (or the \
                 proforma) shows it separately, and that figure is not given, so no tax is worked \
                 out. Give the GST on the payment (Alt+J), or enter the party's bill first and pay \
                 against it.",
            ));
        }
    }
    if !nature_supported(details.nature) {
        return Some(Outcome::unsupported(
            format!("TDS on an advance for {} ({name})", details.nature.label()),
            format!(
                "Tax on an advance is worked only for {ADVANCE_NATURES}. Enter the party's bill \
                 first, then pay against it."
            ),
        ));
    }
    Some(Outcome::Value(details))
}

/// The party line of an advance payment and the sum of its Advance references, when the line
/// holds nothing else but Against references.
fn party_part(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Outcome<Option<(usize, Paise)>>, ApiError> {
    let parts = advance_parts(v, roles)?;
    let name = voucher_name(v);
    let [(party_index, base)] = parts[..] else {
        if parts.is_empty() {
            return Ok(Outcome::Value(None));
        }
        return unsupported(
            &format!("TDS on several advances in one payment ({name})"),
            "Enter one payment for each party.",
        );
    };
    let Some(line) = v.ledger_lines.get(party_index) else {
        return unsupported(
            &format!("TDS on an advance payment ({name})"),
            "The party line is missing.",
        );
    };
    let only_references = line
        .bills
        .iter()
        .all(|b| b.kind == BillRefKind::Advance || b.kind == BillRefKind::Against);
    if !only_references || line.bills.iter().any(|b| b.amount.side != DrCr::Dr) {
        return unsupported(
            &format!("TDS on an advance payment ({name})"),
            "The party's line holds references other than Advance and Against. Enter the \
             advance on its own payment.",
        );
    }
    Ok(Outcome::Value(Some((party_index, base))))
}

/// The one cash or bank line an advance payment credits: its position and ledger.
fn bank_line(
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
    party_index: usize,
) -> Outcome<(usize, LedgerId)> {
    let name = voucher_name(v);
    let mut others = Vec::new();
    for (i, line) in v.ledger_lines.iter().enumerate() {
        if i != party_index && !matches!(roles.get(&line.ledger), Some(TdsLedgerRole::Duty { .. }))
        {
            others.push((i, line));
        }
    }
    let [(index, line)] = others[..] else {
        return Outcome::unsupported(
            format!("TDS on an advance payment ({name})"),
            "The payment needs exactly one cash or bank ledger credited besides the party. Enter \
             the advance on its own payment.",
        );
    };
    if line.amount.side != DrCr::Cr || !line.bills.is_empty() || !line.cost.is_empty() {
        return Outcome::unsupported(
            format!("TDS on an advance payment ({name})"),
            "The cash or bank line must be credited, with no bill references or cost centres.",
        );
    }
    Outcome::Value((index, line.ledger))
}

/// The advance shape of `v` when it is a payment that pays a deductee in advance and the user
/// chose its nature; `Value(None)` when it is not (a payment with no answer from the user is left
/// to the older rule in `pays_a_deductee_in_advance`).
pub(super) fn advance_shape(
    books: &Books,
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Outcome<Option<TdsShape>>, ApiError> {
    let (party_index, base) = match party_part(v, roles)? {
        Outcome::Value(Some(p)) => p,
        Outcome::Value(None) => return Ok(Outcome::Value(None)),
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if !is_payment(books, v) {
        return Ok(Outcome::Value(None));
    }
    let details = match answers(v) {
        None => return Ok(Outcome::Value(None)),
        Some(Outcome::Value(d)) => d,
        Some(Outcome::Unsupported(u)) => return Ok(Outcome::Unsupported(u)),
    };
    let Some(party) = v.ledger_lines.get(party_index).map(|l| l.ledger) else {
        return unsupported("TDS on an advance payment", "The party line is missing.");
    };
    let name = voucher_name(v);
    let base = match super::gst::without_gst(v, party_index, base)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    match residence(books, party) {
        Residence::India => {}
        Residence::Outside | Residence::Unlisted(_) => {
            return unsupported(
                &format!("TDS on an advance to a party outside India ({name})"),
                "Tax on an advance is worked for a party in India only. Check the party's \
                 address, or enter the party's bill first and pay against it.",
            );
        }
    }
    if !v.rare.forex.is_empty() {
        return foreign_currency_refusal(false);
    }
    let (bank_index, bank) = match bank_line(v, roles, party_index) {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    Ok(Outcome::Value(Some(TdsShape {
        party_index,
        party,
        nature: details.nature,
        base,
        parts: vec![(details.nature, base)],
        bank: Some((bank_index, bank)),
    })))
}

/// The shape of the voucher TDS is worked on: a bill's (nature-of-payment lines and a credited
/// party) or an advance payment's. `None` when the voucher is neither.
pub(super) fn shape_of(
    api: &Api,
    v: &Voucher,
    roles: &BTreeMap<LedgerId, TdsLedgerRole>,
) -> Result<Outcome<Option<TdsShape>>, ApiError> {
    if has_marked_items(v, roles) {
        let books = match books_or::<Option<TdsShape>>(api)? {
            Ok(b) => b,
            Err(o) => return Ok(o),
        };
        match item_lines(&books, v, roles)? {
            Outcome::Value(ItemLines::Work) => {}
            Outcome::Value(ItemLines::NothingCredited) => return Ok(Outcome::Value(None)),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    }
    match tds_shape(v, roles)? {
        Outcome::Value(Some(shape)) => Ok(Outcome::Value(Some(shape))),
        Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        Outcome::Value(None) => {
            // Only a payment with an Advance reference on a deductee's line can be an advance;
            // the books are read for that alone.
            if advance_parts(v, roles)?.is_empty() {
                return Ok(Outcome::Value(None));
            }
            let books = match books_or::<Option<TdsShape>>(api)? {
                Ok(b) => b,
                Err(o) => return Ok(o),
            };
            advance_shape(&books, v, roles)
        }
    }
}
