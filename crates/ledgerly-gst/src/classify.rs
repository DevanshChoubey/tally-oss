//! Supply classification. **Card G6** implements this module.
//!
//! Frozen interface (plan card G6):
//!
//! ```text
//! pub enum SupplyKind { Taxable, Exempt, NilRated, NonGst, ExportWithPayment, ExportUnderLut, SezWithPayment, SezUnderLut, DeemedExport, Advance }
//! pub fn classify_line(v: &Voucher, line: usize, masters: &Masters, rules: &RuleSet) -> Result<Outcome<SupplyKind>, GstError>;
//! ```
//!
//! # Which line `line` is
//!
//! * Sales, credit-note, purchase and debit-note vouchers entered as **item invoices**: the
//!   position in `Voucher::inventory_lines`.
//! * The same vouchers entered as **accounting invoices**: the position in
//!   `Voucher::ledger_lines`; that ledger must carry a GST classification.
//! * **Receipt** vouchers: the position in `Voucher::ledger_lines` of the party line that carries
//!   the advance bill allocation.
//!
//! A position past the end of the list is a caller bug and a [`GstError::Invalid`].
//!
//! # What is decided
//!
//! The kind says how the line is reported (spec 6.3), not how much tax it bears; tax is G4's.
//!
//! * Domestic supply: the line's taxability on the time of supply (item history or ledger
//!   classification) gives `Taxable`, `Exempt`, `NilRated` or `NonGst`. A line that is `Taxable`
//!   with a rate of exactly 0% is `Unsupported`: whether it is nil-rated is the user's call
//!   (set the taxability to nil-rated).
//! * Recipient overseas (goods, IGST Act s.2(5), s.16(1)(a)) or in an SEZ (s.16(1)(b)):
//!   zero-rated; the supplier's choice of paying IGST or supplying under bond or LUT
//!   (s.16(3)) is never defaulted; it is read from the sales ledger's nature of transaction or
//!   from [`SUPPLY_OPTION_KEY`].
//! * Export of services (IGST Act s.2(6), s.16(1)(a)): a service line to an overseas party
//!   whose voucher states, in [`EXPORT_SERVICE_PLACE_KEY`], that its place of supply under s.13
//!   is outside India, with the s.16(3) choice as for goods. The statement and the Exports
//!   nature are the supplier's declaration: the s.13 sub-section that applies, the payment in
//!   convertible foreign exchange (s.2(6)(iv), received after the invoice) and the distinct-person
//!   test (s.2(6)(v)) are not derived. Law read 2026-12-09 on the CBIC tax information portal
//!   (IGST Act s.2, s.7, s.13): s.13(8)(b), intermediaries at the supplier's location, was
//!   omitted by s.157 of the Finance Act 2026 with effect from 30-3-2026.
//! * Deemed export (CGST Act s.147): a taxable supply to a regular registered recipient that the
//!   voucher marks with the option `deemed_export`. Whether a supply is one of the notified
//!   categories is the user's declaration; it is not derived.
//! * Advance: a receipt voucher line whose bill allocations are all advances.
//!
//! # Exempt goods exported (round s111)
//!
//! IGST Act s.16(1) makes every export and every supply to an SEZ unit or developer a zero-rated
//! supply, and s.16(2) keeps the input credit "notwithstanding that such supply is an exempt
//! supply". CBIC Circular 125/44/2019-GST para 49
//! (<https://cbic-gst.gov.in/pdf/circular-cgst-125.pdf>, read 2026-12-25): for a "zero-rated supply
//! of exempted or non-GST goods, the requirement for furnishing a bond or LUT cannot be insisted
//! upon", and the claim is for export "without payment of Integrated tax". So an exempt or
//! nil-rated line to an overseas or SEZ recipient is [`SupplyKind::ExportUnderLut`] or
//! [`SupplyKind::SezUnderLut`], which stand for *without payment of tax*, whatever choice the
//! voucher or its ledger states, and none is asked. FORM GSTR-1 reports "Exports with or without
//! IGST" in Table 6A and SEZ supplies "with or without IGST" in 6B (instructions as substituted by
//! Notification 26/2022-Central Tax, <https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf>, read
//! 2026-12-25). A line outside GST stays [`SupplyKind::NonGst`].
//!
//! # The supplier's option
//!
//! The accounting product records the s.16(3) choice on the sales ledger, as its GST nature of
//! transaction (`NatureOfTransaction`: "Exports Taxable" and "Sales to SEZ – Taxable" with
//! payment, "Exports – LUT/Bond" and "Sales to SEZ – LUT/Bond" without, "System Inferred" with
//! payment for an SEZ; help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/
//! and /supplies-to-sez-gst/, read 2026-11-29), and the sale takes it from the ledgers it posts
//! to. Imported data, and a deemed export, may instead carry it in
//! `Voucher::extra[SUPPLY_OPTION_KEY]` with the value `with_payment`, `under_lut` or
//! `deemed_export` (see `docs/interface-requests.md`, G6). An unknown value is `Unsupported`, and
//! so are ledgers with different natures, a nature that does not fit the party, and a voucher
//! value that disagrees with the ledger.
//! `under_lut` on a voucher that also posts an IGST amount is `Unsupported` (the two contradict:
//! no tax is charged under LUT, s.16(3)(a)).
//!
//! # Not decided (returns `Unsupported`)
//!
//! Cancelled vouchers and reverse charge; voucher kinds other than the five above; plain Dr/Cr
//! entry; a UIN recipient whose ledger holds no UIN (or also a GSTIN); a customer ledger with no party details (not defaulted to a domestic
//! recipient; a voucher with no party at all is still read as a domestic cash sale); services to
//! an overseas recipient whose voucher does not state the s.13 place of supply, states it in
//! India, or also names an Indian State; that statement on a party not outside India;
//! a supplier whose SEZ status
//! matters (the company's SEZ status is not modelled); inward supplies from a party that is not a
//! regular taxpayer; an option on an inward or advance line; payment before invoice without an
//! explicit supply date; advances from an overseas, SEZ or UIN party; payment vouchers.
//! Whether tax is due on an advance is not decided here: the kind only records that the line is
//! an advance, and the time-of-supply rules (card G12) decide the rest.
//!
//! The company's GST feature switch is not checked here (no company is passed in); G4 checks it.

use ledgerly_core::{Date, DrCr, Outcome};
use ledgerly_model::{
    BaseVoucherKind, BillRefKind, GstHistory, Masters, NatureOfTransaction, RegistrationType,
    StockItem, TaxLedgerKind, Taxability, Voucher, VoucherMode, VoucherStatus,
};

use crate::GstError;
use crate::pack::RuleSet;
use crate::stray_outward::is_money_ledger;
use crate::voucher_label::{registration_not_set, voucher_label};

/// The `Voucher::extra` key that carries the supplier's s.16(3) choice or a deemed-export
/// declaration. Values: `with_payment`, `under_lut`, `deemed_export`.
pub const SUPPLY_OPTION_KEY: &str = "gst_supply_option";

/// The `Voucher::extra` key that states where the place of supply of a service to a recipient
/// outside India is under IGST Act s.13: `outside_india` or `in_india`. Which sub-section of
/// s.13 applies to a service is the supplier's call (the default s.13(2) is the recipient's
/// location; s.13(3), (4), (5) and (8) can put it in India), so it is never derived. Only
/// `outside_india` with an Exports nature or option is an export of services (s.2(6)(iii)).
pub const EXPORT_SERVICE_PLACE_KEY: &str = "export_service_place";

/// The `Voucher::extra` key of an export's shipping bill number (GSTR-1 6A `sbnum`, e-invoice
/// `ExpDtls.ShipBNo`).
pub const EXPORT_SHIPPING_BILL_NO_KEY: &str = "export_shipping_bill_no";
/// The `Voucher::extra` key of an export's shipping bill date, as `yyyy-mm-dd` (GSTR-1 6A
/// `sbdt`, e-invoice `ExpDtls.ShipBDt`).
pub const EXPORT_SHIPPING_BILL_DATE_KEY: &str = "export_shipping_bill_date";
/// The `Voucher::extra` key of an export's port code (GSTR-1 6A `sbpcode`, e-invoice
/// `ExpDtls.Port`).
pub const EXPORT_PORT_CODE_KEY: &str = "export_port_code";
/// The `Voucher::extra` key of an export's two-letter destination country code (e-invoice
/// `ExpDtls.CntCode`).
pub const EXPORT_COUNTRY_CODE_KEY: &str = "export_country_code";

/// How a supply line is classified for returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupplyKind {
    /// Taxable domestic supply.
    Taxable,
    /// Exempt supply.
    Exempt,
    /// Nil-rated supply.
    NilRated,
    /// Outside GST.
    NonGst,
    /// Export of goods or services with payment of IGST.
    ExportWithPayment,
    /// Export of goods or services under bond or letter of undertaking, without payment of IGST.
    ExportUnderLut,
    /// Supply to an SEZ unit or developer with payment of IGST.
    SezWithPayment,
    /// Supply to an SEZ unit or developer under bond or LUT, without payment of IGST.
    SezUnderLut,
    /// Deemed export (CGST Act s.147).
    DeemedExport,
    /// Advance received against a future supply.
    Advance,
}

/// What a voucher's supply option says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SupplyOption {
    /// Nothing stated.
    NotStated,
    /// IGST is paid on a zero-rated supply.
    WithPayment,
    /// Supplied under bond or LUT.
    UnderLut,
    /// A deemed export.
    DeemedExport,
}

/// Whether the supplied thing is goods or a service, where that can be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nature {
    Goods,
    Service,
    Unknown,
}

/// The kind of voucher, as far as classification is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// Sales or credit note: the company supplies.
    Outward,
    /// Purchase or debit note: the party supplies.
    Inward,
    /// Receipt voucher.
    Receipt,
}

/// The recipient of an outward supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recipient {
    /// A regular taxpayer.
    Regular,
    /// Any other domestic recipient, or none recorded (a cash sale).
    OtherDomestic,
    /// An SEZ unit or developer.
    Sez,
    /// A party outside India.
    Overseas,
}

/// What the line itself says.
struct LineFacts {
    taxability: Taxability,
    /// The rate on the master, when there is one.
    rate_is_zero: bool,
    nature: Nature,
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

/// Classifies one line of a voucher (see the module docs for what `line` indexes and what is
/// `Unsupported`).
///
/// `rules` must be the rule set selected for [`Masters::rate_day`] (`supply_date` when set, the
/// original document's date on a purchase or a note that gives it, otherwise the voucher date).
///
/// # Errors
/// * [`GstError::NotFound`] when the voucher refers to a voucher type, party, ledger or stock
///   item that is not in `masters`.
/// * [`GstError::Invalid`] when `line` is past the end of the voucher's lines, an item has several
///   GST detail entries from the same date, or `rules` was selected for another date than the
///   time of supply.
pub fn classify_line(
    v: &Voucher,
    line: usize,
    masters: &Masters,
    rules: &RuleSet,
) -> Result<Outcome<SupplyKind>, GstError> {
    let direction = supported!(check_scope(v, masters)?);
    let tos = match direction {
        Direction::Outward | Direction::Inward => {
            let _ = supported!(time_of_supply(v));
            masters.rate_day(v)
        }
        Direction::Receipt => v.date,
    };
    if rules.date() != tos {
        return Err(invalid(
            "rules",
            format!(
                "the rule set is for {} but the voucher takes the rates of {tos}",
                rules.date()
            ),
        ));
    }
    let option = supported!(read_option(v));
    match direction {
        Direction::Receipt => classify_advance(v, line, masters, option),
        Direction::Outward => {
            let facts = supported!(line_facts(v, line, masters, tos)?);
            classify_outward(v, masters, &facts, option)
        }
        Direction::Inward => {
            let facts = supported!(line_facts(v, line, masters, tos)?);
            classify_inward(v, masters, &facts, option)
        }
    }
}

fn check_scope(v: &Voucher, masters: &Masters) -> Result<Outcome<Direction>, GstError> {
    match v.status {
        VoucherStatus::Cancelled => {
            return unsupported(
                "classification of a cancelled voucher",
                "a cancelled voucher has no amounts and no supply",
            );
        }
        VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => {}
    }
    if v.reverse_charge {
        return unsupported(
            "classification under reverse charge",
            "reverse charge supplies are not classified here",
        );
    }
    let voucher_type = masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| not_found(format!("voucher type {}", v.type_id.0)))?;
    let direction = match voucher_type.base {
        BaseVoucherKind::Sales | BaseVoucherKind::CreditNote => Direction::Outward,
        // A debit note raised on a customer is an outward document (round s105); a purchase
        // return is inward.
        BaseVoucherKind::DebitNote if v.rare.customer_debit_note => Direction::Outward,
        BaseVoucherKind::Purchase | BaseVoucherKind::DebitNote => Direction::Inward,
        BaseVoucherKind::Receipt => return Ok(Outcome::Value(Direction::Receipt)),
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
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
                format!("classification of a {:?} voucher", voucher_type.base),
                "only sales, credit-note, purchase, debit-note and receipt vouchers are classified",
            );
        }
    };
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => Ok(Outcome::Value(direction)),
        VoucherMode::AsVoucher => unsupported(
            "classification of a voucher entered as plain Dr/Cr lines",
            "enter it as an invoice so that supply lines can be identified",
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

fn read_option(v: &Voucher) -> Outcome<SupplyOption> {
    let Some(text) = v.rare.extra.get(SUPPLY_OPTION_KEY) else {
        return Outcome::Value(SupplyOption::NotStated);
    };
    match text.trim() {
        "with_payment" => Outcome::Value(SupplyOption::WithPayment),
        "under_lut" => Outcome::Value(SupplyOption::UnderLut),
        "deemed_export" => Outcome::Value(SupplyOption::DeemedExport),
        other => Outcome::unsupported(
            format!("supply option `{other}`"),
            "the value must be with_payment, under_lut or deemed_export",
        ),
    }
}

/// Where a service's place of supply is under IGST Act s.13, as the voucher states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServicePlace {
    /// Outside India.
    OutsideIndia,
    /// In India.
    InIndia,
}

fn read_service_place(v: &Voucher) -> Outcome<Option<ServicePlace>> {
    let Some(text) = v.rare.extra.get(EXPORT_SERVICE_PLACE_KEY) else {
        return Outcome::Value(None);
    };
    match text.trim() {
        "outside_india" => Outcome::Value(Some(ServicePlace::OutsideIndia)),
        "in_india" => Outcome::Value(Some(ServicePlace::InIndia)),
        other => Outcome::unsupported(
            format!("service place of supply `{other}`"),
            "the value must be outside_india or in_india",
        ),
    }
}

fn line_facts(
    v: &Voucher,
    line: usize,
    masters: &Masters,
    tos: Date,
) -> Result<Outcome<LineFacts>, GstError> {
    match v.mode {
        VoucherMode::ItemInvoice => {
            let inv = v.inventory_lines.get(line).ok_or_else(|| {
                invalid(
                    "line",
                    format!(
                        "line {line} is past the {} inventory lines of the voucher",
                        v.inventory_lines.len()
                    ),
                )
            })?;
            let item = masters
                .stock_items
                .get(&inv.item)
                .ok_or_else(|| not_found(format!("stock item {}", inv.item.0)))?;
            let history = supported!(item_history(item, tos)?);
            let nature = match item.hsn.as_ref().map(ledgerly_core::Hsn::is_sac) {
                Some(true) => Nature::Service,
                Some(false) => Nature::Goods,
                None => Nature::Unknown,
            };
            Ok(Outcome::Value(LineFacts {
                taxability: history.taxability,
                rate_is_zero: history.rate_percent.is_some_and(|r| r.0.is_zero()),
                nature,
            }))
        }
        VoucherMode::AccountingInvoice => {
            let l = v.ledger_lines.get(line).ok_or_else(|| {
                invalid(
                    "line",
                    format!(
                        "line {line} is past the {} ledger lines of the voucher",
                        v.ledger_lines.len()
                    ),
                )
            })?;
            let ledger = masters
                .ledgers
                .get(&l.ledger)
                .ok_or_else(|| not_found(format!("ledger {}", l.ledger.0)))?;
            let Some(class) = &ledger.gst else {
                return unsupported(
                    "classification of a ledger line without a GST classification",
                    format!(
                        "ledger `{}` has no GST details; set its taxability or pick the sales or purchase ledger",
                        ledger.name
                    ),
                );
            };
            let nature = match class.hsn.as_ref().map(ledgerly_core::Hsn::is_sac) {
                Some(true) => Nature::Service,
                Some(false) => Nature::Goods,
                None => Nature::Unknown,
            };
            Ok(Outcome::Value(LineFacts {
                taxability: class.taxability,
                rate_is_zero: class.rate_percent.is_some_and(|r| r.0.is_zero()),
                nature,
            }))
        }
        VoucherMode::AsVoucher => unsupported(
            "classification of a voucher entered as plain Dr/Cr lines",
            "enter it as an invoice so that supply lines can be identified",
        ),
    }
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
            format!("GST details of item `{}` on {tos}", item.name),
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

/// The kind a domestic line has from its taxability alone.
fn by_taxability(facts: &LineFacts) -> Outcome<SupplyKind> {
    match facts.taxability {
        Taxability::Taxable if facts.rate_is_zero => Outcome::unsupported(
            "a taxable line with a 0% rate",
            "a 0% rate is nil-rated supply; set the taxability to nil-rated or give the rate",
        ),
        Taxability::Taxable => Outcome::Value(SupplyKind::Taxable),
        Taxability::Exempt => Outcome::Value(SupplyKind::Exempt),
        Taxability::NilRated => Outcome::Value(SupplyKind::NilRated),
        Taxability::NonGst => Outcome::Value(SupplyKind::NonGst),
    }
}

fn recipient_of(v: &Voucher, masters: &Masters) -> Result<Outcome<Recipient>, GstError> {
    let Some(party_id) = v.party else {
        return Ok(Outcome::Value(Recipient::OtherDomestic));
    };
    let party = masters
        .ledgers
        .get(&party_id)
        .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
    // A party ledger without details is not known to be domestic: it could be an overseas or SEZ
    // recipient, which changes the kind of every line. It is not defaulted to a domestic recipient.
    // Cash or a bank as the party is no person at all: a cash sale (round s110).
    let Some(details) = party.party_on(masters.supply_day(v)) else {
        if is_money_ledger(masters, party) {
            return Ok(Outcome::Value(Recipient::OtherDomestic));
        }
        return unsupported(
            "classification of a supply to a ledger without party details",
            format!(
                "{}: {}",
                voucher_label(v),
                registration_not_set(&party.name)
            ),
        );
    };
    match details.registration {
        RegistrationType::Regular => Ok(Outcome::Value(Recipient::Regular)),
        RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer => Ok(Outcome::Value(Recipient::OtherDomestic)),
        RegistrationType::Sez => Ok(Outcome::Value(Recipient::Sez)),
        RegistrationType::Overseas => Ok(Outcome::Value(Recipient::Overseas)),
        // A UIN holder is not a registered person (CGST Act s.2(94)); the supply is a domestic
        // taxable one, reported in GSTR-1 table 4 ("registered persons (including UIN-holders)")
        // under its UIN. The ledger must hold that UIN, and no GSTIN.
        RegistrationType::Uin => match (&details.uin, &details.gstin) {
            (Some(_), None) => Ok(Outcome::Value(Recipient::OtherDomestic)),
            (None, _) => unsupported(
                "supply to a UIN holder with no UIN on the party ledger",
                format!(
                    "party `{}` is marked as a UIN holder but its ledger holds no UIN; add it",
                    party.name
                ),
            ),
            (Some(_), Some(_)) => unsupported(
                "supply to a UIN holder whose ledger also holds a GSTIN",
                format!(
                    "party `{}` is marked as a UIN holder and carries a GSTIN; a UIN holder has a UIN only, so fix the party",
                    party.name
                ),
            ),
        },
    }
}

fn classify_outward(
    v: &Voucher,
    masters: &Masters,
    facts: &LineFacts,
    option: SupplyOption,
) -> Result<Outcome<SupplyKind>, GstError> {
    let recipient = supported!(recipient_of(v, masters)?);
    let service_place = supported!(read_service_place(v));
    if service_place.is_some() && recipient != Recipient::Overseas {
        return unsupported(
            "a service's place of supply under s.13 on this party",
            "IGST Act s.13 decides the place of supply only where the recipient is outside India \
             (s.13(1)); remove the statement or choose the party outside India",
        );
    }
    let option = supported!(with_ledger_nature(v, masters, option, recipient));
    match option {
        SupplyOption::DeemedExport => match recipient {
            Recipient::Regular => match facts.taxability {
                Taxability::Taxable if facts.rate_is_zero => Ok(by_taxability(facts)),
                Taxability::Taxable => Ok(Outcome::Value(SupplyKind::DeemedExport)),
                Taxability::Exempt | Taxability::NilRated | Taxability::NonGst => unsupported(
                    "deemed export of a line that is not taxable",
                    "only taxable supplies are classified as deemed exports",
                ),
            },
            Recipient::OtherDomestic | Recipient::Sez | Recipient::Overseas => unsupported(
                "deemed export to this recipient",
                "a deemed export is a supply to a regular registered recipient (CGST Act s.147)",
            ),
        },
        SupplyOption::WithPayment | SupplyOption::UnderLut => {
            let with_payment = option == SupplyOption::WithPayment;
            match recipient {
                Recipient::Overseas | Recipient::Sez => {
                    supported!(lut_consistent(v, masters, option)?);
                    Ok(zero_rated(v, facts, recipient, with_payment, service_place))
                }
                Recipient::Regular | Recipient::OtherDomestic => unsupported(
                    "payment or LUT option on a domestic supply",
                    "the s.16(3) choice applies only to exports and supplies to an SEZ",
                ),
            }
        }
        SupplyOption::NotStated => match recipient {
            Recipient::Overseas | Recipient::Sez => match facts.taxability {
                // outside GST whether or not the recipient is abroad: nothing to choose
                Taxability::NonGst => Ok(Outcome::Value(SupplyKind::NonGst)),
                // no tax to pay and no LUT needed: nothing to choose either
                Taxability::Exempt | Taxability::NilRated => {
                    Ok(zero_rated(v, facts, recipient, false, service_place))
                }
                Taxability::Taxable => unsupported(
                    "zero-rated supply without the payment or LUT choice",
                    "the supplier chooses between paying IGST and supplying under bond or LUT (IGST Act s.16(3)); the voucher does not say which",
                ),
            },
            Recipient::Regular | Recipient::OtherDomestic => Ok(by_taxability(facts)),
        },
    }
}

/// The supply option once the sales ledgers' nature of transaction is read: the accounting
/// product records an export or an SEZ supply through it ("Exports Taxable", "Exports – LUT/Bond",
/// "Sales to SEZ – Taxable", "Sales to SEZ – LUT/Bond"; "System Inferred" for a taxable SEZ
/// supply; help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/
/// and /supplies-to-sez-gst/, read 2026-11-29). Ledgers with different natures, a nature that does
/// not fit the party, or a voucher option (imported data) that disagrees with the ledger are
/// `Unsupported`: nothing is picked.
fn with_ledger_nature(
    v: &Voucher,
    masters: &Masters,
    option: SupplyOption,
    recipient: Recipient,
) -> Outcome<SupplyOption> {
    let natures: std::collections::BTreeSet<NatureOfTransaction> = v
        .inventory_lines
        .iter()
        .filter_map(|l| l.ledger)
        .chain(v.ledger_lines.iter().map(|l| l.ledger))
        .filter_map(|id| masters.ledgers.get(&id))
        .filter_map(|l| l.gst.as_ref().and_then(|g| g.nature))
        .collect();
    let mut it = natures.iter();
    let Some(&nature) = it.next() else {
        return Outcome::Value(option);
    };
    if it.next().is_some() {
        return Outcome::unsupported(
            "sales ledgers with different natures of transaction",
            "one invoice is either with or without payment of IGST (IGST Act s.16(3)); use sales ledgers with one nature of transaction",
        );
    }
    let mismatch = || {
        Outcome::unsupported(
            format!("nature of transaction {nature:?} on this party"),
            "the sales ledger's nature of transaction names an export, a supply to an SEZ or a deemed export (to a regular registered person, CGST Act s.147), and the party is not one; choose a sales ledger that fits the party",
        )
    };
    let from_ledger = match (nature, recipient) {
        (
            NatureOfTransaction::SystemInferred | NatureOfTransaction::SalesToSezTaxable,
            Recipient::Sez,
        )
        | (NatureOfTransaction::ExportsTaxable, Recipient::Overseas) => SupplyOption::WithPayment,
        (
            NatureOfTransaction::SystemInferred,
            Recipient::Overseas | Recipient::Regular | Recipient::OtherDomestic,
        ) => SupplyOption::NotStated,
        (NatureOfTransaction::ExportsLutBond, Recipient::Overseas)
        | (NatureOfTransaction::SalesToSezLutBond, Recipient::Sez) => SupplyOption::UnderLut,
        (
            NatureOfTransaction::ExportsTaxable | NatureOfTransaction::ExportsLutBond,
            Recipient::Sez | Recipient::Regular | Recipient::OtherDomestic,
        )
        | (
            NatureOfTransaction::SalesToSezTaxable | NatureOfTransaction::SalesToSezLutBond,
            Recipient::Overseas | Recipient::Regular | Recipient::OtherDomestic,
        )
        | (
            NatureOfTransaction::DeemedExportsTaxable
            | NatureOfTransaction::IntrastateDeemedExportsTaxable,
            Recipient::Overseas | Recipient::Sez | Recipient::OtherDomestic,
        ) => return mismatch(),
        // Round s67: either deemed-exports nature declares a deemed export; the taxes follow the
        // place of supply (IGST Act ss.7 and 8), whichever of the two names it.
        (
            NatureOfTransaction::DeemedExportsTaxable
            | NatureOfTransaction::IntrastateDeemedExportsTaxable,
            Recipient::Regular,
        ) => SupplyOption::DeemedExport,
    };
    match (option, from_ledger) {
        (SupplyOption::NotStated, from_ledger) => Outcome::Value(from_ledger),
        (option, SupplyOption::NotStated) => Outcome::Value(option),
        (option, from_ledger) if option == from_ledger => Outcome::Value(option),
        (SupplyOption::WithPayment | SupplyOption::UnderLut | SupplyOption::DeemedExport, _) => {
            Outcome::unsupported(
                "the voucher's supply option and the sales ledger's nature of transaction",
                "they disagree on payment of IGST (IGST Act s.16(3)); correct one of them",
            )
        }
    }
}

/// The kind of a zero-rated line, given a recipient that is overseas or in an SEZ.
fn zero_rated(
    v: &Voucher,
    facts: &LineFacts,
    recipient: Recipient,
    with_payment: bool,
    service_place: Option<ServicePlace>,
) -> Outcome<SupplyKind> {
    match facts.taxability {
        Taxability::NonGst => return Outcome::Value(SupplyKind::NonGst),
        Taxability::Taxable | Taxability::Exempt | Taxability::NilRated => {}
    }
    // An exempt or nil-rated export or SEZ supply bears no tax, so it is never on payment of
    // IGST (module docs, *Exempt goods exported*).
    let with_payment = with_payment && facts.taxability == Taxability::Taxable;
    if facts.taxability == Taxability::Taxable && facts.rate_is_zero {
        return Outcome::unsupported(
            "a taxable line with a 0% rate",
            "a 0% rate is nil-rated supply; set the taxability to nil-rated or give the rate",
        );
    }
    match recipient {
        Recipient::Overseas => match facts.nature {
            // s.2(5) export of goods; s.16(1)(a)
            Nature::Goods if with_payment => Outcome::Value(SupplyKind::ExportWithPayment),
            Nature::Goods => Outcome::Value(SupplyKind::ExportUnderLut),
            // s.2(6): an export of services; s.16(1)(a)
            Nature::Service => match (service_place, v.place_of_supply) {
                (Some(ServicePlace::OutsideIndia), None) if with_payment => {
                    Outcome::Value(SupplyKind::ExportWithPayment)
                }
                (Some(ServicePlace::OutsideIndia), None) => {
                    Outcome::Value(SupplyKind::ExportUnderLut)
                }
                (Some(ServicePlace::OutsideIndia), Some(state)) => Outcome::unsupported(
                    "service to a recipient outside India",
                    format!(
                        "the voucher says the place of supply is outside India and also names {} \
                         as its place of supply; correct one of them",
                        state.name()
                    ),
                ),
                (Some(ServicePlace::InIndia), _) => Outcome::unsupported(
                    "service to a recipient outside India with its place of supply in India",
                    "under IGST Act s.13(3), (4), (5) or (8) the place of supply is in India, so the \
                     supply is not an export of services (s.2(6)(iii)); the tax on it is not worked \
                     out",
                ),
                (None, _) => Outcome::unsupported(
                    "service to a recipient outside India",
                    "state whether its place of supply under IGST Act s.13 is outside India; only \
                     then is it an export of services (s.2(6)). An intermediary's service before \
                     30-3-2026 had its place of supply at the supplier's location (s.13(8)(b), \
                     omitted by s.157 of the Finance Act 2026)",
                ),
            },
            Nature::Unknown => Outcome::unsupported(
                "supply to a recipient outside India of unknown nature",
                "set the HSN or SAC on the item or ledger so that goods and services can be told apart",
            ),
        },
        // s.16(1)(b): goods and services to an SEZ are both zero-rated
        Recipient::Sez if with_payment => Outcome::Value(SupplyKind::SezWithPayment),
        Recipient::Sez => Outcome::Value(SupplyKind::SezUnderLut),
        Recipient::Regular | Recipient::OtherDomestic => Outcome::unsupported(
            "zero-rating of a domestic supply",
            "only overseas and SEZ recipients are zero-rated",
        ),
    }
}

/// `under_lut` contradicts an IGST amount on the same voucher (IGST Act s.16(3)(a): no tax is
/// charged on a supply under bond or LUT).
fn lut_consistent(
    v: &Voucher,
    masters: &Masters,
    option: SupplyOption,
) -> Result<Outcome<()>, GstError> {
    match option {
        SupplyOption::WithPayment | SupplyOption::NotStated | SupplyOption::DeemedExport => {
            return Ok(Outcome::Value(()));
        }
        SupplyOption::UnderLut => {}
    }
    for l in &v.ledger_lines {
        let ledger = masters
            .ledgers
            .get(&l.ledger)
            .ok_or_else(|| not_found(format!("ledger {}", l.ledger.0)))?;
        let is_igst = ledger.tax.is_some_and(|t| t.kind == TaxLedgerKind::Igst);
        if is_igst && !l.amount.amount.is_zero() {
            return unsupported(
                "supply under LUT with IGST charged",
                "the voucher posts IGST but is marked under_lut; no tax is charged under bond or LUT (IGST Act s.16(3)(a)); fix one of them",
            );
        }
    }
    Ok(Outcome::Value(()))
}

fn classify_inward(
    v: &Voucher,
    masters: &Masters,
    facts: &LineFacts,
    option: SupplyOption,
) -> Result<Outcome<SupplyKind>, GstError> {
    match option {
        SupplyOption::NotStated => {}
        SupplyOption::WithPayment | SupplyOption::UnderLut | SupplyOption::DeemedExport => {
            return unsupported(
                "supply option on a purchase or debit note",
                "the option describes an outward supply; remove it",
            );
        }
    }
    let Some(party_id) = v.party else {
        return unsupported(
            "classification of a purchase without a party",
            "set the supplier as the party",
        );
    };
    let party = masters
        .ledgers
        .get(&party_id)
        .ok_or_else(|| not_found(format!("party ledger {}", party_id.0)))?;
    let Some(details) = party.party_on(masters.supply_day(v)) else {
        return unsupported(
            "classification of a purchase from a ledger without party details",
            crate::stray_outward::supplier_unknown(masters, party),
        );
    };
    match details.registration {
        RegistrationType::Regular => Ok(by_taxability(facts)),
        RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer
        | RegistrationType::Sez
        | RegistrationType::Overseas
        | RegistrationType::Uin => unsupported(
            format!(
                "classification of a purchase from a {:?} supplier",
                details.registration
            ),
            "only purchases from regular taxpayers are classified; bills of supply, reverse charge, imports and SEZ supplies are not",
        ),
    }
}

fn classify_advance(
    v: &Voucher,
    line: usize,
    masters: &Masters,
    option: SupplyOption,
) -> Result<Outcome<SupplyKind>, GstError> {
    match option {
        SupplyOption::NotStated => {}
        SupplyOption::WithPayment | SupplyOption::UnderLut | SupplyOption::DeemedExport => {
            return unsupported(
                "supply option on a receipt",
                "the option describes a supply, not an advance; remove it",
            );
        }
    }
    let l = v.ledger_lines.get(line).ok_or_else(|| {
        invalid(
            "line",
            format!(
                "line {line} is past the {} ledger lines of the voucher",
                v.ledger_lines.len()
            ),
        )
    })?;
    let advances = l
        .bills
        .iter()
        .filter(|b| b.kind == BillRefKind::Advance)
        .count();
    if advances == 0 {
        return unsupported(
            "classification of a receipt line that is not an advance",
            "only a line with an advance bill allocation is classified as an advance",
        );
    }
    if advances != l.bills.len() {
        return unsupported(
            "a receipt line that is partly advance and partly against bills",
            "split the receipt so that the advance is on its own line",
        );
    }
    if l.amount.side != DrCr::Cr {
        return unsupported(
            "an advance on the debit side of a receipt",
            "an advance received credits the party",
        );
    }
    let ledger = masters
        .ledgers
        .get(&l.ledger)
        .ok_or_else(|| not_found(format!("ledger {}", l.ledger.0)))?;
    let Some(details) = ledger.party_on(v.date) else {
        return unsupported(
            "an advance on a ledger without party details",
            "the payer's registration is not on the ledger; add it",
        );
    };
    match details.registration {
        RegistrationType::Regular
        | RegistrationType::Composition
        | RegistrationType::Unregistered
        | RegistrationType::Consumer => Ok(Outcome::Value(SupplyKind::Advance)),
        RegistrationType::Sez | RegistrationType::Overseas | RegistrationType::Uin => unsupported(
            format!("an advance from a {:?} party", details.registration),
            "advances from SEZ, overseas and UIN parties are not classified",
        ),
    }
}
