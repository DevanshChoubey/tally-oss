//! Voucher tax computation and rounding (spec 6.3). **Card G4** implements this module.
//!
//! Frozen interface (plan card G4):
//!
//! ```text
//! pub struct GstBreakup { .. }   // defined by G4: per-line taxable value, rate, CGST/SGST/UTGST/IGST/cess, round-off
//! pub fn compute_voucher_tax(v: &Voucher, masters: &Masters, rules: &RuleSet, company: &Company) -> Result<Outcome<GstBreakup>, GstError>;
//! ```
//!
//! # What is computed
//!
//! Tax is computed for sales and credit-note vouchers (the company is the supplier) and for
//! purchase and debit-note vouchers (the party is the supplier; and a delivery note, for its e-way
//! bill only, by [`compute_delivery_note_tax`]), entered as item invoices (one taxable base per inventory line) or accounting invoices (one taxable base per
//! ledger line whose ledger carries a GST classification). The rate comes from the item's or the
//! ledger's effective-dated rate, selected by the time of supply, and is then confirmed against a
//! **verified** slab entry of the rule pack in force: the CGST, SGST/UTGST and IGST percentages
//! are taken from the pack, never recomputed from the rate.
//!
//! The tax heads compare the **supplier's** state with the place of supply (IGST Act s.7, s.8):
//! the same state is CGST + SGST (or CGST + UTGST), different states are IGST. On a sale the
//! supplier's state is the company's single registration in force; on a purchase it is the party
//! ledger's state, or the state code of its GSTIN when no state is set. A party whose state and
//! GSTIN disagree, or which has neither, is `Unsupported`, never guessed.
//!
//! # Zero-rated and UIN recipients
//!
//! A sale to an SEZ developer or unit (IGST Act s.16(1)(b)) or to a recipient outside India
//! (s.16(1)(a): goods, and services whose s.13 place of supply the voucher states is outside
//! India) is inter-State whatever the place of supply (s.7(5)(a) and (b)), so
//! its head is IGST and no Indian State is asked for as the place of supply. Each line takes its
//! kind from [`crate::classify::classify_line`]: on payment of IGST (s.16(4)) the line bears IGST
//! at its rate; under bond or LUT (s.16(3), "without payment of integrated tax") it keeps its
//! rate and bears no tax. The choice is read from [`crate::classify::SUPPLY_OPTION_KEY`] and never
//! defaulted. Whether the supplier belongs to a class notified under s.16(4) is its own
//! declaration and is not checked. Sources read 2026-11-28: s.16 as substituted by the Finance
//! Act 2021 (<https://www.advocatekhoj.com/library/bareacts/integratedgst2017/16.php>) and s.7
//! (<https://cbic-gst.gov.in/hindi/IGST-bill-e.html>).
//!
//! A UIN holder is not a registered person (CGST Act s.2(94)) but is granted the UIN for the
//! refund of taxes on the notified supplies it receives (s.25(9),
//! <https://cbic-gst.gov.in/hindi/CGST-bill-e.html>, read 2026-11-28), so the supplier charges
//! tax and the heads follow the place of supply as for any domestic recipient.
//!
//! # Rounding policy (spec 6.3)
//!
//! * Line tax is kept **unrounded** (exact decimal rupees) on every [`LineTax`].
//! * Each tax head is summed over the voucher and rounded once, half away from zero, to the paisa
//!   ([`RoundingPolicy::HeadTotalsToPaiseInvoiceToRupee`]).
//! * The invoice value (taxable value plus the rounded heads) is rounded to the nearest whole
//!   rupee and the difference is stored as the explicit [`GstBreakup::round_off`] line. An exact
//!   half rupee (50 paise) goes up: that is a **product policy**, `pending` verification. CGST
//!   Act s.170 covers amounts payable to the government, not an invoice total, and its treatment
//!   of exactly 50 paise has not been checked against the Act text by this project. Amounts away
//!   from the half rupee round the same under every nearest-rupee convention.
//!
//! # Not computed (returns `Unsupported`)
//!
//! Purchases and debit notes from an SEZ, overseas or UIN supplier (imports) or from a regular
//! supplier whose state is unknown or ambiguous, reverse charge, cancelled vouchers, plain Dr/Cr vouchers, registrations
//! in several states, a zero-rated supply without the payment or LUT choice, a service to a
//! recipient outside India whose voucher does not state its s.13 place of supply outside India
//! ([`crate::classify::EXPORT_SERVICE_PLACE_KEY`]), an exported item without an HSN, the payment or LUT choice on a domestic supply, a missing
//! place of supply on a domestic supply, a payment dated before the invoice (time of supply,
//! card G12), vouchers posting to a cess ledger (no verified cess rate exists yet), taxable lines
//! whose rate matches no verified pack slab, and any rate whose pack entry is `pending`.
//!
//! The place of supply is never guessed: `Voucher::place_of_supply` must be set.
//!
//! # Suppliers that charge no tax (round s75)
//!
//! A purchase or debit note from a composition supplier (CGST Act s.10(4): "shall not collect any
//! tax from the recipient on supplies made by him"; read 2026-12-20,
//! <https://cbic-gst.gov.in/hindi/CGST-bill-e.html>) or from an unregistered supplier is a
//! breakup of nil tax on every line ([`NoTaxSupplier`]), with no rate looked up. It is
//! `Unsupported`, naming the voucher, when it posts tax from such a supplier, and when its lines
//! may be under reverse charge (a notified class matches, or the date has no class list):
//! [`crate::rcm`] decides reverse charge, this module never assumes it away.

use ledgerly_core::{
    Date, Decimal, LedgerId, MoneyError, Outcome, Paise, RoundingRule, StateCode,
    round_rupees_to_paise,
};
use ledgerly_model::{
    BaseVoucherKind, Company, GstClassification, GstHistory, GstRegistration, LedgerLine, Masters,
    RegistrationType, StockItem, TaxLedgerKind, Taxability, Voucher, VoucherMode, VoucherStatus,
    registrations_for,
};

use crate::GstError;
use crate::classify::{SUPPLY_OPTION_KEY, SupplyKind, classify_line};
use crate::pack::{PackEntry, RuleSet};
use crate::registration::{own_registration_party, own_supply_reason};
use crate::voucher_label::voucher_label;

/// Pack entry ids that hold a rate slab (`igst_percent`, `cgst_percent`, `sgst_percent` params).
///
/// A slab added to a pack under another id is not found here and its vouchers are `Unsupported`;
/// the `every_verified_slab_in_the_pack_is_found` test in `tests/g4_compute.rs` catches that, and
/// `docs/interface-requests.md` asks for a `RuleSet` prefix lookup to remove the coupling.
const SLAB_IDS: [&str; 8] = [
    "slab.zero",
    "slab.five",
    "slab.twelve",
    "slab.eighteen",
    "slab.twenty_eight",
    "slab.forty",
    "special.rough_diamonds",
    "special.gold_jewellery",
];

/// Which taxes the supply attracts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaxHeads {
    /// Intra-state supply in a state: CGST and SGST.
    CgstSgst,
    /// Intra-state supply in a union territory without a legislature: CGST and UTGST.
    CgstUtgst,
    /// Inter-state supply: IGST.
    Igst,
}

/// How the amounts in a [`GstBreakup`] were rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundingPolicy {
    /// Line tax stays unrounded; each head's voucher total is rounded half away from zero to the
    /// paisa; the invoice value is rounded half away from zero to the rupee (a product policy,
    /// see the module docs) and the difference is the round-off line.
    HeadTotalsToPaiseInvoiceToRupee,
}

/// Where a taxable line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineSource {
    /// The inventory line at this position in `Voucher::inventory_lines`.
    Inventory {
        /// Zero-based position.
        index: usize,
    },
    /// A ledger line posted to this (sales, purchase, income or expense) ledger.
    Ledger {
        /// The ledger.
        ledger: LedgerId,
    },
}

/// Tax on one taxable line. Tax amounts are exact rupees, **not rounded**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineTax {
    /// Where the line came from.
    pub source: LineSource,
    /// Taxability of the line.
    pub taxability: Taxability,
    /// Taxable value.
    pub taxable: Paise,
    /// Total rate in percent (the IGST rate); zero for exempt, nil-rated and non-GST lines.
    pub rate_percent: Decimal,
    /// Unrounded CGST in rupees (zero for inter-state supplies).
    pub cgst: Decimal,
    /// Unrounded SGST in rupees (zero for inter-state supplies and union territories).
    pub sgst: Decimal,
    /// Unrounded UTGST in rupees (non-zero only for union-territory supplies).
    pub utgst: Decimal,
    /// Unrounded IGST in rupees (zero for intra-state supplies).
    pub igst: Decimal,
    /// Unrounded cess in rupees. Always zero in this version: no verified cess rate exists, and a
    /// voucher with a cess ledger line is `Unsupported`.
    pub cess: Decimal,
}

/// Voucher totals per tax head, each rounded to the paisa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxTotals {
    /// CGST.
    pub cgst: Paise,
    /// SGST.
    pub sgst: Paise,
    /// UTGST.
    pub utgst: Paise,
    /// IGST.
    pub igst: Paise,
    /// Cess (always zero in this version, see [`LineTax::cess`]).
    pub cess: Paise,
}

/// The GST on one voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstBreakup {
    /// Version of the rule pack the rates came from.
    pub pack_version: String,
    /// Which taxes apply.
    pub heads: TaxHeads,
    /// One entry per taxable line, in voucher order.
    pub lines: Vec<LineTax>,
    /// Sum of the taxable values.
    pub taxable_total: Paise,
    /// Tax per head, rounded.
    pub totals: TaxTotals,
    /// Taxable value plus the rounded tax heads, before the round-off line.
    pub total_before_round_off: Paise,
    /// The explicit round-off line: rounded invoice value minus `total_before_round_off`.
    pub round_off: Paise,
    /// How the figures were rounded.
    pub policy: RoundingPolicy,
}

/// A taxable base found on the voucher, before its rate is resolved.
struct Base {
    source: LineSource,
    taxability: Taxability,
    taxable: Paise,
    rate: Option<Decimal>,
}

/// CGST, SGST and IGST percentages of one slab entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Slab {
    pub(crate) igst: Decimal,
    pub(crate) cgst: Decimal,
    pub(crate) sgst: Decimal,
}

/// Returns the value of an `Outcome`, or leaves the function with the `Unsupported`.
macro_rules! supported {
    ($e:expr) => {
        match $e {
            Outcome::Value(v) => v,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
    };
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "builds the Result<Outcome> every check returns, so callers can `return unsupported(..)`"
)]
fn unsupported<T>(
    what: impl Into<String>,
    reason: impl Into<String>,
) -> Result<Outcome<T>, GstError> {
    Ok(Outcome::unsupported(what, reason))
}

fn not_found(what: String) -> GstError {
    GstError::NotFound { what }
}

fn invalid(field: &str, reason: String) -> GstError {
    GstError::Invalid {
        field: field.to_owned(),
        reason,
    }
}

/// Computes the GST on a sales, credit-note, purchase or debit-note voucher (see the module docs
/// for what is `Unsupported`).
///
/// `rules` must be the rule set selected for the day whose rates the voucher takes
/// ([`Masters::rate_day`]: the supply date when set, the original document's date on a purchase or
/// a note that gives it, otherwise the voucher date), see [`crate::pack::RulePack::for_time_of_supply`].
///
/// # Errors
/// * [`GstError::NotFound`] when the voucher refers to a voucher type, party, ledger or stock item
///   that is not in `masters`.
/// * [`GstError::Invalid`] when `rules` was selected for another day than [`Masters::rate_day`], or
///   a line amount is negative.
/// * [`GstError::Pack`] when a verified slab entry lacks a percentage or its CGST and SGST do not
///   add up to its IGST.
/// * [`GstError::Money`] on arithmetic overflow.
pub fn compute_voucher_tax(
    v: &Voucher,
    masters: &Masters,
    rules: &RuleSet,
    company: &Company,
) -> Result<Outcome<GstBreakup>, GstError> {
    compute_taxed(v, masters, rules, company, Scope::Invoices)
}

/// The tax the engine works out for a delivery note (round s88), as for a sales invoice of the
/// same lines: the company is the supplier, the note's party the recipient, and the place of
/// supply the note states. Used by the e-way bill of a delivery note, which carries the tax the
/// note's own tax ledgers post (a delivery note is not a tax document: it never reaches a return,
/// and its tax is never stored). Every other kind of voucher is `Unsupported` here.
///
/// # Errors
/// As [`compute_voucher_tax`].
pub fn compute_delivery_note_tax(
    v: &Voucher,
    masters: &Masters,
    rules: &RuleSet,
    company: &Company,
) -> Result<Outcome<GstBreakup>, GstError> {
    compute_taxed(v, masters, rules, company, Scope::DeliveryNote)
}

/// Which vouchers a computation takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// Sales, credit-note, purchase and debit-note vouchers.
    Invoices,
    /// A delivery note, taxed as a supply by the company.
    DeliveryNote,
}

fn compute_taxed(
    v: &Voucher,
    masters: &Masters,
    rules: &RuleSet,
    company: &Company,
    scope: Scope,
) -> Result<Outcome<GstBreakup>, GstError> {
    let supplier = supported!(check_scope(v, masters, company, scope)?);
    let tos = supported!(time_of_supply(v));
    let rate_day = masters.rate_day(v);
    if rules.date() != rate_day {
        return Err(invalid(
            "rules",
            format!(
                "the rule set is for {} but the voucher takes the rates of {rate_day}",
                rules.date()
            ),
        ));
    }
    if supplier == Supplier::Party
        && let Some(kind) = no_tax_supplier(v, masters)?
    {
        return no_tax_breakup(v, masters, company, rules, kind, rate_day);
    }
    let heads = supported!(supply_heads(v, masters, company, supplier, tos)?);
    let bases = supported!(collect_bases(v, masters, rate_day)?);
    let zero_rated = match supplier {
        Supplier::Company => supported!(recipient_rule(v, masters)?) == RecipientRule::ZeroRated,
        Supplier::Party => false,
    };
    let positions = line_positions(v, masters, &bases);
    let mut lines = Vec::with_capacity(bases.len());
    for (base, position) in bases.iter().zip(positions) {
        let mut line = supported!(price_line(base, heads, rules)?);
        if zero_rated && !supported!(zero_rated_pays_tax(v, position, masters, rules)?) {
            // IGST Act s.16(3): under bond or LUT, "without payment of integrated tax".
            line.igst = Decimal::ZERO;
        }
        lines.push(line);
    }
    let breakup = assemble(lines, heads, rules.version().to_owned())?;
    Ok(Outcome::Value(breakup))
}

/// A supplier on a purchase or debit note that charges no GST on its invoice to a regular
/// taxpayer. CGST Act s.10(4): a composition taxpayer "shall not collect any tax from the
/// recipient on supplies made by him" (read 2026-12-20, <https://cbic-gst.gov.in/hindi/CGST-bill-e.html>);
/// an unregistered person cannot charge tax at all. Neither gives the recipient input credit, and
/// neither is a regular taxpayer's tax invoice, so the voucher's tax is nil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoTaxSupplier {
    /// A composition taxpayer: it issues a bill of supply (s.31(3)(c)).
    Composition,
    /// An unregistered supplier (a consumer ledger is read the same way).
    Unregistered,
}

impl NoTaxSupplier {
    /// The `what` of a refusal about a purchase from this kind of supplier.
    fn what(self) -> &'static str {
        match self {
            Self::Composition => "GST on a purchase from a composition supplier",
            Self::Unregistered => "GST on a purchase from an Unregistered supplier",
        }
    }
}

/// The kind of supplier of a purchase or debit note that charges no GST, `None` for any other
/// voucher or supplier (a regular taxpayer, an SEZ, overseas or UIN supplier, no party).
///
/// # Errors
/// [`GstError::NotFound`] when the voucher type or the party ledger is not in `masters`.
pub fn no_tax_supplier(v: &Voucher, masters: &Masters) -> Result<Option<NoTaxSupplier>, GstError> {
    let voucher_type = masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| not_found(format!("voucher type {}", v.type_id.0)))?;
    if (voucher_type.base != BaseVoucherKind::Purchase
        && voucher_type.base != BaseVoucherKind::DebitNote)
        || v.rare.customer_debit_note
    {
        return Ok(None);
    }
    let Some(party_id) = v.party else {
        return Ok(None);
    };
    let party = masters
        .ledgers
        .get(&party_id)
        .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
    let Some(details) = party.party_on(masters.supply_day(v)) else {
        return Ok(None);
    };
    Ok(match details.registration {
        RegistrationType::Composition => Some(NoTaxSupplier::Composition),
        RegistrationType::Unregistered | RegistrationType::Consumer => {
            Some(NoTaxSupplier::Unregistered)
        }
        RegistrationType::Regular
        | RegistrationType::Sez
        | RegistrationType::Overseas
        | RegistrationType::Uin => None,
    })
}

/// Which heads a purchase's supply takes (inter-State against intra-State): the supplier's State
/// against the place of supply. `Unsupported` when either is unknown. GSTR-3B table 5 reads it to
/// place a value in its inter-State or intra-State column.
///
/// # Errors
/// [`GstError::NotFound`] when the party ledger is missing.
pub fn purchase_heads(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
) -> Result<Outcome<TaxHeads>, GstError> {
    let tos = supported!(time_of_supply(v));
    supply_heads(v, masters, company, Supplier::Party, tos)
}

/// `Unsupported` when the voucher posts tax from a supplier that charges none.
fn no_tax_posted(
    v: &Voucher,
    masters: &Masters,
    kind: NoTaxSupplier,
) -> Result<Outcome<()>, GstError> {
    for line in &v.ledger_lines {
        let ledger = masters
            .ledgers
            .get(&line.ledger)
            .ok_or_else(|| not_found(format!("ledger {}", line.ledger.0)))?;
        let Some(tax) = &ledger.tax else {
            continue;
        };
        match tax.kind {
            TaxLedgerKind::Cgst
            | TaxLedgerKind::Sgst
            | TaxLedgerKind::Utgst
            | TaxLedgerKind::Igst => {
                if !line.amount.amount.is_zero() {
                    let who = match kind {
                        NoTaxSupplier::Composition => {
                            "a composition supplier issues a bill of supply without tax (CGST Act s.10(4))"
                        }
                        NoTaxSupplier::Unregistered => "an unregistered supplier cannot charge tax",
                    };
                    return unsupported(
                        kind.what(),
                        format!(
                            "{}: the voucher posts tax to ledger `{}`, but {who}; remove the tax lines, or correct the supplier's registration on its party ledger",
                            voucher_label(v),
                            ledger.name
                        ),
                    );
                }
            }
            TaxLedgerKind::Cess
            | TaxLedgerKind::Tds
            | TaxLedgerKind::Tcs
            | TaxLedgerKind::Other => {}
        }
    }
    Ok(Outcome::Value(()))
}

/// The breakup of a purchase from a supplier that charges no tax: every line at nil tax.
///
/// `Unsupported` when the voucher posts tax (the books contradict themselves), or when the lines
/// may be under reverse charge ([`crate::rcm`] decides that, never this module) or whether they
/// are cannot be told. `heads` is the supplier's State against the place of supply; for an
/// unregistered supplier whose State or place is not known it is `CgstSgst` as a placeholder, as
/// no tax rides on it and nothing reads it (use [`purchase_heads`] when the answer matters).
fn no_tax_breakup(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
    rules: &RuleSet,
    kind: NoTaxSupplier,
    tos: Date,
) -> Result<Outcome<GstBreakup>, GstError> {
    supported!(no_tax_posted(v, masters, kind)?);
    let unregistered = kind == NoTaxSupplier::Unregistered;
    match crate::rcm::untaxed_purchase_class(v, masters, rules, unregistered)? {
        Outcome::Value(None) => {}
        Outcome::Value(Some(_)) => {
            return unsupported(
                kind.what(),
                match kind {
                    NoTaxSupplier::Composition => {
                        "its lines fall in a class notified under CGST Act s.9(3); reverse charge on a composition supplier's supply is not decided here; not computed"
                    }
                    NoTaxSupplier::Unregistered => {
                        "an unregistered supplier charges no GST and reverse charge may apply; not computed"
                    }
                },
            );
        }
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    }
    let heads = match supply_heads(v, masters, company, Supplier::Party, tos)? {
        Outcome::Value(h) => h,
        Outcome::Unsupported(u) => match kind {
            NoTaxSupplier::Composition => return Ok(Outcome::Unsupported(u)),
            NoTaxSupplier::Unregistered => TaxHeads::CgstSgst,
        },
    };
    let bases = supported!(collect_bases(v, masters, tos)?);
    let lines = bases
        .iter()
        .map(|b| LineTax {
            source: b.source,
            taxability: b.taxability,
            taxable: b.taxable,
            rate_percent: Decimal::ZERO,
            cgst: Decimal::ZERO,
            sgst: Decimal::ZERO,
            utgst: Decimal::ZERO,
            igst: Decimal::ZERO,
            cess: Decimal::ZERO,
        })
        .collect();
    Ok(Outcome::Value(assemble(
        lines,
        heads,
        rules.version().to_owned(),
    )?))
}

/// A composition taxpayer's sale or credit note read as a bill of supply: what it adds to the
/// turnover of Rule 7. See [`bill_of_supply_value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BillOfSupplyValue {
    /// The time of supply: the supply date, else the voucher date.
    pub(crate) time_of_supply: Date,
    /// The value of the supplies on it, exempt supplies included (CGST Act s.2(47)).
    pub(crate) value: Paise,
    /// Of that, the supplies on lines coded with a services accounting code (SAC).
    pub(crate) services_value: Paise,
    /// Of that, the supplies on lines with no HSN or SAC code (goods or services unknown).
    pub(crate) uncoded_value: Paise,
    /// Of that, the taxable supplies.
    pub(crate) taxable_value: Paise,
}

/// The value of a composition company's sales or credit-note voucher, which is a bill of supply
/// with no tax on it (CGST Act s.31(3)(c), s.10(4)). Amounts are positive for both kinds; the
/// caller nets a credit note against the turnover.
///
/// `Unsupported` when the company is not a composition taxpayer with one registration in force
/// on the time of supply, for a supply outside the State or to an SEZ or a party outside India,
/// a voucher that posts to a tax ledger, a line with no GST classification, a nil-rated or
/// non-GST line (whether it is a taxable supply for Rule 7 sl.3 is not decided), and when the
/// classified lines do not add up to the party's line.
///
/// # Errors
/// * [`GstError::NotFound`] when the voucher refers to a voucher type, party, ledger or stock item
///   that is not in `masters`.
/// * [`GstError::Invalid`] when a line amount is negative.
/// * [`GstError::Money`] on arithmetic overflow.
pub(crate) fn bill_of_supply_value(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
) -> Result<Outcome<BillOfSupplyValue>, GstError> {
    if supported!(check_scope(v, masters, company, Scope::Invoices)?) != Supplier::Company {
        return bill_unsupported(
            v,
            "only sales and credit notes are bills of supply".to_owned(),
        );
    }
    let tos = supported!(time_of_supply(v));
    supported!(bill_of_supply_scope(v, masters, company, tos)?);
    let party_amount = supported!(bill_party_amount(v, masters)?);
    let bases = supported!(collect_bases(v, masters, masters.rate_day(v))?);
    let mut value = Paise::ZERO;
    let mut taxable_value = Paise::ZERO;
    let mut services_value = Paise::ZERO;
    let mut uncoded_value = Paise::ZERO;
    for base in &bases {
        match line_code(v, masters, base.source)? {
            Some(hsn) if hsn.is_sac() => {
                services_value = services_value.checked_add(base.taxable)?;
            }
            Some(_) => {}
            None => uncoded_value = uncoded_value.checked_add(base.taxable)?,
        }
        match base.taxability {
            Taxability::Taxable => {
                taxable_value = taxable_value.checked_add(base.taxable)?;
            }
            Taxability::Exempt => {}
            Taxability::NilRated => {
                return bill_unsupported(
                    v,
                    "a nil-rated line: whether it is a taxable supply for Rule 7 is not decided"
                        .to_owned(),
                );
            }
            Taxability::NonGst => {
                return bill_unsupported(
                    v,
                    "a non-GST line: whether it is turnover for Rule 7 is not decided".to_owned(),
                );
            }
        }
        value = value.checked_add(base.taxable)?;
    }
    if value != party_amount {
        return bill_unsupported(
            v,
            format!(
                "the classified lines come to Rs {} but the party's line is Rs {}",
                value.to_rupees(),
                party_amount.to_rupees()
            ),
        );
    }
    Ok(Outcome::Value(BillOfSupplyValue {
        time_of_supply: tos,
        value,
        services_value,
        uncoded_value,
        taxable_value,
    }))
}

/// The HSN or SAC code of a line: the stock item's for an inventory line, the ledger's GST
/// classification's for a ledger line.
fn line_code<'a>(
    v: &Voucher,
    masters: &'a Masters,
    source: LineSource,
) -> Result<Option<&'a ledgerly_core::Hsn>, GstError> {
    match source {
        LineSource::Inventory { index } => {
            let line = v
                .inventory_lines
                .get(index)
                .ok_or_else(|| invalid("line", format!("inventory line {index} does not exist")))?;
            let item = masters
                .stock_items
                .get(&line.item)
                .ok_or_else(|| not_found(format!("stock item {}", line.item.0)))?;
            Ok(item.hsn.as_ref())
        }
        LineSource::Ledger { ledger } => {
            let l = masters
                .ledgers
                .get(&ledger)
                .ok_or_else(|| not_found(format!("ledger {}", ledger.0)))?;
            Ok(l.gst.as_ref().and_then(|g| g.hsn.as_ref()))
        }
    }
}

fn bill_unsupported<T>(
    v: &Voucher,
    reason: impl std::fmt::Display,
) -> Result<Outcome<T>, GstError> {
    let label = voucher_label(v);
    unsupported(
        "a composition taxpayer's bill of supply",
        format!("{label}: {reason}"),
    )
}

/// The registration and the supply: one composition registration in force, a domestic
/// recipient, and the place of supply in the registration's State.
fn bill_of_supply_scope(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
    tos: Date,
) -> Result<Outcome<()>, GstError> {
    let own = match registrations_for(company, v) {
        Ok(own) => own,
        Err(e) => return bill_unsupported(v, e),
    };
    let regs: Vec<&GstRegistration> = own.iter().filter(|r| r.effective_from <= tos).collect();
    let [registration] = regs.as_slice() else {
        return bill_unsupported(
            v,
            "the company must have exactly one GST registration in force".to_owned(),
        );
    };
    if !registration.composition_on(tos) {
        return bill_unsupported(
            v,
            "the registration in force is not a composition one".to_owned(),
        );
    }
    match supported!(recipient_rule(v, masters)?) {
        RecipientRule::Domestic => {}
        RecipientRule::ZeroRated => {
            return bill_unsupported(
                v,
                "a supply to an SEZ or outside India by a composition taxpayer is not worked out"
                    .to_owned(),
            );
        }
    }
    match v.place_of_supply {
        Some(place) if place == registration.state => {}
        Some(place) => {
            return bill_unsupported(
                v,
                format!(
                    "an inter-State supply (place of supply {}) by a composition taxpayer is not \
                 worked out",
                    place.get()
                ),
            );
        }
        None => return bill_unsupported(v, "the voucher has no place of supply".to_owned()),
    }
    Ok(Outcome::Value(()))
}

/// The party's line amount; `Unsupported` for a tax line or an unclassified line of an accounting
/// invoice.
fn bill_party_amount(v: &Voucher, masters: &Masters) -> Result<Outcome<Paise>, GstError> {
    let mut party_amount = None;
    for line in &v.ledger_lines {
        let ledger = masters
            .ledgers
            .get(&line.ledger)
            .ok_or_else(|| not_found(format!("ledger {}", line.ledger.0)))?;
        if Some(line.ledger) == v.party {
            party_amount = Some(line.amount.amount);
        } else if ledger.tax.is_some() {
            return bill_unsupported(
                v,
                format!(
                    "the voucher posts tax to ledger `{}`, and a composition taxpayer collects no tax \
                 (CGST Act s.10(4))",
                    ledger.name
                ),
            );
        } else if ledger.gst.is_none() && v.mode == VoucherMode::AccountingInvoice {
            return bill_unsupported(
                v,
                format!(
                    "a line on ledger `{}` has no GST classification, so its supply is neither taxable \
                 nor exempt turnover",
                    ledger.name
                ),
            );
        }
    }
    match party_amount {
        Some(amount) => Ok(Outcome::Value(amount)),
        None => bill_unsupported(v, "the voucher has no line on its party ledger".to_owned()),
    }
}

/// Who supplies on a taxed voucher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Supplier {
    /// The company supplies (sales, credit note); the party is the recipient.
    Company,
    /// The party supplies (purchase, debit note); the company is the recipient.
    Party,
}

fn check_scope(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
    scope: Scope,
) -> Result<Outcome<Supplier>, GstError> {
    if !company.features.gst {
        return unsupported(
            "GST on a voucher",
            "GST is not enabled for this company; enable it in the company features",
        );
    }
    match v.status {
        VoucherStatus::Cancelled => {
            return unsupported(
                "GST on a cancelled voucher",
                "a cancelled voucher has no amounts and no tax",
            );
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    if v.reverse_charge {
        return unsupported(
            "GST under reverse charge",
            "reverse charge liability is not computed by voucher tax",
        );
    }
    let voucher_type = masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| not_found(format!("voucher type {}", v.type_id.0)))?;
    let supplier = match voucher_type.base {
        BaseVoucherKind::DeliveryNote if scope == Scope::DeliveryNote => Supplier::Company,
        BaseVoucherKind::Sales | BaseVoucherKind::CreditNote => Supplier::Company,
        // A debit note raised on a customer: the company is the supplier (round s105).
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note => Supplier::Company,
        BaseVoucherKind::Purchase | BaseVoucherKind::DebitNote => Supplier::Party,
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => {
            return unsupported(
                format!("GST on a {:?} voucher", voucher_type.base),
                "only sales, credit-note, purchase and debit-note vouchers are taxed",
            );
        }
    };
    if let Some(own) = own_registration_party(v, masters, company) {
        return unsupported(
            "GST between two registrations of the company",
            own_supply_reason(v, own),
        );
    }
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => Ok(Outcome::Value(supplier)),
        VoucherMode::AsVoucher => unsupported(
            "GST on a voucher entered as plain Dr/Cr lines",
            "enter it as an invoice so that taxable lines can be identified",
        ),
    }
}

/// The time of supply taken from the voucher: its `supply_date`, else its date. A payment dated
/// before the invoice can move the time of supply, which this module does not decide.
fn time_of_supply(v: &Voucher) -> Outcome<Date> {
    match (v.rare.supply_date, v.rare.payment_date) {
        (Some(d), Some(_) | None) => Outcome::Value(d),
        (None, Some(p)) if p < v.date => Outcome::unsupported(
            "time of supply with a payment dated before the invoice",
            "set the supply date explicitly; the time-of-supply rules are not applied here",
        ),
        (None, Some(_) | None) => Outcome::Value(v.date),
    }
}

/// The state of the registration of the company that supplies on `tos`: the voucher's own
/// (round s110).
fn company_supplier_state(v: &Voucher, company: &Company, tos: Date) -> Outcome<StateCode> {
    let own = match registrations_for(company, v) {
        Ok(own) => own,
        Err(e) => {
            return Outcome::unsupported("GST with several registrations", e.to_string());
        }
    };
    let Some(registration) = own.iter().find(|r| r.effective_from <= tos) else {
        return Outcome::unsupported(
            format!("GST on a supply dated {tos}"),
            "the company has no GST registration in force on the time of supply",
        );
    };
    if registration.composition_on(tos) {
        return Outcome::unsupported(
            "GST by a composition taxpayer",
            "a composition supplier does not charge tax on its invoices; not computed",
        );
    }
    Outcome::Value(registration.state)
}

/// How the recipient of a sales or credit-note voucher is taxed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecipientRule {
    /// A domestic recipient, a UIN holder included: the heads follow the place of supply.
    Domestic,
    /// An SEZ developer or unit, or a recipient outside India: zero-rated, always IGST.
    ZeroRated,
}

/// The rule for the party (the recipient of a sales or credit-note voucher). A voucher without a
/// party, or whose party ledger has no party details, is a domestic supply (a cash sale).
///
/// A UIN holder is not a registered person (CGST Act s.2(94)) but the supplier charges tax on
/// what it supplies to one: the UIN is granted for the "refund of taxes on the notified supplies"
/// it receives (s.25(9)). Its supplies are domestic.
fn recipient_rule(v: &Voucher, masters: &Masters) -> Result<Outcome<RecipientRule>, GstError> {
    let Some(party_id) = v.party else {
        return Ok(Outcome::Value(RecipientRule::Domestic));
    };
    let party = masters
        .ledgers
        .get(&party_id)
        .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
    let Some(details) = party.party_on(masters.supply_day(v)) else {
        return Ok(Outcome::Value(RecipientRule::Domestic));
    };
    let rule = match details.registration {
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer
        | RegistrationType::Uin => RecipientRule::Domestic,
        RegistrationType::Sez | RegistrationType::Overseas => RecipientRule::ZeroRated,
    };
    if rule == RecipientRule::Domestic
        && let Some(option) = v.rare.extra.get(SUPPLY_OPTION_KEY)
        && matches!(option.trim(), "with_payment" | "under_lut")
    {
        return unsupported(
            "payment or LUT option on a domestic supply",
            "the IGST Act s.16(3) choice applies only to exports and supplies to an SEZ; remove it",
        );
    }
    Ok(Outcome::Value(rule))
}

/// The state of the party that supplies on a purchase or debit note: its ledger's state, or its
/// GSTIN's state code when the ledger has no state. `Unsupported` unless the party is a regular
/// taxpayer whose state is known and unambiguous.
fn party_supplier_state(v: &Voucher, masters: &Masters) -> Result<Outcome<StateCode>, GstError> {
    let Some(party_id) = v.party else {
        return unsupported(
            "GST on a purchase without a party",
            "the supplier's state decides CGST + SGST against IGST; set the supplier as the party",
        );
    };
    let party = masters
        .ledgers
        .get(&party_id)
        .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
    let Some(details) = party.party_on(masters.supply_day(v)) else {
        return unsupported(
            "GST on a purchase from a ledger without party details",
            "the supplier's state and registration are not on the party ledger; add them",
        );
    };
    match details.registration {
        // A supplier that charges no tax still has a State: a composition supplier's purchase is
        // reported in table 5 by it (see `no_tax_supplier`).
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer => {}
        RegistrationType::Sez | RegistrationType::Overseas | RegistrationType::Uin => {
            return unsupported(
                format!(
                    "GST on a purchase from a {:?} supplier",
                    details.registration
                ),
                "imports and SEZ or UIN supplies are not computed by voucher tax",
            );
        }
    }
    let from_gstin = details.gstin.as_ref().and_then(ledgerly_core::Gstin::state);
    match (details.state, from_gstin) {
        (Some(a), Some(b)) if a != b => unsupported(
            "GST on a purchase from a supplier whose state is ambiguous",
            "the party ledger's state and its GSTIN's state differ; correct the party ledger",
        ),
        (Some(a), Some(_) | None) | (None, Some(a)) => Ok(Outcome::Value(a)),
        (None, None) => unsupported(
            "GST on a purchase from a supplier of unknown state",
            "the party ledger has neither a state nor a GSTIN; set the supplier's state",
        ),
    }
}

fn supply_heads(
    v: &Voucher,
    masters: &Masters,
    company: &Company,
    supplier: Supplier,
    tos: Date,
) -> Result<Outcome<TaxHeads>, GstError> {
    let supplier = match supplier {
        Supplier::Company => {
            let state = supported!(company_supplier_state(v, company, tos));
            match supported!(recipient_rule(v, masters)?) {
                // IGST Act s.7(5)(a) and (b): inter-State whatever the place of supply, which for
                // an export is outside India and so is not asked for.
                RecipientRule::ZeroRated => return Ok(Outcome::Value(TaxHeads::Igst)),
                RecipientRule::Domestic => state,
            }
        }
        Supplier::Party => supported!(party_supplier_state(v, masters)?),
    };
    let Some(place) = v.place_of_supply else {
        return unsupported(
            "GST place of supply",
            "the voucher has no place of supply; set it before computing tax",
        );
    };
    if place.get() == 99 {
        return unsupported(
            "GST with the centre jurisdiction as place of supply",
            "state code 99 is not a state for charging CGST/SGST or IGST",
        );
    }
    let heads = if place != supplier {
        TaxHeads::Igst
    } else if place.is_utgst_territory() {
        TaxHeads::CgstUtgst
    } else {
        TaxHeads::CgstSgst
    };
    Ok(Outcome::Value(heads))
}

fn collect_bases(
    v: &Voucher,
    masters: &Masters,
    tos: Date,
) -> Result<Outcome<Vec<Base>>, GstError> {
    let mut ledger_bases = Vec::new();
    for line in &v.ledger_lines {
        let ledger = masters
            .ledgers
            .get(&line.ledger)
            .ok_or_else(|| not_found(format!("ledger {}", line.ledger.0)))?;
        if let Some(tax) = &ledger.tax
            && tax.kind == TaxLedgerKind::Cess
        {
            return unsupported(
                "GST cess",
                "the voucher posts to a cess ledger; no verified cess rate is available",
            );
        }
        if let Some(class) = &ledger.gst {
            ledger_bases.push((ledger_base(line, class)?, line));
        }
    }
    match v.mode {
        VoucherMode::ItemInvoice => {
            let bases = supported!(item_bases(v, masters, tos)?);
            let inventory_sum = sum_taxable(bases.iter())?;
            let ledger_sum = sum_taxable(ledger_bases.iter().map(|(b, _)| b))?;
            if !ledger_sum.is_zero() && ledger_sum != inventory_sum {
                return unsupported(
                    "GST on an item invoice with extra taxable ledger lines",
                    "the classified ledger lines do not add up to the inventory lines (for example freight); not computed",
                );
            }
            Ok(Outcome::Value(bases))
        }
        VoucherMode::AccountingInvoice => accounting_bases(ledger_bases),
        VoucherMode::AsVoucher => unsupported(
            "GST on a voucher entered as plain Dr/Cr lines",
            "enter it as an invoice so that taxable lines can be identified",
        ),
    }
}

fn accounting_bases(
    ledger_bases: Vec<(Base, &LedgerLine)>,
) -> Result<Outcome<Vec<Base>>, GstError> {
    let first_side = ledger_bases.first().map(|(_, l)| l.amount.side);
    if ledger_bases
        .iter()
        .any(|(_, l)| Some(l.amount.side) != first_side)
    {
        return unsupported(
            "GST on an invoice with taxable lines on both sides",
            "debit and credit taxable lines in one voucher are not netted automatically",
        );
    }
    if ledger_bases.is_empty() {
        return unsupported(
            "GST on an accounting invoice",
            "no ledger line has a GST classification, so there is nothing to tax",
        );
    }
    Ok(Outcome::Value(
        ledger_bases.into_iter().map(|(b, _)| b).collect(),
    ))
}

fn sum_taxable<'a>(bases: impl Iterator<Item = &'a Base>) -> Result<Paise, GstError> {
    let mut sum = Paise::ZERO;
    for b in bases {
        sum = sum.checked_add(b.taxable)?;
    }
    Ok(sum)
}

fn ledger_base(line: &LedgerLine, class: &GstClassification) -> Result<Base, GstError> {
    if line.amount.amount.is_negative() {
        return Err(invalid(
            "ledger line amount",
            format!("ledger {} has a negative line amount", line.ledger.0),
        ));
    }
    Ok(Base {
        source: LineSource::Ledger {
            ledger: line.ledger,
        },
        taxability: class.taxability,
        taxable: line.amount.amount,
        rate: class.rate_percent.map(|r| r.0),
    })
}

fn item_bases(v: &Voucher, masters: &Masters, tos: Date) -> Result<Outcome<Vec<Base>>, GstError> {
    if v.inventory_lines.is_empty() {
        return unsupported(
            "GST on an item invoice",
            "the voucher has no inventory lines, so there is nothing to tax",
        );
    }
    let mut bases = Vec::with_capacity(v.inventory_lines.len());
    for (index, line) in v.inventory_lines.iter().enumerate() {
        let item = masters
            .stock_items
            .get(&line.item)
            .ok_or_else(|| not_found(format!("stock item {}", line.item.0)))?;
        let history = supported!(item_history(item, tos)?);
        if line.amount.is_negative() {
            return Err(invalid(
                "inventory line amount",
                format!("line {} of the voucher has a negative amount", index + 1),
            ));
        }
        bases.push(Base {
            source: LineSource::Inventory { index },
            taxability: history.taxability,
            taxable: line.amount,
            rate: history.rate_percent.map(|r| r.0),
        });
    }
    Ok(Outcome::Value(bases))
}

/// The item's GST details in force on `tos`: the entry with the latest `effective_from` not after
/// it. Two entries with that same date are ambiguous master data and an error.
fn item_history(item: &StockItem, tos: Date) -> Result<Outcome<&GstHistory>, GstError> {
    let latest = item
        .gst_history
        .iter()
        .filter(|h| h.effective_from <= tos)
        .map(|h| h.effective_from)
        .max();
    let winners: Vec<&GstHistory> = item
        .gst_history
        .iter()
        .filter(|h| Some(h.effective_from) == latest)
        .collect();
    match winners.as_slice() {
        [] => unsupported(
            format!("GST rate of item `{}` on {tos}", item.name),
            "the item has no GST details effective on the time of supply; add them to the item",
        ),
        [one] => Ok(Outcome::Value(*one)),
        [..] => Err(invalid(
            "stock item GST history",
            format!(
                "item `{}` has several GST detail entries effective from the same date; keep one",
                item.name
            ),
        )),
    }
}

/// The position of each base in the voucher's lines, as [`classify_line`] counts them: the
/// inventory line for an item invoice, the ledger line for an accounting invoice.
fn line_positions(v: &Voucher, masters: &Masters, bases: &[Base]) -> Vec<usize> {
    let mut classified = v
        .ledger_lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            masters
                .ledgers
                .get(&l.ledger)
                .is_some_and(|m| m.gst.is_some())
        })
        .map(|(i, _)| i);
    bases
        .iter()
        .map(|b| match b.source {
            LineSource::Inventory { index } => index,
            LineSource::Ledger { .. } => classified.next().unwrap_or(usize::MAX),
        })
        .collect()
}

/// Whether a zero-rated line is supplied on payment of IGST (`true`) or under bond or LUT
/// (`false`), from the line's classification. The classification refuses what voucher tax cannot
/// price: no stated choice, a service or an item of unknown nature exported, an exempt or
/// nil-rated line, and LUT on a voucher that posts IGST.
fn zero_rated_pays_tax(
    v: &Voucher,
    position: usize,
    masters: &Masters,
    rules: &RuleSet,
) -> Result<Outcome<bool>, GstError> {
    let kind = supported!(classify_line(v, position, masters, rules)?);
    match kind {
        SupplyKind::ExportWithPayment | SupplyKind::SezWithPayment => Ok(Outcome::Value(true)),
        // a non-GST line bears no tax either way
        SupplyKind::ExportUnderLut | SupplyKind::SezUnderLut | SupplyKind::NonGst => {
            Ok(Outcome::Value(false))
        }
        SupplyKind::Taxable
        | SupplyKind::Exempt
        | SupplyKind::NilRated
        | SupplyKind::DeemedExport
        | SupplyKind::Advance => Err(invalid(
            "voucher lines",
            format!("a line to an SEZ or overseas recipient was classified {kind:?}"),
        )),
    }
}

fn price_line(base: &Base, heads: TaxHeads, rules: &RuleSet) -> Result<Outcome<LineTax>, GstError> {
    let mut line = LineTax {
        source: base.source,
        taxability: base.taxability,
        taxable: base.taxable,
        rate_percent: Decimal::ZERO,
        cgst: Decimal::ZERO,
        sgst: Decimal::ZERO,
        utgst: Decimal::ZERO,
        igst: Decimal::ZERO,
        cess: Decimal::ZERO,
    };
    match base.taxability {
        Taxability::Taxable => {}
        Taxability::Exempt | Taxability::NilRated | Taxability::NonGst => {
            return Ok(Outcome::Value(line));
        }
    }
    let Some(rate) = base.rate else {
        return unsupported(
            "GST rate of a taxable line",
            "the item or ledger is taxable but has no rate; set the rate on the master",
        );
    };
    let slab = supported!(find_slab(rules, rate)?);
    line.rate_percent = slab.igst;
    match heads {
        TaxHeads::CgstSgst => {
            line.cgst = percent_of(base.taxable, slab.cgst)?;
            line.sgst = percent_of(base.taxable, slab.sgst)?;
        }
        TaxHeads::CgstUtgst => {
            line.cgst = percent_of(base.taxable, slab.cgst)?;
            line.utgst = percent_of(base.taxable, slab.sgst)?;
        }
        TaxHeads::Igst => {
            line.igst = percent_of(base.taxable, slab.igst)?;
        }
    }
    Ok(Outcome::Value(line))
}

fn param(entry: &PackEntry, key: &str) -> Result<Decimal, GstError> {
    let text = entry.params().get(key).ok_or_else(|| GstError::Pack {
        reason: format!("entry `{}` has no `{key}` parameter", entry.id()),
    })?;
    text.trim().parse::<Decimal>().map_err(|e| GstError::Pack {
        reason: format!(
            "entry `{}`: {key} `{text}` is not a decimal number ({e})",
            entry.id()
        ),
    })
}

/// Finds the verified slab whose IGST percentage equals `rate`. Pending and absent entries are
/// skipped; if nothing verified matches the answer is `Unsupported`.
pub(crate) fn find_slab(rules: &RuleSet, rate: Decimal) -> Result<Outcome<Slab>, GstError> {
    for id in SLAB_IDS {
        let Outcome::Value(entry) = rules.get(id) else {
            continue;
        };
        let total_pct = param(entry, "igst_percent")?;
        if total_pct != rate {
            continue;
        }
        let central_pct = param(entry, "cgst_percent")?;
        let state_pct = param(entry, "sgst_percent")?;
        let split = central_pct
            .checked_add(state_pct)
            .ok_or(MoneyError::Overflow)?;
        if split != total_pct {
            return Err(GstError::Pack {
                reason: format!(
                    "entry `{id}`: cgst_percent {central_pct} + sgst_percent {state_pct} is not igst_percent {total_pct}"
                ),
            });
        }
        return Ok(Outcome::Value(Slab {
            igst: total_pct,
            cgst: central_pct,
            sgst: state_pct,
        }));
    }
    unsupported(
        format!("GST rate {rate}% on {}", rules.date()),
        format!(
            "rule pack {} has no verified rate slab of {rate}% on that date (entries may be pending); update the rule packs or correct the rate",
            rules.version()
        ),
    )
}

/// `percent`% of `taxable`, in exact rupees (no rounding).
fn percent_of(taxable: Paise, percent: Decimal) -> Result<Decimal, GstError> {
    taxable
        .to_rupees()
        .checked_mul(percent)
        .and_then(|x| x.checked_div(Decimal::ONE_HUNDRED))
        .ok_or_else(|| GstError::from(MoneyError::Overflow))
}

/// The tax of one head at each of its rates, in paise, adding up to `total`, the head's tax on the
/// voucher rounded once.
///
/// Each part is rounded half up. Parts rounded on their own can miss the total by a paisa or more
/// (2.504 and 9.004 are 2.50 and 9.00, and the head is 11.508, 11.51); then each part is cut to the
/// paisa and the paise left go to the parts with the largest fractions, the first ones first. So
/// no part is a whole paisa away from its exact tax. No source gives a rule for the parts; this
/// changes no total. When the parts cannot make the total, they are returned as rounded, and the
/// caller's own check fails.
///
/// # Errors
/// [`MoneyError::Overflow`] when an amount does not fit.
pub fn rounded_shares(exact: &[Decimal], total: Paise) -> Result<Vec<Paise>, MoneyError> {
    let round = |rule| -> Result<(Vec<Paise>, Paise), MoneyError> {
        let mut sum = Paise::ZERO;
        let mut parts = Vec::with_capacity(exact.len());
        for part in exact {
            let paise = round_rupees_to_paise(*part, rule)?;
            sum = sum.checked_add(paise)?;
            parts.push(paise);
        }
        Ok((parts, sum))
    };
    let (rounded, sum) = round(RoundingRule::HalfUpToPaise)?;
    if sum == total {
        return Ok(rounded);
    }
    let (mut cut, sum) = round(RoundingRule::Truncate)?;
    let left = usize::try_from(total.checked_sub(sum)?.get()).unwrap_or(usize::MAX);
    if left > exact.len() {
        return Ok(rounded);
    }
    let mut order = Vec::with_capacity(exact.len());
    for (index, (part, paise)) in exact.iter().zip(&cut).enumerate() {
        let fraction = part
            .checked_sub(paise.to_rupees())
            .ok_or(MoneyError::Overflow)?;
        order.push((std::cmp::Reverse(fraction), index));
    }
    order.sort_unstable();
    for (_, index) in order.into_iter().take(left) {
        if let Some(part) = cut.get_mut(index) {
            *part = part.checked_add(Paise::new(1))?;
        }
    }
    Ok(cut)
}

fn head_total(lines: &[LineTax], head: impl Fn(&LineTax) -> Decimal) -> Result<Paise, GstError> {
    let mut sum = Decimal::ZERO;
    for l in lines {
        sum = sum.checked_add(head(l)).ok_or(MoneyError::Overflow)?;
    }
    round_rupees_to_paise(sum, RoundingRule::HalfUpToPaise).map_err(GstError::from)
}

fn assemble(
    lines: Vec<LineTax>,
    heads: TaxHeads,
    pack_version: String,
) -> Result<GstBreakup, GstError> {
    let mut taxable_total = Paise::ZERO;
    for l in &lines {
        taxable_total = taxable_total.checked_add(l.taxable)?;
    }
    let totals = TaxTotals {
        cgst: head_total(&lines, |l| l.cgst)?,
        sgst: head_total(&lines, |l| l.sgst)?,
        utgst: head_total(&lines, |l| l.utgst)?,
        igst: head_total(&lines, |l| l.igst)?,
        cess: head_total(&lines, |l| l.cess)?,
    };
    let mut total = taxable_total;
    for tax in [
        totals.cgst,
        totals.sgst,
        totals.utgst,
        totals.igst,
        totals.cess,
    ] {
        total = total.checked_add(tax)?;
    }
    let rounded = round_rupees_to_paise(total.to_rupees(), RoundingRule::HalfUpToRupee)?;
    let round_off = rounded.checked_sub(total)?;
    Ok(GstBreakup {
        pack_version,
        heads,
        lines,
        taxable_total,
        totals,
        total_before_round_off: total,
        round_off,
        policy: RoundingPolicy::HeadTotalsToPaiseInvoiceToRupee,
    })
}
