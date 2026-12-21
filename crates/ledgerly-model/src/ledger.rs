use ledgerly_core::{
    Date, GroupId, Gstin, Hsn, LedgerId, Paise, Pan, Rate, SignedAmount, StateCode, TallyRef, Uin,
};
use serde::{Deserialize, Serialize};

use crate::company::Address;
use crate::party_registration::PartyRegistration;

/// A ledger account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    /// Identifier.
    pub id: LedgerId,
    /// Name.
    pub name: String,
    /// Alternative names for search.
    pub aliases: Vec<String>,
    /// Parent group. `None` is Primary, the root of the group tree: only the predefined Profit &
    /// Loss A/c sits there ("grouped under the Primary group",
    /// <https://help.tallysolutions.com/ledgers-and-groups-in-tallyprime/>, read 2026-11-27). An
    /// old company file stores a plain group id here, which decodes as `Some`.
    pub group: Option<GroupId>,
    /// Opening balance at books-begin.
    pub opening: SignedAmount,
    /// Bill-wise tracking, when enabled for this ledger.
    pub bill_wise: Option<BillWiseConfig>,
    /// Whether cost centres apply to amounts posted here.
    pub cost_centres_applicable: bool,
    /// Party details for debtors and creditors.
    pub party: Option<PartyDetails>,
    /// Bank details for bank ledgers.
    pub bank: Option<BankDetails>,
    /// Tax details for duties-and-taxes ledgers.
    pub tax: Option<TaxDetails>,
    /// GST classification for sales/purchase/income/expense ledgers.
    pub gst: Option<GstClassification>,
    /// Which reserved ledger this is, if any.
    pub reserved: Option<ReservedLedger>,
    /// Ineligible for input credit, set on this ledger. `None` means not set here: the parent
    /// group chain, then the company setting, decides (see `ledgerly_gst::itc`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ineligible_itc: Option<bool>,
    /// Identity in Tally, when imported.
    pub tally: Option<TallyRef>,
    /// The closing stock entered by hand on a date, for a ledger under Stock-in-Hand in a company
    /// that does not value its stock items (round s100). In date order, one value for a date.
    /// Left out of the stored form while empty, so an older ledger record keeps its bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub closing_values: Vec<ClosingValue>,
}

/// The value of the stock on hand at the end of a date, entered by hand on a ledger under
/// Stock-in-Hand. The product's help (<https://help.tallysolutions.com/stock-items-faq/>, read
/// 2026-12-20) says to "specify the closing date and amount" in the ledger's alteration screen and
/// that "you can enter different dates and their closing stock values"; it does not say what a
/// report shows for a date with no entry, so the reports refuse such a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosingValue {
    /// The day the value is for (the stock on hand at its end).
    pub date: Date,
    /// The value, never negative.
    pub amount: Paise,
}

/// Reserved ledgers every company has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReservedLedger {
    /// Cash.
    Cash,
    /// Profit and loss account.
    ProfitAndLoss,
    /// The ledger an invoice's round-off to the whole rupee is posted to. TallyPrime sets one with
    /// the ledger type Invoice Rounding
    /// (<https://help.tallysolutions.com/tally-prime/gst-master-setup/india-gst-expense-income-non-revenue-invoice-round-off-ledgers-tally/>,
    /// read 2026-11-21). A company may hold one.
    InvoiceRounding,
}

/// Bill-wise settings of a ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BillWiseConfig {
    /// Default credit period in days for new bills.
    pub default_credit_days: Option<u32>,
}

/// Party (customer/supplier) details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyDetails {
    /// GST registration type.
    pub registration: RegistrationType,
    /// GSTIN, for registered parties.
    pub gstin: Option<Gstin>,
    /// The UIN of a UN body, embassy or other notified person, for a party whose registration is
    /// [`RegistrationType::Uin`]. It is never a GSTIN and a party with one cannot also carry a
    /// GSTIN. Added in round s74; older events decode with `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uin: Option<Uin>,
    /// PAN.
    pub pan: Option<Pan>,
    /// State (drives place of supply defaults).
    pub state: Option<StateCode>,
    /// Address.
    pub address: Address,
    /// The price level of a party, which a sales or purchase invoice to it takes by default
    /// (<https://help.tallysolutions.com/sales-with-price-list/>, read 2026-11-29: "The Price Level
    /// appears automatically as defined in the party ledger"). Added in round s25; older events
    /// decode with `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_level: Option<String>,
    /// The registration this party collects tax at source under as an e-commerce operator
    /// (round s99: the party ledger of a marketplace, with its TCS GSTIN). `None` for every other
    /// party; older events decode with `None`. A sale through it names this ledger
    /// (`RareFields::ecommerce`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecommerce_operator: Option<Gstin>,
    /// The changes of the registration since, in date order (round s110). `registration`, `gstin`,
    /// `uin`, `state` and `address` above are in force before the first of them. Read them for a
    /// day, with [`PartyDetails::on`]. Older events decode with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registration_changes: Vec<PartyRegistration>,
}

/// GST registration type of a party.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RegistrationType {
    /// Regular taxpayer.
    Regular,
    /// Composition taxpayer.
    Composition,
    /// Unregistered business.
    Unregistered,
    /// End consumer.
    Consumer,
    /// SEZ unit or developer.
    Sez,
    /// Party outside India.
    Overseas,
    /// UN body or embassy holding a UIN.
    Uin,
}

/// Bank account details of a bank ledger. Account numbers are masked in UI and logs (spec 9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankDetails {
    /// Account number.
    pub account_number: String,
    /// IFSC.
    pub ifsc: String,
    /// Bank name.
    pub bank_name: String,
    /// Branch.
    pub branch: String,
}

/// Tax details of a duties-and-taxes ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TaxDetails {
    /// Which tax.
    pub kind: TaxLedgerKind,
    /// Rate in percent, when the ledger is rate-specific.
    pub rate_percent: Option<Rate>,
}

/// Kind of tax ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TaxLedgerKind {
    /// Central GST.
    Cgst,
    /// State GST.
    Sgst,
    /// Union territory GST.
    Utgst,
    /// Integrated GST.
    Igst,
    /// Compensation cess.
    Cess,
    /// Tax deducted at source (not computed in v1).
    Tds,
    /// Tax collected at source (not computed in v1).
    Tcs,
    /// Any other duty.
    Other,
}

/// GST classification on a sales, purchase, income or expense ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GstClassification {
    /// HSN/SAC.
    pub hsn: Option<Hsn>,
    /// Taxability.
    pub taxability: Taxability,
    /// Rate in percent, when fixed on the ledger.
    pub rate_percent: Option<Rate>,
    /// The nature of transaction of a sales ledger used for zero-rated supplies; `None` when not
    /// set. Added in round s23; older events decode with `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nature: Option<NatureOfTransaction>,
    /// "Applicable for Reverse Charge" set in the ledger's GST details: a purchase through it is
    /// marked reverse charge unless the purchase sets otherwise
    /// (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>, read 2026-11-29). Added in
    /// round s23; older events decode with `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_charge: bool,
}

/// The nature of transaction set on a sales ledger for exports, supplies to an SEZ and deemed
/// exports: it carries the supplier's IGST Act s.16(3) choice of paying IGST or supplying under
/// bond or LUT, or the declaration of a deemed export (CGST Act s.147). The labels
/// are the accounting product's (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/
/// and help.tallysolutions.com/supplies-to-sez-gst/, read 2026-11-29).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NatureOfTransaction {
    /// "System Inferred": the supply is read from the party and the tax; for a supply to an SEZ
    /// it is a taxable supply with payment of IGST.
    SystemInferred,
    /// "Exports Taxable": an export with payment of IGST (GSTR-1 6A `WPAY`).
    ExportsTaxable,
    /// "Exports – LUT/Bond": an export under bond or LUT, without IGST (GSTR-1 6A `WOPAY`).
    ExportsLutBond,
    /// "Sales to SEZ – Taxable": a supply to an SEZ with payment of IGST.
    SalesToSezTaxable,
    /// "Sales to SEZ – LUT/Bond": a supply to an SEZ under bond or LUT, without IGST.
    SalesToSezLutBond,
    /// "Deemed Exports Taxable": a deemed export (CGST Act s.147) to a registered person, tax
    /// paid; GSTR-1 shows it as a B2B invoice of type "Deemed Exp" (round s67; the product's
    /// GSTR-1 page, read 2026-12-09). The taxes follow the place of supply.
    DeemedExportsTaxable,
    /// "Intrastate Deemed Exports Taxable": as [`NatureOfTransaction::DeemedExportsTaxable`]; the
    /// product's label for one within the State. The taxes follow the place of supply here too.
    IntrastateDeemedExportsTaxable,
}

/// GST taxability of a supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Taxability {
    /// Taxable at a rate.
    Taxable,
    /// Exempt.
    Exempt,
    /// Nil-rated.
    NilRated,
    /// Outside GST.
    NonGst,
}
