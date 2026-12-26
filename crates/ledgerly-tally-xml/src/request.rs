//! Export request builders. **Card X1**.
//!
//! Frozen interface (plan card X1):
//!
//! ```text
//! pub fn list_companies_request() -> String;
//! pub fn masters_request(company: &str, collection: MasterCollection) -> String;
//! pub fn vouchers_request(company: &str, from: Date, to: Date) -> String;
//! ```
//!
//! # Shape and provenance
//!
//! Every request is an `ENVELOPE` with a `HEADER` (`VERSION` 1, `TALLYREQUEST` `Export`, `TYPE`,
//! `ID`) and a `BODY/DESC` holding `STATICVARIABLES` (`SVCURRENTCOMPANY`, `SVFROMDATE`,
//! `SVTODATE`, `SVEXPORTFORMAT`) and, for masters and vouchers, an inline `TDL/TDLMESSAGE`
//! `COLLECTION` naming an object type and the fields to `FETCH`. That shape is the documented one
//! in `docs/research/08-data-interop-editions.md` sections 2.2 and 2.3 (examples a and b). Dates
//! are `YYYYMMDD`.
//!
//! Not yet observed against a running TallyPrime (so the tests that cover them are `derived` from
//! the documented shape only, and a captured export must confirm them): the report name
//! `List of Companies` and its `TYPE`; the object names in `COLLECTION/TYPE` (`Stock Item`,
//! `Voucher Type`, ...); and the `FETCH` field names, including the nested voucher entries.
//! Research 08 says the same of every field name.
//!
//! # Invalid input
//!
//! The three frozen builders return a `String` and cannot fail. A company name is escaped
//! (`&`, `<`, `>`), and a character XML cannot carry is written as a numeric reference, which the
//! receiver rejects as malformed rather than reading a different company. Use
//! [`try_masters_request`] and [`try_vouchers_request`] to reject bad input before sending.

use ledgerly_core::Date;

use crate::TallyXmlError;
use crate::envelope::is_xml_char;

/// `SVEXPORTFORMAT` value that asks for XML.
const EXPORT_FORMAT_XML: &str = "$$SysName:XML";
/// The common fields fetched for every master kind.
const COMMON_FETCH: &str = "GUID, AlterID, Name, Parent";
/// Ledger fields fetched in addition (names as in research 08 section 2.3 example b), with the
/// party details the importer reads (S23), named as the tags of an exported ledger, and the GST
/// Details aggregate (S24), whose "Applicable for Reverse Charge" the importer checks
/// (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-11-29), and
/// (S48) the HSN details, as for a stock item, now that a ledger's GST details are imported, and
/// (S78) a duty ledger's type of tax, GST duty head and rate: `TaxType` and `GSTDutyHead` are the
/// Ledger storage names of the tags page above (rows 96 and 97, read 2026-12-20) and
/// `RateOfTaxCalculation` is the tag of a ledger sample (odoomates/odooapps,
/// `om_tally_base/data/sample/tally_masters.xml`, read 2026-12-20), and (S86) the two tags that
/// say a ledger is one TDS applies to, named in a note only: `TDSRateName` (the nature of
/// payment) and `IsTDSApplicable`, both columns of the Ledger table at
/// <https://cdn.cdata.com/help/HTK/jp/tableau/pg_table-ledger.htm> (read 2026-12-20); pending an
/// observed capture. `LedGSTRegDetails` and `LedMailingDetails` (round s110) are the dated party
/// details of <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21.
/// `PriceLevel` (round s111) is the party's price level; the name is the one a voucher and a price
/// list carry, pending an observed ledger that has one.
const LEDGER_FETCH: &str = "GUID, AlterID, Name, Parent, OpeningBalance, PartyGSTIN, \
LedStateName, IncomeTaxNumber, Address.*, Pincode, CountryName, GSTRegistrationType, \
LedGSTRegDetails.*, LedMailingDetails.*, \
IsBillWiseOn, IsCostCentresOn, GSTDetails.*, HSNDetails.*, TaxType, GSTDutyHead, RateOfTaxCalculation, TDSRateName, IsTDSApplicable, PriceLevel";
/// Stock item fields the importer reads (S23), named as the tags of an exported stock item
/// ("Export Data from Tally Prime Using XML",
/// <https://blog.ghanshyamdigital.com/how-to-use-xml-requests-for-exporting-data-from-tally-prime>,
/// read 2026-11-27), and (round s111) the alternate unit with its two numbers, the closing balance
/// (whose text gives the quantity in both units, which settles what the numbers mean), the batch
/// settings, the price lists and the standard costs and selling prices, named as in the capture
/// `master-feature-data/stock-items-every-field` (TallyPrime 7.2, 2026-12-16,
/// github.com/ComplyEaze/bridge at `3b34a8dd`, read 2026-12-25).
const STOCK_ITEM_FETCH: &str = "GUID, AlterID, Name, Parent, BaseUnits, OpeningBalance, \
OpeningValue, OpeningRate, BatchAllocations.*, GSTDetails.*, HSNDetails.*, CostingMethod, \
LanguageName.*, AdditionalUnits, Denominator, Conversion, ClosingBalance, IsBatchWiseOn, \
HasMfgDate, IsPerishableOn, FullPriceList.*, StandardPriceList.*, StandardCostList.*";
/// Unit fields the importer reads (S23), named as the tags of the help's sample unit
/// (<https://help.tallysolutions.com/sample-xml/>, read 2026-11-27), and its GST unit code (round
/// s110), "Reporting UQC Details" of
/// <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21.
const UNIT_FETCH: &str = "GUID, AlterID, Name, Parent, IsSimpleUnit, OriginalName, \
DecimalPlaces, BaseUnits, AdditionalUnits, Conversion, ReportingUQCDetails.*";
/// Cost centre fields the importer reads (S23): the category.
const COST_CENTRE_FETCH: &str = "GUID, AlterID, Name, Parent, Category";
/// Inline collection name for vouchers.
const VOUCHER_COLLECTION: &str = "LedgerlyVouchers";
/// Voucher fields fetched, with the nested entry lists. The status and invoice flags are fetched
/// so that a voucher with a flag absent from the response is refused, never read as regular.
/// `PartyGSTIN` (round s110) is the buyer's GSTIN on the voucher itself, for a sale whose party is
/// Cash (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, row 139 of the list,
/// read 2026-12-21). `CMPGSTIN` (round s110) is the company's own GSTIN on the voucher (row 129 of
/// the same list).
const VOUCHER_FETCH: &str = "GUID, AlterID, Date, VoucherTypeName, VoucherNumber, \
PartyLedgerName, Narration, ISCANCELLED, ISOPTIONAL, ISPOSTDATED, ISINVOICE, \
PartyGSTIN, CMPGSTIN, PlaceOfSupply, Reference, ReferenceDate, GSTOvrdnIsRevChargeAppl, AllLedgerEntries.*, AllInventoryEntries.*";

/// A kind of master that can be exported as a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MasterCollection {
    /// Account groups (`GROUP`).
    Groups,
    /// Ledgers (`LEDGER`).
    Ledgers,
    /// Stock items (`STOCKITEM`).
    StockItems,
    /// Units of measure (`UNIT`).
    Units,
    /// Godowns (`GODOWN`).
    Godowns,
    /// Cost centres (`COSTCENTRE`).
    CostCentres,
    /// Cost categories (`COSTCATEGORY`).
    CostCategories,
    /// Stock groups (`STOCKGROUP`).
    StockGroups,
    /// Stock categories (`STOCKCATEGORY`).
    StockCategories,
    /// Voucher types (`VOUCHERTYPE`).
    VoucherTypes,
}

impl MasterCollection {
    /// Every kind, in the order the importer reads them (spec 6.7 step 2: parents before
    /// children, voucher types last). This is the one list of master kinds the pull requests.
    pub const ALL: [MasterCollection; 10] = [
        MasterCollection::Groups,
        MasterCollection::Ledgers,
        MasterCollection::Units,
        MasterCollection::StockGroups,
        MasterCollection::StockCategories,
        MasterCollection::StockItems,
        MasterCollection::Godowns,
        MasterCollection::CostCategories,
        MasterCollection::CostCentres,
        MasterCollection::VoucherTypes,
    ];

    /// The name of the inline collection, also the request `ID`.
    #[must_use]
    pub fn collection_name(self) -> &'static str {
        match self {
            MasterCollection::Groups => "LedgerlyGroups",
            MasterCollection::Ledgers => "LedgerlyLedgers",
            MasterCollection::StockItems => "LedgerlyStockItems",
            MasterCollection::Units => "LedgerlyUnits",
            MasterCollection::Godowns => "LedgerlyGodowns",
            MasterCollection::VoucherTypes => "LedgerlyVoucherTypes",
            MasterCollection::CostCentres => "LedgerlyCostCentres",
            MasterCollection::CostCategories => "LedgerlyCostCategories",
            MasterCollection::StockGroups => "LedgerlyStockGroups",
            MasterCollection::StockCategories => "LedgerlyStockCategories",
        }
    }

    /// The object type named in `COLLECTION/TYPE`.
    #[must_use]
    pub fn object_type(self) -> &'static str {
        match self {
            MasterCollection::Groups => "Group",
            MasterCollection::Ledgers => "Ledger",
            MasterCollection::StockItems => "Stock Item",
            MasterCollection::Units => "Unit",
            MasterCollection::Godowns => "Godown",
            MasterCollection::VoucherTypes => "Voucher Type",
            MasterCollection::CostCentres => "Cost Centre",
            MasterCollection::CostCategories => "Cost Category",
            MasterCollection::StockGroups => "Stock Group",
            MasterCollection::StockCategories => "Stock Category",
        }
    }

    /// The `FETCH` list sent for this kind.
    #[must_use]
    pub fn fetch_fields(self) -> &'static str {
        match self {
            MasterCollection::Ledgers => LEDGER_FETCH,
            MasterCollection::StockItems => STOCK_ITEM_FETCH,
            MasterCollection::Units => UNIT_FETCH,
            MasterCollection::CostCentres => COST_CENTRE_FETCH,
            MasterCollection::Groups
            | MasterCollection::Godowns
            | MasterCollection::VoucherTypes
            | MasterCollection::CostCategories
            | MasterCollection::StockGroups
            | MasterCollection::StockCategories => COMMON_FETCH,
        }
    }
}

/// An inline `COLLECTION` definition.
struct CollectionDef<'a> {
    name: &'a str,
    object_type: &'a str,
    fetch: &'a str,
}

/// Lines of XML with two-space indentation.
struct Doc {
    lines: Vec<String>,
}

impl Doc {
    fn new() -> Self {
        Self { lines: Vec::new() }
    }

    fn line(&mut self, depth: usize, text: &str) {
        self.lines.push(format!("{}{}", "  ".repeat(depth), text));
    }

    fn finish(self) -> String {
        let mut out = self.lines.join("\n");
        out.push('\n');
        out
    }
}

/// Renders an export envelope. `variables` values must already be escaped.
fn render(
    kind: &str,
    id: &str,
    variables: &[(&str, String)],
    collection: Option<&CollectionDef<'_>>,
) -> String {
    let mut doc = Doc::new();
    doc.line(0, "<ENVELOPE>");
    doc.line(1, "<HEADER>");
    doc.line(2, "<VERSION>1</VERSION>");
    doc.line(2, "<TALLYREQUEST>Export</TALLYREQUEST>");
    doc.line(2, &format!("<TYPE>{kind}</TYPE>"));
    doc.line(2, &format!("<ID>{id}</ID>"));
    doc.line(1, "</HEADER>");
    doc.line(1, "<BODY>");
    doc.line(2, "<DESC>");
    doc.line(3, "<STATICVARIABLES>");
    for (tag, value) in variables {
        doc.line(4, &format!("<{tag}>{value}</{tag}>"));
    }
    doc.line(3, "</STATICVARIABLES>");
    if let Some(def) = collection {
        doc.line(3, "<TDL>");
        doc.line(4, "<TDLMESSAGE>");
        doc.line(5, &format!("<COLLECTION NAME=\"{}\">", def.name));
        doc.line(6, &format!("<TYPE>{}</TYPE>", def.object_type));
        doc.line(6, &format!("<FETCH>{}</FETCH>", def.fetch));
        doc.line(5, "</COLLECTION>");
        doc.line(4, "</TDLMESSAGE>");
        doc.line(3, "</TDL>");
    }
    doc.line(2, "</DESC>");
    doc.line(1, "</BODY>");
    doc.line(0, "</ENVELOPE>");
    doc.finish()
}

/// Escapes element text. `&`, `<` and `>` become entities; a character XML 1.0 forbids becomes
/// a numeric reference (which a receiver rejects as malformed).
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other if is_xml_char(other) => out.push(other),
            other => {
                out.push_str("&#");
                out.push_str(&u32::from(other).to_string());
                out.push(';');
            }
        }
    }
    out
}

/// `YYYYMMDD`, the date form of `SVFROMDATE` and `SVTODATE`.
fn format_date(date: Date) -> String {
    format!(
        "{:04}{:02}{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn check_company(company: &str) -> Result<(), TallyXmlError> {
    if company.trim().is_empty() {
        return Err(TallyXmlError::Value {
            tag: "SVCURRENTCOMPANY".to_owned(),
            value: company.to_owned(),
            reason: "the company name is empty".to_owned(),
        });
    }
    if let Some(c) = company.chars().find(|c| !is_xml_char(*c)) {
        return Err(TallyXmlError::Value {
            tag: "SVCURRENTCOMPANY".to_owned(),
            value: company.to_owned(),
            reason: format!(
                "the company name has the character U+{:04X}, which XML cannot carry",
                u32::from(c)
            ),
        });
    }
    Ok(())
}

fn check_date(tag: &str, date: Date) -> Result<(), TallyXmlError> {
    if (1..=9999).contains(&date.year()) {
        return Ok(());
    }
    Err(TallyXmlError::Value {
        tag: tag.to_owned(),
        value: format_date(date),
        reason: "the year must be between 1 and 9999 to fit YYYYMMDD".to_owned(),
    })
}

/// The request for the list of companies Tally has open or loaded.
///
/// `TYPE` is `Collection` and `ID` is `List of Companies`; no company is selected, since the
/// answer names the companies. Neither value is observed yet (see the module documentation).
#[must_use]
pub fn list_companies_request() -> String {
    let variables = [("SVEXPORTFORMAT", EXPORT_FORMAT_XML.to_owned())];
    render("Collection", "List of Companies", &variables, None)
}

/// The request for every master of one kind in `company`.
///
/// The company name is escaped; see the module documentation for what happens to a character XML
/// cannot carry. Use [`try_masters_request`] to reject such a name instead.
#[must_use]
pub fn masters_request(company: &str, collection: MasterCollection) -> String {
    let variables = [
        ("SVCURRENTCOMPANY", escape_text(company)),
        ("SVEXPORTFORMAT", EXPORT_FORMAT_XML.to_owned()),
    ];
    let def = CollectionDef {
        name: collection.collection_name(),
        object_type: collection.object_type(),
        fetch: collection.fetch_fields(),
    };
    render("Collection", def.name, &variables, Some(&def))
}

/// The `FETCH` list sent for vouchers (pending an observed capture of the field names).
#[must_use]
pub fn voucher_fetch_fields() -> &'static str {
    VOUCHER_FETCH
}

/// The inline collection name the voucher request uses, also its request `ID`.
#[must_use]
pub fn voucher_collection_name() -> &'static str {
    VOUCHER_COLLECTION
}

/// The request for every voucher dated from `from` to `to` (both inclusive) in `company`.
///
/// Dates are written `YYYYMMDD`. The caller is expected to pass `from <= to` and four-digit
/// years; [`try_vouchers_request`] checks both.
#[must_use]
pub fn vouchers_request(company: &str, from: Date, to: Date) -> String {
    let variables = [
        ("SVCURRENTCOMPANY", escape_text(company)),
        ("SVFROMDATE", format_date(from)),
        ("SVTODATE", format_date(to)),
        ("SVEXPORTFORMAT", EXPORT_FORMAT_XML.to_owned()),
    ];
    let def = CollectionDef {
        name: VOUCHER_COLLECTION,
        object_type: "Voucher",
        fetch: VOUCHER_FETCH,
    };
    render("Collection", def.name, &variables, Some(&def))
}

/// [`masters_request`] after checking the company name.
///
/// # Errors
///
/// [`TallyXmlError::Value`] when the company name is empty or has a character XML cannot carry.
pub fn try_masters_request(
    company: &str,
    collection: MasterCollection,
) -> Result<String, TallyXmlError> {
    check_company(company)?;
    Ok(masters_request(company, collection))
}

/// [`vouchers_request`] after checking the company name and the dates.
///
/// # Errors
///
/// [`TallyXmlError::Value`] when the company name is empty or has a character XML cannot carry,
/// when a year is outside 1 to 9999, or when `to` is before `from`.
pub fn try_vouchers_request(company: &str, from: Date, to: Date) -> Result<String, TallyXmlError> {
    check_company(company)?;
    check_date("SVFROMDATE", from)?;
    check_date("SVTODATE", to)?;
    if to < from {
        return Err(TallyXmlError::Value {
            tag: "SVTODATE".to_owned(),
            value: format_date(to),
            reason: format!(
                "the end date is before the start date {}",
                format_date(from)
            ),
        });
    }
    Ok(vouchers_request(company, from, to))
}

/// The masters whose closing balance [`closing_balances_request`] asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosingObject {
    /// Ledgers: `$ClosingBalance` is the closing balance, an amount.
    Ledger,
    /// Stock items: `$ClosingBalance` is the "Closing Balance in Quantity".
    StockItem,
}

impl ClosingObject {
    /// The inline collection name, also the request `ID`.
    #[must_use]
    pub const fn collection_name(self) -> &'static str {
        match self {
            ClosingObject::Ledger => "LedgerlyLedgerClosing",
            ClosingObject::StockItem => "LedgerlyStockItemClosing",
        }
    }

    const fn object_type(self) -> &'static str {
        match self {
            ClosingObject::Ledger => "Ledger",
            ClosingObject::StockItem => "Stock Item",
        }
    }

    /// The `FETCH` list of [`closing_balances_request`]. A stock item's `$ClosingValue` "shows the
    /// closing value" in the example of the `Line` attribute
    /// (<https://help.tallysolutions.com/line-definition-attributes/>, read 2026-12-25).
    const fn fetch(self) -> &'static str {
        match self {
            ClosingObject::Ledger => "GUID, AlterID, Name, Parent, ClosingBalance",
            ClosingObject::StockItem => "GUID, AlterID, Name, Parent, ClosingBalance, ClosingValue",
        }
    }
}

/// The request for the closing balance of every ledger or stock item of `company` for the
/// period `from` to `to`.
///
/// `ClosingBalance` is a documented method of the Ledger object (the help's "Simple Trial
/// Balance" sample sets a field to `$ClosingBalance` over a Ledger collection) and of the Stock
/// Item object, "Closing Balance in Quantity" (TDL reference appendix,
/// <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>,
/// and <https://help.tallysolutions.com/sample-xml/>, both read 2026-11-28). `SVFROMDATE` and
/// `SVTODATE` "provide from-date" and "the To-date of the period" (the same sample-xml page,
/// "Common Variables used in Tally Reports"). The field name in the response is `pending` an
/// observed capture.
///
/// # Errors
/// As [`try_vouchers_request`].
pub fn closing_balances_request(
    company: &str,
    object: ClosingObject,
    from: Date,
    to: Date,
) -> Result<String, TallyXmlError> {
    try_vouchers_request(company, from, to)?;
    let variables = [
        ("SVCURRENTCOMPANY", escape_text(company)),
        ("SVFROMDATE", format_date(from)),
        ("SVTODATE", format_date(to)),
        ("SVEXPORTFORMAT", EXPORT_FORMAT_XML.to_owned()),
    ];
    let def = CollectionDef {
        name: object.collection_name(),
        object_type: object.object_type(),
        fetch: object.fetch(),
    };
    Ok(render("Collection", def.name, &variables, Some(&def)))
}
