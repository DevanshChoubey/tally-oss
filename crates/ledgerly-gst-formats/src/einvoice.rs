//! e-Invoice INV-01 JSON and local validation. **Card F4** implements this module.
//!
//! Frozen interface (plan card F4):
//!
//! ```text
//! pub struct EInvoice { .. }
//! pub fn einvoice_to_json(e: &EInvoice) -> Result<String, FormatError>;
//! pub fn validate_einvoice(e: &EInvoice) -> Result<(), Vec<FormatError>>;
//! ```
//!
//! The JSON follows the NIC INV-01 schema, version 1.1, or 1.2 for a document dated from
//! 1 January 2027 ([`crate::einvoice_version`]) (notified under N.60/2020-CT; reproduced by
//! ICAI, see `docs/research/04-gst.md` section 2.13). The field names, the key order and the party
//! length limits (`Addr2` 3 to 100; `Loc` 3 to 50 for the seller, 3 to 100 for the recipient) were
//! checked against the NIC e-Invoice sandbox schema page,
//! <https://einv-apisandbox.nic.in/version1.03/generate-irn.html>, read 2026-11-26. The other limits
//! are still as recalled from the schema: check them against that page before release.
//!
//! Validation is local and strict: amounts that must equal a sum are compared exactly, in paise,
//! because the IRP's rounding tolerance is unconfirmed (research 04, section 2.13). A strict check
//! can reject a document the IRP would accept; it never accepts a document with a wrong total.
//!
//! Item arithmetic is checked against the rounding-independent window: an amount that is an exact
//! decimal product (`Qty x UnitPrice` for `TotAmt`, `AssAmt x rate` for each tax head, with CGST
//! and SGST at half the GST rate on an intra-state supply) must equal that product rounded to
//! whole paise by any rule, that is its floor or its ceiling. These two rules are recalled from
//! the schema, not yet quoted from it (rule A5), so their tests are pending.
//!
//! Round s23 added the export and reverse-charge supply types (`EXPWP`, `EXPWOP`, `RCMDOM`,
//! `RCMIMP`) with the party rules of validations 16, 21 and 40 to 50, `RefDtls.PrecDocDtls`,
//! `ExpDtls` and `EwbDtls`, each checked against the JSON schema on the same page (read
//! 2026-11-27, raw HTML).
//!
//! `ShipDtls` (round s111). FORM GST INV-1, annexure A 1.0 "Ship To Details"
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-B-Forms.pdf>, read 2026-12-25): the
//! block is optional (7.1, 0..1); in it the legal name (100 characters), address 1 (100), place (100),
//! PIN code (a number of 6 digits) and State code are mandatory, the trade name, GSTIN and address 2
//! optional. The form names no JSON keys. The accounting product's table of the tags it sends gives
//! them: `ShipDtls` with `Gstin`, `LglNm` (3 to 100 characters), `Addr1` (1 to 100), `Addr2` (3 to 100),
//! `Loc` (3 to 100), `Pin` (six digits) and `Stcd`, after `BuyerDtls` and `DispDtls`
//! (<https://help.tallysolutions.com/e-invoice-faq/>, "What are the validations implemented in e-Invoice
//! and e-Way Bill?", read 2026-12-25).
//!
//! Not modelled (a document needing them cannot be expressed, rather than being written wrongly):
//! the foreign-currency total (`ValDtls.TotInvValFc`), `DispDtls`, `PayDtls`,
//! `RefDtls.DocPerdDtls` and `ContrDtls`, `AddlDocDtls`, `ItemList.OrgCntry` (so an RCM import
//! cannot pass validation 49 yet), item batch and attribute details, item-level other charges,
//! non-ad-valorem cess, and `PreTaxVal`. Not checked (pending, no
//! derivable rule): the cess heads per item, the allowed GST rate list, and the earliest document
//! date. `TotAmt` is not checked when `Qty` is absent.

use ledgerly_core::{Gstin, Hsn, MoneyError, Paise, StateCode};
use rust_decimal::Decimal;
use time::Date;

use crate::FormatError;
use crate::einvoice_version::schema_version;

/// `TranDtls.SupTyp`: the kind of supply.
///
/// The codes are the schema page's `SupTyp` list (read 2026-11-27). `SEZWPA` and `SEZWPNA` (the
/// split of SEZ with payment, validations 51 and 52) are not modelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyType {
    /// Business to business.
    B2b,
    /// Supply to a SEZ with payment of tax.
    Sezwp,
    /// Supply to a SEZ without payment of tax.
    Sezwop,
    /// Export with payment of IGST.
    Expwp,
    /// Export without payment of IGST (under bond or LUT).
    Expwop,
    /// Deemed export.
    Dexp,
    /// Reverse charge, domestic: the recipient's self invoice for a supply from an unregistered
    /// person (validations 40 to 47).
    Rcmdom,
    /// Reverse charge, import of services (validations 40 to 50).
    Rcmimp,
}

impl SupplyType {
    /// The schema code.
    pub const fn code(self) -> &'static str {
        match self {
            SupplyType::B2b => "B2B",
            SupplyType::Sezwp => "SEZWP",
            SupplyType::Sezwop => "SEZWOP",
            SupplyType::Expwp => "EXPWP",
            SupplyType::Expwop => "EXPWOP",
            SupplyType::Dexp => "DEXP",
            SupplyType::Rcmdom => "RCMDOM",
            SupplyType::Rcmimp => "RCMIMP",
        }
    }

    /// Whether the supply is a direct export (validation 21: the recipient is `URP`, state and
    /// place of supply 96, PIN 999999).
    pub const fn is_export(self) -> bool {
        match self {
            SupplyType::Expwp | SupplyType::Expwop => true,
            SupplyType::B2b
            | SupplyType::Sezwp
            | SupplyType::Sezwop
            | SupplyType::Dexp
            | SupplyType::Rcmdom
            | SupplyType::Rcmimp => false,
        }
    }

    /// Whether the supply is a reverse-charge self invoice registered by the recipient
    /// (validations 40 to 44: the supplier is `URP` and `RegRev` is `Y`).
    pub const fn is_rcm_self_invoice(self) -> bool {
        match self {
            SupplyType::Rcmdom | SupplyType::Rcmimp => true,
            SupplyType::B2b
            | SupplyType::Sezwp
            | SupplyType::Sezwop
            | SupplyType::Expwp
            | SupplyType::Expwop
            | SupplyType::Dexp => false,
        }
    }

    /// Whether the supply is zero rated without payment of tax, so the items' IGST is zero
    /// while `GstRt` carries the rate (calculation note on EXPWOP and SEZWOP).
    pub const fn without_payment(self) -> bool {
        match self {
            SupplyType::Expwop | SupplyType::Sezwop => true,
            SupplyType::B2b
            | SupplyType::Sezwp
            | SupplyType::Expwp
            | SupplyType::Dexp
            | SupplyType::Rcmdom
            | SupplyType::Rcmimp => false,
        }
    }
}

/// A state code as the schema writes it: a GST state code, or 96 for a place outside India
/// (validation 21; `Pos` is "96" when the place of supply lies outside the country).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EInvState {
    /// A state or territory of India.
    State(StateCode),
    /// Outside India (code 96).
    OtherCountry,
}

impl EInvState {
    /// The two-digit code written to `Stcd` or `Pos`.
    #[must_use]
    pub fn code(self) -> String {
        match self {
            EInvState::State(s) => format!("{:02}", s.get()),
            EInvState::OtherCountry => "96".to_owned(),
        }
    }
}

/// `DocDtls.Typ`: the document type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocType {
    /// Tax invoice.
    Invoice,
    /// Credit note.
    CreditNote,
    /// Debit note.
    DebitNote,
}

impl DocType {
    /// The schema code.
    pub const fn code(self) -> &'static str {
        match self {
            DocType::Invoice => "INV",
            DocType::CreditNote => "CRN",
            DocType::DebitNote => "DBN",
        }
    }
}

/// A supplier, recipient or ship-to block (`SellerDtls`, `BuyerDtls` or `ShipDtls`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvParty {
    /// `Gstin`; `None` is written as `URP` (an unregistered person: the recipient of a direct
    /// export, the supplier of a reverse-charge self invoice, or an unregistered person the goods
    /// are shipped to).
    pub gstin: Option<Gstin>,
    /// `LglNm`, 3 to 100 characters.
    pub legal_name: String,
    /// `TrdNm`, 3 to 100 characters when present.
    pub trade_name: Option<String>,
    /// `Addr1`, 1 to 100 characters.
    pub address1: String,
    /// `Addr2`, 3 to 100 characters when present.
    pub address2: Option<String>,
    /// `Loc`, 3 to 50 characters for the seller and 3 to 100 for the recipient.
    pub location: String,
    /// `Pin`, a 6-digit code from 100000 to 999999.
    pub pin: u32,
    /// `Stcd`; must match the first two characters of the GSTIN.
    pub state: EInvState,
    /// `Ph`, 6 to 12 digits when present.
    pub phone: Option<String>,
    /// `Em`, 6 to 100 characters containing `@` when present.
    pub email: Option<String>,
}

/// One `ItemList` entry. Amounts are paise; `SlNo` is the position in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvItem {
    /// `PrdDesc`, 3 to 300 characters when present.
    pub description: Option<String>,
    /// `IsServc`; must agree with the code (a SAC starts with `99`).
    pub is_service: bool,
    /// `HsnCd`.
    pub hsn: Hsn,
    /// `Qty`, at most 3 decimal places, not negative.
    pub quantity: Option<Decimal>,
    /// `FreeQty`, at most 3 decimal places, not negative.
    pub free_quantity: Option<Decimal>,
    /// `Unit` (a UQC code), 3 to 8 characters when present.
    pub unit: Option<String>,
    /// `UnitPrice` in rupees, at most 3 decimal places, not negative.
    pub unit_price: Decimal,
    /// `TotAmt`: gross amount before discount.
    pub gross_amount: Paise,
    /// `Discount`.
    pub discount: Paise,
    /// `AssAmt`: taxable value; must equal `gross_amount - discount`.
    pub assessable: Paise,
    /// `GstRt` in percent, at most 3 decimal places.
    pub gst_rate: Decimal,
    /// `IgstAmt`.
    pub igst: Paise,
    /// `CgstAmt`.
    pub cgst: Paise,
    /// `SgstAmt`.
    pub sgst: Paise,
    /// `CesAmt` (ad valorem cess).
    pub cess: Paise,
    /// `StateCesAmt` (ad valorem state cess).
    pub state_cess: Paise,
    /// `TotItemVal`: taxable value plus every tax amount of the item.
    pub total: Paise,
}

/// The `ValDtls` block. Tax and value totals must equal the sums over the items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvTotals {
    /// `AssVal`: sum of item taxable values.
    pub assessable: Paise,
    /// `CgstVal`.
    pub cgst: Paise,
    /// `SgstVal`.
    pub sgst: Paise,
    /// `IgstVal`.
    pub igst: Paise,
    /// `CesVal`.
    pub cess: Paise,
    /// `StCesVal`.
    pub state_cess: Paise,
    /// `Discount`: document-level discount, separate from item discounts.
    pub discount: Paise,
    /// `OthChrg`: document-level other charges.
    pub other_charges: Paise,
    /// `RndOffAmt`: rounding adjustment, may be negative.
    pub round_off: Paise,
    /// `TotInvVal`: `assessable + taxes + other_charges - discount + round_off`.
    pub total: Paise,
}

/// An e-invoice document in INV-01 shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EInvoice {
    /// `TranDtls.SupTyp`.
    pub supply_type: SupplyType,
    /// `TranDtls.RegRev`: tax payable on reverse charge.
    pub reverse_charge: bool,
    /// `TranDtls.EcmGstin`: the e-commerce operator, when the supply goes through one.
    pub ecom_gstin: Option<Gstin>,
    /// `TranDtls.IgstOnIntra`: IGST charged on an intra-state supply.
    pub igst_on_intra: bool,
    /// `DocDtls.Typ`.
    pub doc_type: DocType,
    /// `DocDtls.No`: 1 to 16 characters, first `a-zA-Z1-9`, then `a-zA-Z0-9/-`.
    pub doc_no: String,
    /// `DocDtls.Dt`.
    pub doc_date: Date,
    /// `SellerDtls`.
    pub seller: EInvParty,
    /// `BuyerDtls`.
    pub buyer: EInvParty,
    /// `BuyerDtls.Pos`: place of supply.
    pub place_of_supply: EInvState,
    /// `ShipDtls`: who and where the supply is delivered to, when not the buyer at its address
    /// (round s111). `None` writes none; a `gstin` of `None` is written as `URP`.
    pub ship_to: Option<EInvParty>,
    /// `ItemList`: 1 to 1000 items.
    pub items: Vec<EInvItem>,
    /// `ValDtls`.
    pub totals: EInvTotals,
    /// `RefDtls.PrecDocDtls`: the invoices a credit or debit note refers to. Empty writes no
    /// `RefDtls`.
    pub preceding: Vec<PrecedingDoc>,
    /// `ExpDtls`: export details. `None` writes none (every field of the block is optional).
    pub export: Option<ExportDetails>,
    /// `EwbDtls`: Part B of an e-way bill to generate with the IRN. `None` writes none.
    pub ewb: Option<EwbDetails>,
}

/// One `RefDtls.PrecDocDtls` entry: a preceding invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrecedingDoc {
    /// `InvNo`: 1 to 16 characters, first `a-zA-Z1-9`, then `a-zA-Z0-9/-`.
    pub number: String,
    /// `InvDt`.
    pub date: Date,
}

/// The `ExpDtls` block. Every field is optional in the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportDetails {
    /// `ShipBNo`: shipping bill number, 1 to 20 characters.
    pub shipping_bill_no: Option<String>,
    /// `ShipBDt`: shipping bill date.
    pub shipping_bill_date: Option<Date>,
    /// `Port`: port code, 2 to 10 letters or digits.
    pub port: Option<String>,
    /// `RefClm`: whether a refund is claimed.
    pub refund_claim: Option<bool>,
    /// `ForCur`: currency code, 3 to 16 letters.
    pub currency: Option<String>,
    /// `CntCode`: country code, two capital letters.
    pub country: Option<String>,
}

/// The `EwbDtls` block: Part B of the e-way bill generated with the IRN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EwbDetails {
    /// `TransId`: transporter GSTIN or TRANSIN, 15 characters (2 digits, 13 of `0-9A-Z`).
    pub transporter_id: Option<String>,
    /// `TransName`: 3 to 100 characters.
    pub transporter_name: Option<String>,
    /// `TransMode`: 1 road, 2 rail, 3 air, 4 ship.
    pub mode: Option<u8>,
    /// `Distance` in kilometres, 0 to 4000 (required).
    pub distance_km: u32,
    /// `TransDocNo`: 1 to 15 characters of `a-zA-Z0-9/-`.
    pub doc_no: Option<String>,
    /// `TransDocDt`.
    pub doc_date: Option<Date>,
    /// `VehNo`: 4 to 20 letters or digits.
    pub vehicle_no: Option<String>,
    /// `VehType`: `true` for over-dimensional cargo (`O`), `false` for regular (`R`).
    pub over_dimensional: Option<bool>,
}

fn field_err(field: &str, reason: impl Into<String>) -> FormatError {
    FormatError::Field {
        field: field.to_owned(),
        reason: reason.into(),
    }
}

/// Rupees with exactly two decimals, for JSON numbers and messages.
fn rupees(p: Paise) -> String {
    let v = p.get();
    let abs = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

fn check_len(errs: &mut Vec<FormatError>, field: &str, text: &str, min: usize, max: usize) {
    let n = text.chars().count();
    if !(min..=max).contains(&n) {
        errs.push(field_err(
            field,
            format!("must be {min} to {max} characters, found {n}"),
        ));
    }
}

fn check_opt_len(
    errs: &mut Vec<FormatError>,
    field: &str,
    text: Option<&str>,
    min: usize,
    max: usize,
) {
    if let Some(t) = text {
        check_len(errs, field, t, min, max);
    }
}

fn check_nonneg(errs: &mut Vec<FormatError>, field: &str, amount: Paise) {
    if amount.is_negative() {
        errs.push(field_err(
            field,
            format!("must not be negative, found {}", rupees(amount)),
        ));
    }
}

fn check_decimal(errs: &mut Vec<FormatError>, field: &str, d: Decimal, max_scale: u32) {
    if d.is_sign_negative() && !d.is_zero() {
        errs.push(field_err(field, format!("must not be negative, found {d}")));
    }
    if d.normalize().scale() > max_scale {
        errs.push(field_err(
            field,
            format!("allows at most {max_scale} decimal places, found {d}"),
        ));
    }
}

fn sum_by(items: &[EInvItem], f: impl Fn(&EInvItem) -> Paise) -> Result<Paise, MoneyError> {
    items
        .iter()
        .try_fold(Paise::ZERO, |acc, item| acc.checked_add(f(item)))
}

fn valid_doc_no(no: &str) -> bool {
    let mut chars = no.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || ('1'..='9').contains(&c));
    first_ok && chars.all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-')
}

fn validate_doc(e: &EInvoice, errs: &mut Vec<FormatError>) {
    let n = e.doc_no.chars().count();
    if n > 16 {
        errs.push(field_err(
            "DocDtls.No",
            format!("must be at most 16 characters, found {n}"),
        ));
    } else if !valid_doc_no(&e.doc_no) {
        errs.push(field_err(
            "DocDtls.No",
            "must start with a letter or a digit 1-9 and contain only letters, digits, '/' and '-'",
        ));
    }
    if !(1000..=9999).contains(&e.doc_date.year()) {
        errs.push(field_err("DocDtls.Dt", "the year must have four digits"));
    }
}

/// The lengths and shapes of one party block.
fn validate_block(section: &str, loc_max: usize, p: &EInvParty, errs: &mut Vec<FormatError>) {
    let name = |f: &str| format!("{section}.{f}");
    check_len(errs, &name("LglNm"), &p.legal_name, 3, 100);
    check_opt_len(errs, &name("TrdNm"), p.trade_name.as_deref(), 3, 100);
    check_len(errs, &name("Addr1"), &p.address1, 1, 100);
    check_opt_len(errs, &name("Addr2"), p.address2.as_deref(), 3, 100);
    check_len(errs, &name("Loc"), &p.location, 3, loc_max);
    if !(100_000..=999_999).contains(&p.pin) {
        errs.push(field_err(
            &name("Pin"),
            format!("must be a 6-digit code, found {}", p.pin),
        ));
    }
    if let Some(ph) = p.phone.as_deref() {
        check_len(errs, &name("Ph"), ph, 6, 12);
        if !ph.bytes().all(|b| b.is_ascii_digit()) {
            errs.push(field_err(&name("Ph"), "must contain only digits"));
        }
    }
    if let Some(em) = p.email.as_deref() {
        check_len(errs, &name("Em"), em, 6, 100);
        if !em.contains('@') {
            errs.push(field_err(&name("Em"), "must contain '@'"));
        }
    }
}

/// A supplier or recipient block: [`validate_block`], and the State of its GSTIN. No source read asks
/// the latter of `ShipDtls`.
fn validate_party(section: &str, loc_max: usize, p: &EInvParty, errs: &mut Vec<FormatError>) {
    validate_block(section, loc_max, p, errs);
    let name = |f: &str| format!("{section}.{f}");
    if let Some(gstin) = &p.gstin
        && p.state.code() != gstin.as_str().get(0..2).unwrap_or_default()
    {
        errs.push(field_err(
            &name("Stcd"),
            format!(
                "state code {} does not match the GSTIN, which starts with {}",
                p.state.code(),
                gstin.as_str().get(0..2).unwrap_or_default()
            ),
        ));
    }
}

/// Whether the supply is taxed as inter-state: exports and SEZ supplies always are (validation
/// "In case of Exports and SEZ, the supply is always Interstate"), so is RCM import (validation
/// 48); otherwise the supplier's state and the place of supply decide, unless `IgstOnIntra`.
fn is_intra(e: &EInvoice) -> bool {
    let always_inter = match e.supply_type {
        SupplyType::Sezwp
        | SupplyType::Sezwop
        | SupplyType::Expwp
        | SupplyType::Expwop
        | SupplyType::Rcmimp => true,
        SupplyType::B2b | SupplyType::Dexp | SupplyType::Rcmdom => false,
    };
    !always_inter && e.place_of_supply == e.seller.state && !e.igst_on_intra
}

/// The rules that tie the parties to the supply type (validations 16, 21 and 40 to 50 of the
/// schema page, read 2026-11-27).
fn validate_supply_kind(e: &EInvoice, errs: &mut Vec<FormatError>) {
    validate_recipient_kind(e, errs);
    validate_supplier_kind(e, errs);
    if e.supply_type.without_payment() {
        for (idx, it) in e.items.iter().enumerate() {
            if !it.igst.is_zero() || !it.cgst.is_zero() || !it.sgst.is_zero() {
                errs.push(field_err(
                    &format!("ItemList[{idx}].IgstAmt"),
                    "must be zero for a supply without payment of tax (EXPWOP, SEZWOP)",
                ));
            }
        }
    }
}

/// Validation 21 for a direct export, and its converse for every other supply.
fn validate_recipient_kind(e: &EInvoice, errs: &mut Vec<FormatError>) {
    if e.supply_type.is_export() {
        if e.buyer.gstin.is_some() {
            errs.push(field_err(
                "BuyerDtls.Gstin",
                "must be URP for a direct export",
            ));
        }
        if e.buyer.state != EInvState::OtherCountry {
            errs.push(field_err(
                "BuyerDtls.Stcd",
                "must be 96 for a direct export",
            ));
        }
        if e.buyer.pin != 999_999 {
            errs.push(field_err(
                "BuyerDtls.Pin",
                format!("must be 999999 for a direct export, found {}", e.buyer.pin),
            ));
        }
        if e.place_of_supply != EInvState::OtherCountry {
            errs.push(field_err("BuyerDtls.Pos", "must be 96 for a direct export"));
        }
    } else {
        if e.buyer.gstin.is_none() {
            errs.push(field_err(
                "BuyerDtls.Gstin",
                "is URP only for a direct export; this supply needs the recipient's GSTIN",
            ));
        }
        if e.place_of_supply == EInvState::OtherCountry {
            errs.push(field_err(
                "BuyerDtls.Pos",
                "is 96 only when the place of supply is outside India (a direct export)",
            ));
        }
    }
}

/// Validations 16 and 40 to 50: who the supplier is on a reverse-charge self invoice, and where
/// reverse charge may be set otherwise.
fn validate_supplier_kind(e: &EInvoice, errs: &mut Vec<FormatError>) {
    let st = e.supply_type;
    if st.is_rcm_self_invoice() {
        if e.seller.gstin.is_some() {
            errs.push(field_err(
                "SellerDtls.Gstin",
                "must be URP for an RCM domestic or RCM import self invoice (validation 43)",
            ));
        }
        if !e.reverse_charge {
            errs.push(field_err(
                "TranDtls.RegRev",
                "must be Y for RCM domestic and RCM import (validation 42)",
            ));
        }
        match (st, e.seller.state) {
            (SupplyType::Rcmimp, EInvState::State(_)) => errs.push(field_err(
                "SellerDtls.Stcd",
                "must be outside India for RCM import (validation 50)",
            )),
            (SupplyType::Rcmdom, EInvState::OtherCountry) => errs.push(field_err(
                "SellerDtls.Stcd",
                "must be a state of India for RCM domestic (validation 47)",
            )),
            (SupplyType::Rcmimp, EInvState::OtherCountry)
            | (SupplyType::Rcmdom, EInvState::State(_))
            | (
                SupplyType::B2b
                | SupplyType::Sezwp
                | SupplyType::Sezwop
                | SupplyType::Expwp
                | SupplyType::Expwop
                | SupplyType::Dexp,
                EInvState::State(_) | EInvState::OtherCountry,
            ) => {}
        }
        if st == SupplyType::Rcmimp {
            for (idx, it) in e.items.iter().enumerate() {
                if !it.is_service {
                    errs.push(field_err(
                        &format!("ItemList[{idx}].IsServc"),
                        "only services are allowed for RCM import (validation 46)",
                    ));
                }
            }
        }
    } else {
        if e.seller.gstin.is_none() {
            errs.push(field_err(
                "SellerDtls.Gstin",
                "is URP only for an RCM domestic or RCM import self invoice",
            ));
        }
        if e.seller.state == EInvState::OtherCountry {
            errs.push(field_err(
                "SellerDtls.Stcd",
                "is outside India only for RCM import",
            ));
        }
        let reverse_charge_allowed = match st {
            SupplyType::B2b | SupplyType::Sezwp | SupplyType::Sezwop => true,
            SupplyType::Expwp
            | SupplyType::Expwop
            | SupplyType::Dexp
            | SupplyType::Rcmdom
            | SupplyType::Rcmimp => false,
        };
        if e.reverse_charge && !reverse_charge_allowed {
            errs.push(field_err(
                "TranDtls.RegRev",
                "can be Y only for B2B and SEZ invoices (validation 16)",
            ));
        }
    }
}

/// A schema date pattern `[0-3][0-9]/[0-1][0-9]/[2][0][1-2][0-9]` holds years 2010 to 2029.
fn check_pattern_year(errs: &mut Vec<FormatError>, field: &str, d: Date) {
    if !(2010..=2029).contains(&d.year()) {
        errs.push(field_err(
            field,
            format!(
                "the schema's date pattern allows the years 2010 to 2029, found {}",
                d.year()
            ),
        ));
    }
}

fn all_chars(text: &str, ok: impl Fn(char) -> bool) -> bool {
    text.chars().all(ok)
}

fn validate_refs(e: &EInvoice, errs: &mut Vec<FormatError>) {
    for (idx, d) in e.preceding.iter().enumerate() {
        let name = |f: &str| format!("RefDtls.PrecDocDtls[{idx}].{f}");
        // Pattern ^[1-9a-zA-Z]{1}[0-9a-zA-Z/-]{1,15}$: 2 to 16 characters.
        let n = d.number.chars().count();
        if !(2..=16).contains(&n) || !valid_doc_no(&d.number) {
            errs.push(field_err(
                &name("InvNo"),
                "must be 2 to 16 characters, starting with a letter or a digit 1-9, then letters, \
                 digits, '/' and '-'",
            ));
        }
        check_pattern_year(errs, &name("InvDt"), d.date);
    }
    if let Some(x) = &e.export {
        validate_export_block(x, errs);
    }
    if let Some(w) = &e.ewb {
        validate_ewb_block(w, errs);
    }
}

fn validate_export_block(x: &ExportDetails, errs: &mut Vec<FormatError>) {
    {
        if let Some(no) = x.shipping_bill_no.as_deref() {
            check_len(errs, "ExpDtls.ShipBNo", no, 1, 20);
            if no.contains('"') {
                errs.push(field_err("ExpDtls.ShipBNo", "must not contain '\"'"));
            }
        }
        if let Some(d) = x.shipping_bill_date {
            check_pattern_year(errs, "ExpDtls.ShipBDt", d);
        }
        if let Some(port) = x.port.as_deref() {
            check_len(errs, "ExpDtls.Port", port, 2, 10);
            if !all_chars(port, |c| c.is_ascii_alphanumeric()) {
                errs.push(field_err("ExpDtls.Port", "must be letters and digits"));
            }
        }
        if let Some(cur) = x.currency.as_deref() {
            check_len(errs, "ExpDtls.ForCur", cur, 3, 16);
            if !all_chars(cur, |c| c.is_ascii_alphabetic()) {
                errs.push(field_err("ExpDtls.ForCur", "must be letters"));
            }
        }
        if let Some(cnt) = x.country.as_deref()
            && (cnt.chars().count() != 2 || !all_chars(cnt, |c| c.is_ascii_uppercase()))
        {
            errs.push(field_err("ExpDtls.CntCode", "must be two capital letters"));
        }
    }
}

fn validate_ewb_block(w: &EwbDetails, errs: &mut Vec<FormatError>) {
    {
        if let Some(id) = w.transporter_id.as_deref() {
            let ok = id.len() == 15
                && id
                    .get(0..2)
                    .is_some_and(|p| all_chars(p, |c| c.is_ascii_digit()))
                && id.get(2..).is_some_and(|r| {
                    all_chars(r, |c| c.is_ascii_digit() || c.is_ascii_uppercase())
                });
            if !ok {
                errs.push(field_err(
                    "EwbDtls.TransId",
                    "must be 15 characters: 2 digits, then 13 digits or capital letters",
                ));
            }
        }
        check_opt_len(
            errs,
            "EwbDtls.TransName",
            w.transporter_name.as_deref(),
            3,
            100,
        );
        if let Some(m) = w.mode
            && !(1..=4).contains(&m)
        {
            errs.push(field_err("EwbDtls.TransMode", "must be 1 to 4"));
        }
        if w.distance_km > 4000 {
            errs.push(field_err(
                "EwbDtls.Distance",
                format!("must be 0 to 4000, found {}", w.distance_km),
            ));
        }
        if let Some(no) = w.doc_no.as_deref() {
            check_len(errs, "EwbDtls.TransDocNo", no, 1, 15);
            if !all_chars(no, |c| c.is_ascii_alphanumeric() || c == '/' || c == '-') {
                errs.push(field_err(
                    "EwbDtls.TransDocNo",
                    "must be letters, digits, '/' and '-'",
                ));
            }
        }
        if let Some(v) = w.vehicle_no.as_deref() {
            check_len(errs, "EwbDtls.VehNo", v, 4, 20);
            if !all_chars(v, |c| c.is_ascii_alphanumeric()) {
                errs.push(field_err("EwbDtls.VehNo", "must be letters and digits"));
            }
        }
    }
}

fn validate_item(idx: usize, it: &EInvItem, doc_type: DocType, errs: &mut Vec<FormatError>) {
    let name = |f: &str| format!("ItemList[{idx}].{f}");
    check_opt_len(errs, &name("PrdDesc"), it.description.as_deref(), 3, 300);
    check_opt_len(errs, &name("Unit"), it.unit.as_deref(), 3, 8);
    if it.is_service != it.hsn.is_sac() {
        errs.push(field_err(
            &name("IsServc"),
            "is Y only for a SAC (a code starting with 99) and N only for an HSN",
        ));
    }
    if let Some(q) = it.quantity {
        check_decimal(errs, &name("Qty"), q, 3);
    }
    if let Some(q) = it.free_quantity {
        check_decimal(errs, &name("FreeQty"), q, 3);
    }
    check_decimal(errs, &name("UnitPrice"), it.unit_price, 3);
    check_decimal(errs, &name("GstRt"), it.gst_rate, 3);
    if it.gst_rate > Decimal::ONE_HUNDRED {
        errs.push(field_err(&name("GstRt"), "must not exceed 100"));
    }
    validate_item_amounts(idx, it, errs);
    validate_gross_amount(idx, it, doc_type, errs);
}

/// Whether `found` (whole paise) is `exact` (paise, exact in decimal) rounded to whole paise by
/// any rounding rule: its floor or its ceiling.
fn within_paise_rounding(found: Paise, exact: Decimal) -> bool {
    let found = Decimal::from(found.get());
    found == exact.floor() || found == exact.ceil()
}

/// `TotAmt` is `Qty x UnitPrice` (rupees, stated in paise). The product is exact, so only a
/// whole-paise rounding of it is acceptable.
///
/// A debit note's price-rise line, with quantity and unit price both zero, is exempt: the amount
/// is the increase alone. Every other document and line keeps the check.
fn validate_gross_amount(
    idx: usize,
    it: &EInvItem,
    doc_type: DocType,
    errs: &mut Vec<FormatError>,
) {
    let Some(qty) = it.quantity else {
        return;
    };
    if doc_type == DocType::DebitNote && qty.is_zero() && it.unit_price.is_zero() {
        return;
    }
    let name = format!("ItemList[{idx}].TotAmt");
    let exact = qty
        .checked_mul(it.unit_price)
        .and_then(|v| v.checked_mul(Decimal::ONE_HUNDRED));
    match exact {
        Some(exact) if within_paise_rounding(it.gross_amount, exact) => {}
        Some(exact) => errs.push(field_err(
            &name,
            format!(
                "must be Qty x UnitPrice = {} rupees rounded to paise, found {}",
                (exact / Decimal::ONE_HUNDRED).round_dp(4),
                rupees(it.gross_amount)
            ),
        )),
        None => errs.push(field_err(
            &name,
            "cannot be checked: Qty x UnitPrice does not fit the arithmetic",
        )),
    }
}

/// Each item's CGST and SGST (intra-state, at half the GST rate) or IGST (otherwise) must be the
/// whole-paise rounding of `AssAmt x rate`. The heads that must be zero are left to
/// [`validate_tax_kind`]; cess is not checked here.
fn validate_item_tax(e: &EInvoice, idx: usize, it: &EInvItem, errs: &mut Vec<FormatError>) {
    if e.supply_type.without_payment() {
        // The heads must be zero; `validate_supply_kind` says so.
        return;
    }
    let intra = is_intra(e);
    let divisor = if intra {
        Decimal::from(200)
    } else {
        Decimal::ONE_HUNDRED
    };
    let heads: [(&str, Paise, bool); 3] = [
        ("CgstAmt", it.cgst, intra),
        ("SgstAmt", it.sgst, intra),
        ("IgstAmt", it.igst, !intra),
    ];
    for (head, found, expected) in heads {
        if !expected {
            continue;
        }
        let name = format!("ItemList[{idx}].{head}");
        let exact = Decimal::from(it.assessable.get())
            .checked_mul(it.gst_rate)
            .and_then(|v| v.checked_div(divisor));
        match exact {
            Some(exact) if within_paise_rounding(found, exact) => {}
            Some(exact) => errs.push(field_err(
                &name,
                format!(
                    "must be AssAmt x rate = {} rupees rounded to paise, found {}",
                    (exact / Decimal::ONE_HUNDRED).round_dp(4),
                    rupees(found)
                ),
            )),
            None => errs.push(field_err(
                &name,
                "cannot be checked: AssAmt x rate does not fit the arithmetic",
            )),
        }
    }
}

fn validate_item_amounts(idx: usize, it: &EInvItem, errs: &mut Vec<FormatError>) {
    let name = |f: &str| format!("ItemList[{idx}].{f}");
    let amounts = [
        ("TotAmt", it.gross_amount),
        ("Discount", it.discount),
        ("AssAmt", it.assessable),
        ("IgstAmt", it.igst),
        ("CgstAmt", it.cgst),
        ("SgstAmt", it.sgst),
        ("CesAmt", it.cess),
        ("StateCesAmt", it.state_cess),
        ("TotItemVal", it.total),
    ];
    for (f, p) in amounts {
        check_nonneg(errs, &name(f), p);
    }
    match it.gross_amount.checked_sub(it.discount) {
        Ok(expected) if expected != it.assessable => errs.push(field_err(
            &name("AssAmt"),
            format!(
                "must equal TotAmt - Discount = {}, found {}",
                rupees(expected),
                rupees(it.assessable)
            ),
        )),
        Ok(_) => {}
        Err(e) => errs.push(field_err(&name("AssAmt"), e.to_string())),
    }
    let expected_total = [it.igst, it.cgst, it.sgst, it.cess, it.state_cess]
        .into_iter()
        .try_fold(it.assessable, Paise::checked_add);
    match expected_total {
        Ok(expected) if expected != it.total => errs.push(field_err(
            &name("TotItemVal"),
            format!(
                "must equal AssAmt plus all tax amounts = {}, found {}",
                rupees(expected),
                rupees(it.total)
            ),
        )),
        Ok(_) => {}
        Err(e) => errs.push(field_err(&name("TotItemVal"), e.to_string())),
    }
}

/// Intra-state supplies carry CGST and SGST; inter-state supplies carry IGST (IGST Act s.7, s.8),
/// unless `IgstOnIntra` is set.
fn validate_tax_kind(e: &EInvoice, errs: &mut Vec<FormatError>) {
    let same_state = e.place_of_supply == e.seller.state;
    if e.igst_on_intra && !same_state {
        errs.push(field_err(
            "TranDtls.IgstOnIntra",
            "is Y only when the place of supply is in the supplier's state",
        ));
    }
    let intra = is_intra(e);
    for (idx, it) in e.items.iter().enumerate() {
        if intra && !it.igst.is_zero() {
            errs.push(field_err(
                &format!("ItemList[{idx}].IgstAmt"),
                "must be zero for an intra-state supply; use CgstAmt and SgstAmt",
            ));
        }
        if !intra && (!it.cgst.is_zero() || !it.sgst.is_zero()) {
            errs.push(field_err(
                &format!("ItemList[{idx}].CgstAmt"),
                "CgstAmt and SgstAmt must be zero for an inter-state supply or IGST on intra-state; use IgstAmt",
            ));
        }
    }
}

fn expected_invoice_total(t: &EInvTotals) -> Result<Paise, MoneyError> {
    [
        t.cgst,
        t.sgst,
        t.igst,
        t.cess,
        t.state_cess,
        t.other_charges,
    ]
    .into_iter()
    .try_fold(t.assessable, Paise::checked_add)?
    .checked_sub(t.discount)?
    .checked_add(t.round_off)
}

fn compare_total(
    errs: &mut Vec<FormatError>,
    field: &str,
    what: &str,
    expected: Result<Paise, MoneyError>,
    found: Paise,
) {
    match expected {
        Ok(exp) if exp != found => errs.push(field_err(
            field,
            format!(
                "must equal {what} = {}, found {}",
                rupees(exp),
                rupees(found)
            ),
        )),
        Ok(_) => {}
        Err(e) => errs.push(field_err(field, e.to_string())),
    }
}

/// The largest round-off, in paise: FORM GST INV-01, Annexure A 1.3 row 9 `Round_Off_Amount`,
/// "Number (Max length: 2,2)", two digits before the decimal point and two after (note 2)
/// (notification 60/2020-Central Tax, gstcouncil.gov.in, read 2026-12-25).
const MAX_ROUND_OFF_PAISE: u64 = 9_999;

fn validate_totals(e: &EInvoice, errs: &mut Vec<FormatError>) {
    let t = &e.totals;
    let sum = "the sum of the items";
    compare_total(
        errs,
        "ValDtls.AssVal",
        sum,
        sum_by(&e.items, |i| i.assessable),
        t.assessable,
    );
    compare_total(
        errs,
        "ValDtls.CgstVal",
        sum,
        sum_by(&e.items, |i| i.cgst),
        t.cgst,
    );
    compare_total(
        errs,
        "ValDtls.SgstVal",
        sum,
        sum_by(&e.items, |i| i.sgst),
        t.sgst,
    );
    compare_total(
        errs,
        "ValDtls.IgstVal",
        sum,
        sum_by(&e.items, |i| i.igst),
        t.igst,
    );
    compare_total(
        errs,
        "ValDtls.CesVal",
        sum,
        sum_by(&e.items, |i| i.cess),
        t.cess,
    );
    compare_total(
        errs,
        "ValDtls.StCesVal",
        sum,
        sum_by(&e.items, |i| i.state_cess),
        t.state_cess,
    );
    compare_total(
        errs,
        "ValDtls.TotInvVal",
        "AssVal + taxes + OthChrg - Discount + RndOffAmt",
        expected_invoice_total(t),
        t.total,
    );
    if t.round_off.get().unsigned_abs() > MAX_ROUND_OFF_PAISE {
        errs.push(field_err(
            "ValDtls.RndOffAmt",
            format!(
                "must be between -99.99 and 99.99, found {}",
                rupees(t.round_off)
            ),
        ));
    }
    let non_negative = [
        ("AssVal", t.assessable),
        ("CgstVal", t.cgst),
        ("SgstVal", t.sgst),
        ("IgstVal", t.igst),
        ("CesVal", t.cess),
        ("StCesVal", t.state_cess),
        ("Discount", t.discount),
        ("OthChrg", t.other_charges),
        ("TotInvVal", t.total),
    ];
    for (f, p) in non_negative {
        check_nonneg(errs, &format!("ValDtls.{f}"), p);
    }
}

/// Validates an e-invoice locally against the INV-01 rules this module knows.
///
/// Every problem found is returned, each naming the schema field (`DocDtls.No`,
/// `ItemList[0].HsnCd`, `ValDtls.AssVal`, ...).
///
/// # Errors
/// A non-empty list of [`FormatError::Field`] values, one per problem.
pub fn validate_einvoice(e: &EInvoice) -> Result<(), Vec<FormatError>> {
    let mut errs = Vec::new();
    validate_doc(e, &mut errs);
    validate_party("SellerDtls", 50, &e.seller, &mut errs);
    validate_party("BuyerDtls", 100, &e.buyer, &mut errs);
    if let Some(ship_to) = &e.ship_to {
        validate_block("ShipDtls", 100, ship_to, &mut errs);
    }
    if e.items.is_empty() || e.items.len() > 1000 {
        errs.push(field_err(
            "ItemList",
            format!("must hold 1 to 1000 items, found {}", e.items.len()),
        ));
    }
    for (idx, it) in e.items.iter().enumerate() {
        validate_item(idx, it, e.doc_type, &mut errs);
        validate_item_tax(e, idx, it, &mut errs);
    }
    validate_tax_kind(e, &mut errs);
    validate_supply_kind(e, &mut errs);
    validate_refs(e, &mut errs);
    validate_totals(e, &mut errs);
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

/// A JSON object under construction; keys keep insertion order.
struct Obj(Vec<(&'static str, String)>);

impl Obj {
    fn new() -> Self {
        Obj(Vec::new())
    }

    fn raw(&mut self, key: &'static str, value: String) {
        self.0.push((key, value));
    }

    fn text(&mut self, key: &'static str, value: &str) {
        self.0.push((key, json_string(value)));
    }

    fn opt_text(&mut self, key: &'static str, value: Option<&str>) {
        if let Some(v) = value {
            self.text(key, v);
        }
    }

    fn amount(&mut self, key: &'static str, value: Paise) {
        self.raw(key, rupees(value));
    }

    fn amount_if_nonzero(&mut self, key: &'static str, value: Paise) {
        if !value.is_zero() {
            self.amount(key, value);
        }
    }

    fn decimal(&mut self, key: &'static str, value: Decimal) {
        self.raw(key, value.normalize().to_string());
    }

    fn yes_no(&mut self, key: &'static str, value: bool) {
        self.text(key, if value { "Y" } else { "N" });
    }

    fn render(self) -> String {
        let body: Vec<String> = self
            .0
            .into_iter()
            .map(|(k, v)| format!("{}:{v}", json_string(k)))
            .collect();
        format!("{{{}}}", body.join(","))
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                let n = usize::try_from(u32::from(c)).unwrap_or_default();
                out.push_str("\\u00");
                for nibble in [(n >> 4) & 0xf, n & 0xf] {
                    out.push(HEX.get(nibble).map_or('0', |&b| char::from(b)));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn party_json(p: &EInvParty, pos: Option<EInvState>) -> String {
    let mut o = Obj::new();
    o.text("Gstin", p.gstin.as_ref().map_or("URP", Gstin::as_str));
    o.text("LglNm", &p.legal_name);
    o.opt_text("TrdNm", p.trade_name.as_deref());
    if let Some(pos) = pos {
        o.text("Pos", &pos.code());
    }
    o.text("Addr1", &p.address1);
    o.opt_text("Addr2", p.address2.as_deref());
    o.text("Loc", &p.location);
    o.raw("Pin", p.pin.to_string());
    o.text("Stcd", &p.state.code());
    o.opt_text("Ph", p.phone.as_deref());
    o.opt_text("Em", p.email.as_deref());
    o.render()
}

fn item_json(idx: usize, it: &EInvItem) -> String {
    let mut o = Obj::new();
    o.text("SlNo", &idx.saturating_add(1).to_string());
    o.opt_text("PrdDesc", it.description.as_deref());
    o.yes_no("IsServc", it.is_service);
    o.text("HsnCd", it.hsn.as_str());
    if let Some(q) = it.quantity {
        o.decimal("Qty", q);
    }
    if let Some(q) = it.free_quantity {
        o.decimal("FreeQty", q);
    }
    o.opt_text("Unit", it.unit.as_deref());
    o.decimal("UnitPrice", it.unit_price);
    o.amount("TotAmt", it.gross_amount);
    o.amount_if_nonzero("Discount", it.discount);
    o.amount("AssAmt", it.assessable);
    o.decimal("GstRt", it.gst_rate);
    o.amount("IgstAmt", it.igst);
    o.amount("CgstAmt", it.cgst);
    o.amount("SgstAmt", it.sgst);
    o.amount_if_nonzero("CesAmt", it.cess);
    o.amount_if_nonzero("StateCesAmt", it.state_cess);
    o.amount("TotItemVal", it.total);
    o.render()
}

fn totals_json(t: &EInvTotals) -> String {
    let mut o = Obj::new();
    o.amount("AssVal", t.assessable);
    o.amount("CgstVal", t.cgst);
    o.amount("SgstVal", t.sgst);
    o.amount("IgstVal", t.igst);
    o.amount_if_nonzero("CesVal", t.cess);
    o.amount_if_nonzero("StCesVal", t.state_cess);
    o.amount_if_nonzero("Discount", t.discount);
    o.amount_if_nonzero("OthChrg", t.other_charges);
    o.amount("RndOffAmt", t.round_off);
    o.amount("TotInvVal", t.total);
    o.render()
}

fn refs_json(docs: &[PrecedingDoc]) -> Result<String, FormatError> {
    let mut list = Vec::new();
    for d in docs {
        let mut o = Obj::new();
        o.text("InvNo", &d.number);
        o.text("InvDt", &date_dmy_of("RefDtls.PrecDocDtls.InvDt", d.date)?);
        list.push(o.render());
    }
    let mut r = Obj::new();
    r.raw("PrecDocDtls", format!("[{}]", list.join(",")));
    Ok(r.render())
}

fn export_json(x: &ExportDetails) -> Result<String, FormatError> {
    let mut o = Obj::new();
    o.opt_text("ShipBNo", x.shipping_bill_no.as_deref());
    if let Some(d) = x.shipping_bill_date {
        o.text("ShipBDt", &date_dmy_of("ExpDtls.ShipBDt", d)?);
    }
    o.opt_text("Port", x.port.as_deref());
    if let Some(r) = x.refund_claim {
        o.yes_no("RefClm", r);
    }
    o.opt_text("ForCur", x.currency.as_deref());
    o.opt_text("CntCode", x.country.as_deref());
    Ok(o.render())
}

fn ewb_json(w: &EwbDetails) -> Result<String, FormatError> {
    let mut o = Obj::new();
    o.opt_text("TransId", w.transporter_id.as_deref());
    o.opt_text("TransName", w.transporter_name.as_deref());
    if let Some(m) = w.mode {
        o.text("TransMode", &m.to_string());
    }
    o.raw("Distance", w.distance_km.to_string());
    o.opt_text("TransDocNo", w.doc_no.as_deref());
    if let Some(d) = w.doc_date {
        o.text("TransDocDt", &date_dmy_of("EwbDtls.TransDocDt", d)?);
    }
    o.opt_text("VehNo", w.vehicle_no.as_deref());
    if let Some(odc) = w.over_dimensional {
        o.text("VehType", if odc { "O" } else { "R" });
    }
    Ok(o.render())
}

fn date_dmy(d: Date) -> Result<String, FormatError> {
    date_dmy_of("DocDtls.Dt", d)
}

fn date_dmy_of(field: &str, d: Date) -> Result<String, FormatError> {
    let year = d.year();
    if !(1000..=9999).contains(&year) {
        return Err(field_err(field, "the year must have four digits"));
    }
    Ok(format!(
        "{:02}/{:02}/{year:04}",
        d.day(),
        u8::from(d.month())
    ))
}

/// Writes the e-invoice as INV-01 v1.1 JSON (compact, keys in schema order).
///
/// The document is validated first; amounts are written as exact rupee decimals with two places.
///
/// # Errors
/// The first [`FormatError`] from [`validate_einvoice`], naming the offending field.
pub fn einvoice_to_json(e: &EInvoice) -> Result<String, FormatError> {
    if let Err(errs) = validate_einvoice(e) {
        return Err(errs
            .into_iter()
            .next()
            .unwrap_or_else(|| field_err("EInvoice", "is not valid")));
    }
    let mut tran = Obj::new();
    tran.text("TaxSch", "GST");
    tran.text("SupTyp", e.supply_type.code());
    tran.yes_no("RegRev", e.reverse_charge);
    tran.opt_text("EcmGstin", e.ecom_gstin.as_ref().map(Gstin::as_str));
    tran.yes_no("IgstOnIntra", e.igst_on_intra);

    let mut doc = Obj::new();
    doc.text("Typ", e.doc_type.code());
    doc.text("No", &e.doc_no);
    doc.text("Dt", &date_dmy(e.doc_date)?);

    let items: Vec<String> = e
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| item_json(i, it))
        .collect();

    let mut root = Obj::new();
    root.text("Version", schema_version(e.doc_date));
    root.raw("TranDtls", tran.render());
    root.raw("DocDtls", doc.render());
    root.raw("SellerDtls", party_json(&e.seller, None));
    root.raw("BuyerDtls", party_json(&e.buyer, Some(e.place_of_supply)));
    if let Some(ship_to) = &e.ship_to {
        root.raw("ShipDtls", party_json(ship_to, None));
    }
    root.raw("ItemList", format!("[{}]", items.join(",")));
    root.raw("ValDtls", totals_json(&e.totals));
    if !e.preceding.is_empty() {
        root.raw("RefDtls", refs_json(&e.preceding)?);
    }
    if let Some(x) = &e.export {
        root.raw("ExpDtls", export_json(x)?);
    }
    if let Some(w) = &e.ewb {
        root.raw("EwbDtls", ewb_json(w)?);
    }
    Ok(root.render())
}
