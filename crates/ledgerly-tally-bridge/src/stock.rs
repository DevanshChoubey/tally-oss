//! Inventory and cost masters, party details, and the stock and cost-centre parts of vouchers
//! (S23), shared by the live pull ([`crate::mapping`]) and the file import
//! ([`crate::file_import`]).
//!
//! Every builder reads one master from the other program's XML and resolves the names it uses
//! against a [`Masters`] (the company's, or the pull's masters mapped so far). It returns the
//! master with id 0 for the caller to number, and the fields it did not import. A value that
//! cannot be read, or a name that does not resolve, is a [`MapError`]: nothing is guessed.
//!
//! # Sources (all read 2026-11-27)
//!
//! - Units, stock items, godowns and the two vouchers with stock:
//!   <https://help.tallysolutions.com/sample-xml/>. A unit has `NAME` (its symbol),
//!   `ISSIMPLEUNIT` (mandatory), `ORIGINALNAME` (formal name) and `DECIMALPLACES`; a compound
//!   unit has `BASEUNITS`, `ADDITIONALUNITS` and `CONVERSION`, "the conversion factor from base to
//!   additional unit" (Doz of 12 Nos: 1 Doz = 12 Nos). A stock item has `NAME`, `BASEUNITS`,
//!   `PARENT` (its stock group), `OPENINGBALANCE` (quantity), `OPENINGRATE`, `OPENINGVALUE`,
//!   `GODOWN` and `BATCHNAME`, and `NAME.LIST` for its aliases. "Main Location" is the default
//!   godown "in masters and transactions", and "Primary Batch" is the batch name when batches are
//!   not in use. An inventory line is `ALLINVENTORYENTRIES.LIST` with `ACCOUNTINGALLOCATIONS.LIST`
//!   (the sales ledger) and `BATCHALLOCATIONS.LIST` (godown and batch); in voucher mode the lines
//!   are `INVENTORYALLOCATIONS.LIST` under the sales ledger's line; `ISDEEMEDPOSITIVE` "is set to
//!   NO for outward transactions".
//! - An exported stock item (blog.ghanshyamdigital.com, "Export Data from Tally Prime Using XML",
//!   observed by a third party): `<OPENINGBALANCE> 100 pcs</OPENINGBALANCE>`,
//!   `<OPENINGVALUE>-1200000.00</OPENINGVALUE>`, and a `BATCHALLOCATIONS.LIST` with
//!   `GODOWNNAME`, `BATCHNAME`, `OPENINGBALANCE`, `OPENINGVALUE` and
//!   `<OPENINGRATE>12000.00/pcs</OPENINGRATE>`; GST in `GSTDETAILS.LIST` (`APPLICABLEFROM`,
//!   `TAXABILITY`, `STATEWISEDETAILS.LIST` / `RATEDETAILS.LIST` with `GSTRATEDUTYHEAD` and
//!   `GSTRATE`) and the HSN in `HSNDETAILS.LIST` / `HSNCODE`. The opening value is written
//!   negative in the export and positive in the help's import sample, so only its size is read.
//! - "Applicable for Reverse Charge": `IsReverseChargeApplicable` (Logical) of the common object
//!   GST Details, which the Stock Item (row 84) and the Ledger (row 103) hold as their "GST
//!   Details" aggregate (TallyPrime Release 3.0 "Schema Changes in GST Details",
//!   <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-11-29). It is
//!   read as `ISREVERSECHARGEAPPLICABLE` inside `GSTDETAILS.LIST`, the export's spelling of the
//!   other GST Details fields above; that spelling is derived, not observed in an export (pending
//!   an observed capture). The books keep one undated flag, so dated entries that disagree are
//!   refused.
//! - A ledger's GST details (round s48): the same page lists `GSTNatureofTransaction`,
//!   `Taxability` and `IsReverseChargeApplicable` among the common GST Details fields (read
//!   2026-12-07). They are read from the ledger's `GSTDETAILS.LIST` as for an item, with the
//!   nature as `GSTNATUREOFTRANSACTION` holding the product's label (spelling derived, pending an
//!   observed export). The books keep one undated classification per ledger, so only details that
//!   agree on every date are imported (see [`ledger_gst`]); a ledger that says reverse charge Yes
//!   with details that cannot be imported is refused.
//! - Costing method: Average Cost "is the default costing method"
//!   (<https://help.tallysolutions.com/costing-methods/>), so an item without `COSTINGMETHOD` is
//!   valued at average cost; the names on that page are the values read, and [`AVG_COST`].
//! - Cost centres: a voucher line's `CATEGORYALLOCATIONS.LIST` holds `CATEGORY` and
//!   `COSTCENTREALLOCATIONS.LIST` entries with `NAME` and `AMOUNT` (TDL reference appendix,
//!   <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>).
//!   A centre's category is "Primary Cost Category" unless another is chosen
//!   (<https://help.tallysolutions.com/cost-centres-in-tallyprime-faq/>).
//! - Party details: `PARTYGSTIN`, `LEDSTATENAME`, `ADDRESS.LIST` / `ADDRESS`, `PINCODE`,
//!   `COUNTRYNAME` (sample-xml), the PAN in `INCOMETAXNUMBER` (`$IncomeTaxNumber`, "The PAN/IT
//!   No. number provided in the ledger",
//!   <https://help.tallysolutions.com/docs/te9rel66/Data_Management/list_of_odbc_fields_of_a_ledger.htm>),
//!   and `GSTREGISTRATIONTYPE` with the types Regular, Regular – SEZ, Composition and
//!   Unregistered/Consumer
//!   (<https://help.tallysolutions.com/tally-prime/gst-master-setup/india-gst-creating-party-ledgers-for-gst-tally/>).

use std::str::FromStr;

use ledgerly_core::{
    BatchId, CostCategoryId, CostCentreId, Date, Decimal, DrCr, GodownId, Gstin, Hsn, LedgerId,
    Paise, Pan, Qty, Rate, StateCode, StockGroupId, StockItemId, TallyRef, Uin, UnitId,
};
use ledgerly_model::seed_godowns::MAIN_LOCATION;
use ledgerly_model::{
    Address, BaseVoucherKind, Batch, CostAllocation, CostCategory, CostCentre, Godown,
    GodownAllocation, GstClassification, GstHistory, InventoryLine, LedgerLine, Masters,
    NatureOfTransaction, OpeningStock, PartyDetails, RegistrationType, StockGroup, StockItem,
    TaxDetails, TaxLedgerKind, Taxability, Unit, UnitKind, ValuationMethod,
};
use ledgerly_tally_xml::masters::RawElement;
use ledgerly_tally_xml::vouchers::{
    RawNode, TBatchAllocation, TInventoryEntry, TLedgerEntry, TQty, TVoucher, inventory_entry_of,
    ledger_entry_of, parse_amount, parse_quantity, parse_rate_text, parse_tally_date,
};

use crate::mapping::{MapError, extra_text, normalize_parent, parse_yes_no};

/// The godown every company has (sample-xml: "the default value in masters and transactions").
pub(crate) const MAIN_LOCATION_NAME: &str = "Main Location";
/// The batch name used when batches are not in use (sample-xml).
pub(crate) const PRIMARY_BATCH: &str = "Primary Batch";
/// The category of a cost centre that names none (cost centres FAQ).
pub(crate) const PRIMARY_COST_CATEGORY: &str = "Primary Cost Category";

/// One master's fields, from the live pull or from a file.
pub(crate) struct Fields<'a> {
    /// `unit`, `stock item` and so on.
    pub(crate) kind: &'static str,
    /// The master's name.
    pub(crate) name: &'a str,
    /// The `PARENT` text, as written.
    pub(crate) parent: Option<&'a str>,
    /// Attributes of the master element.
    pub(crate) attributes: &'a [(String, String)],
    /// Child elements other than the common fields.
    pub(crate) extra: &'a [RawElement],
    /// Identity in the other program, when known.
    pub(crate) tally: Option<TallyRef>,
}

impl Fields<'_> {
    pub(crate) fn object(&self) -> String {
        format!("{} '{}'", self.kind, self.name)
    }

    /// The fields other than `consumed` that are not imported.
    pub(crate) fn dropped(&self, consumed: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        for element in self.extra {
            if !consumed.contains(&element.name.as_str()) {
                out.push(format!("field <{}> is not imported", element.name));
            }
        }
        for (key, value) in self.attributes {
            let empty_reserved = key == "RESERVEDNAME" && value.trim().is_empty();
            if key != "NAME" && key != "ACTION" && key != "Action" && !empty_reserved {
                out.push(format!("attribute {key} is not imported"));
            }
        }
        out
    }
}

/// A master built from the file, with the fields that were not imported.
pub(crate) struct Built<T> {
    pub(crate) value: T,
    pub(crate) dropped: Vec<String>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn unknown(object: &str, kind: &'static str, name: &str) -> MapError {
    MapError::UnknownMaster {
        object: object.to_owned(),
        kind,
        name: name.trim().to_owned(),
    }
}

fn bad(object: &str, tag: &str, value: &str, reason: &str) -> MapError {
    MapError::BadValue {
        object: object.to_owned(),
        tag: tag.to_owned(),
        value: value.to_owned(),
        reason: reason.to_owned(),
    }
}

fn unsupported(what: String, reason: &str) -> MapError {
    MapError::Unsupported {
        what,
        reason: reason.to_owned(),
    }
}

/// An `APPLICABLEFROM` date.
pub(crate) fn parse_from(object: &str, text: &str) -> Result<ledgerly_core::Date, MapError> {
    parse_tally_date(text).map_err(|e| read(object, &e))
}

fn read(object: &str, e: &ledgerly_tally_xml::TallyXmlError) -> MapError {
    MapError::Read {
        object: object.to_owned(),
        reason: e.to_string(),
    }
}

/// Text with control characters removed and trimmed (the other program writes `&#4;` before
/// built-in names such as `Primary` or `Any`).
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn child<'a>(extra: &'a [RawElement], tag: &str) -> Option<&'a RawElement> {
    extra.iter().find(|e| e.name == tag)
}

pub(crate) fn children<'a>(
    extra: &'a [RawElement],
    tag: &'a str,
) -> impl Iterator<Item = &'a RawElement> {
    extra.iter().filter(move |e| e.name == tag)
}

// ---------------------------------------------------------------------------------------------
// Name lookups
// ---------------------------------------------------------------------------------------------

pub(crate) fn unit_named(m: &Masters, symbol: &str) -> Option<UnitId> {
    m.units
        .values()
        .find(|u| same(&u.symbol, symbol))
        .map(|u| u.id)
}

pub(crate) fn stock_group_named(m: &Masters, name: &str) -> Option<StockGroupId> {
    m.stock_groups
        .values()
        .find(|g| same(&g.name, name))
        .map(|g| g.id)
}

pub(crate) fn godown_named(m: &Masters, name: &str) -> Option<GodownId> {
    m.godowns
        .values()
        .find(|g| same(&g.name, name))
        .map(|g| g.id)
}

pub(crate) fn item_named<'a>(m: &'a Masters, name: &str) -> Option<&'a StockItem> {
    m.stock_items
        .values()
        .find(|i| same(&i.name, name) || i.aliases.iter().any(|a| same(a, name)))
}

pub(crate) fn category_named(m: &Masters, name: &str) -> Option<CostCategoryId> {
    m.cost_categories
        .values()
        .find(|c| same(&c.name, name))
        .map(|c| c.id)
}

pub(crate) fn centre_named<'a>(m: &'a Masters, name: &str) -> Option<&'a CostCentre> {
    m.cost_centres.values().find(|c| same(&c.name, name))
}

fn batch_named(m: &Masters, item: StockItemId, name: &str) -> Option<BatchId> {
    m.batches
        .values()
        .find(|b| b.item == item && same(&b.name, name))
        .map(|b| b.id)
}

// ---------------------------------------------------------------------------------------------
// Units, stock groups, godowns, cost categories and centres
// ---------------------------------------------------------------------------------------------

const UNIT_FIELDS: [&str; 8] = [
    "ISSIMPLEUNIT",
    "ORIGINALNAME",
    "DECIMALPLACES",
    "BASEUNITS",
    "ADDITIONALUNITS",
    "CONVERSION",
    "RESERVEDNAME",
    UNIT_CODE_LIST,
];

/// A unit's dated GST unit codes: the aggregate `Reporting UQC Details` with `Applicable From` and
/// `Reporting UQCName` (rows 76 to 78 of
/// <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21), spelt as
/// the page's other aggregates are in an export (`GSTDETAILS.LIST`). No page read shows a value;
/// it is taken only as a code of three capital letters, alone or before a hyphen and its name
/// (`NOS-NUMBERS`). Both are pending an observed capture.
const UNIT_CODE_LIST: &str = "REPORTINGUQCDETAILS.LIST";
const UNIT_CODE_NAME: &str = "REPORTINGUQCNAME";

/// How a stock item says Average Cost: the native stock item sample on
/// <https://help.tallysolutions.com/tally-prime-integration-using-json-1/> (read 2026-12-25) has
/// "costing method": "Avg. Cost".
pub(crate) const AVG_COST: &str = "Avg. Cost";

/// The GST unit code the export gives a unit, and what of it was not imported. The books hold one
/// undated code, so dated codes that differ are not chosen between.
fn unit_code(extra: &[RawElement]) -> (Option<String>, Vec<String>) {
    let mut code: Option<String> = None;
    for text in extra
        .iter()
        .filter(|e| e.name == UNIT_CODE_LIST)
        .filter_map(|e| extra_text(&e.children, UNIT_CODE_NAME))
        .map(clean)
        .filter(|t| !t.is_empty())
    {
        let letters = text.split('-').next().unwrap_or_default().trim();
        if letters.len() != 3 || !letters.bytes().all(|b| b.is_ascii_uppercase()) {
            return (
                None,
                vec![format!(
                    "its <{UNIT_CODE_NAME}> is '{text}', which does not start with a code of \
                     three capital letters: it is not imported"
                )],
            );
        }
        match &code {
            Some(before) if before != letters => {
                return (
                    None,
                    vec![format!(
                        "its GST unit code changes from {before} to {letters} on a date, and a \
                         unit has one code here: neither is imported"
                    )],
                );
            }
            Some(_) => {}
            None => code = Some(letters.to_owned()),
        }
    }
    (code, Vec::new())
}

/// What to tell the user about `unit` when it has no GST unit code. The code is never guessed from
/// the unit's name: that needs the official list of codes to match against.
pub(crate) fn no_unit_code_note(unit: &Unit) -> Option<String> {
    unit.uqc.is_none().then(|| {
        "it has no GST unit code (UQC): GSTR-1 needs one for goods sold in this unit, and its \
         JSON is not made until the code is set on the unit"
            .to_owned()
    })
}

/// A unit. A compound unit keeps the file's `NAME` as its symbol, so the stock items that name
/// it resolve; with no `NAME` it is called `<base> of <conversion> <additional>`. With no
/// `DECIMALPLACES` a simple unit takes whole quantities only, so a fractional quantity is refused
/// later rather than rounded. Its GST unit code is read by [`unit_code`].
pub(crate) fn unit(f: &Fields<'_>, m: &Masters) -> Result<Built<Unit>, MapError> {
    let object = f.object();
    let simple_text = extra_text(f.extra, "ISSIMPLEUNIT").ok_or_else(|| {
        unsupported(
            format!("{object} has no <ISSIMPLEUNIT>"),
            "whether a unit is simple or compound is mandatory in the import form and is not \
             guessed",
        )
    })?;
    let simple = parse_yes_no(&object, "ISSIMPLEUNIT", simple_text)?;
    let formal_name = extra_text(f.extra, "ORIGINALNAME")
        .unwrap_or_default()
        .to_owned();
    let (kind, decimals, symbol) = if simple {
        let decimals = match extra_text(f.extra, "DECIMALPLACES") {
            None => 0,
            Some(t) => t
                .parse::<u8>()
                .map_err(|_| bad(&object, "DECIMALPLACES", t, "is not a whole number"))?,
        };
        (UnitKind::Simple, decimals, f.name.trim().to_owned())
    } else {
        let part = |tag: &str| {
            let name = extra_text(f.extra, tag).ok_or_else(|| {
                unsupported(
                    format!("{object} is compound but has no <{tag}>"),
                    "a compound unit needs both of its units",
                )
            })?;
            unit_named(m, name)
                .map(|id| (id, name.to_owned()))
                .ok_or_else(|| unknown(&object, "unit", name))
        };
        let (first, first_name) = part("BASEUNITS")?;
        let (second, second_name) = part("ADDITIONALUNITS")?;
        let conversion = extra_text(f.extra, "CONVERSION").ok_or_else(|| {
            unsupported(
                format!("{object} is compound but has no <CONVERSION>"),
                "a compound unit needs its conversion factor",
            )
        })?;
        let factor = Decimal::from_str(conversion.trim())
            .map_err(|_| bad(&object, "CONVERSION", conversion, "is not a number"))?;
        let symbol = if f.name.trim().is_empty() {
            format!("{first_name} of {conversion} {second_name}")
        } else {
            f.name.trim().to_owned()
        };
        (
            UnitKind::Compound {
                first,
                factor,
                second,
            },
            0,
            symbol,
        )
    };
    let (uqc, mut dropped) = unit_code(f.extra);
    dropped.extend(f.dropped(&UNIT_FIELDS));
    Ok(Built {
        value: Unit {
            id: UnitId(0),
            symbol,
            formal_name,
            decimals,
            kind,
            uqc,
            tally: f.tally.clone(),
        },
        dropped,
    })
}

/// A stock group under its parent stock group (`Primary` or none is the top).
pub(crate) fn stock_group(f: &Fields<'_>, m: &Masters) -> Result<Built<StockGroup>, MapError> {
    let parent = match normalize_parent(f.parent) {
        None => None,
        Some(p) => Some(
            stock_group_named(m, &p).ok_or_else(|| MapError::UnknownParent {
                kind: "stock group",
                name: f.name.to_owned(),
                parent: p,
            })?,
        ),
    };
    Ok(Built {
        value: StockGroup {
            id: StockGroupId(0),
            name: f.name.trim().to_owned(),
            parent,
            ineligible_itc: None,
            tally: f.tally.clone(),
        },
        dropped: f.dropped(&["RESERVEDNAME"]),
    })
}

/// A godown under its parent godown (`Primary` or none is the top).
pub(crate) fn godown(f: &Fields<'_>, m: &Masters) -> Result<Built<Godown>, MapError> {
    let parent = match normalize_parent(f.parent) {
        None => None,
        Some(p) => Some(godown_named(m, &p).ok_or_else(|| MapError::UnknownParent {
            kind: "godown",
            name: f.name.to_owned(),
            parent: p,
        })?),
    };
    Ok(Built {
        value: Godown {
            id: GodownId(0),
            name: f.name.trim().to_owned(),
            parent,
            tally: f.tally.clone(),
        },
        dropped: f.dropped(&["RESERVEDNAME"]),
    })
}

/// A cost category.
pub(crate) fn cost_category(f: &Fields<'_>) -> Built<CostCategory> {
    Built {
        value: CostCategory {
            id: CostCategoryId(0),
            name: f.name.trim().to_owned(),
        },
        dropped: f.dropped(&["RESERVEDNAME"]),
    }
}

/// A cost centre in its `CATEGORY` (Primary Cost Category when the file names none), under its
/// parent centre. A parent in another category is refused: the other program refuses a centre
/// that does not belong to its category.
pub(crate) fn cost_centre(f: &Fields<'_>, m: &Masters) -> Result<Built<CostCentre>, MapError> {
    let object = f.object();
    let category_name =
        extra_text(f.extra, "CATEGORY").map_or_else(|| PRIMARY_COST_CATEGORY.to_owned(), clean);
    let category = category_named(m, &category_name)
        .ok_or_else(|| unknown(&object, "cost category", &category_name))?;
    let parent = match normalize_parent(f.parent) {
        None => None,
        Some(p) => {
            let found = centre_named(m, &p).ok_or_else(|| MapError::UnknownParent {
                kind: "cost centre",
                name: f.name.to_owned(),
                parent: p.clone(),
            })?;
            if found.category != category {
                return Err(unsupported(
                    format!("{object} is under '{p}', which is in another cost category"),
                    "a cost centre and its parent are in one category",
                ));
            }
            Some(found.id)
        }
    };
    Ok(Built {
        value: CostCentre {
            id: CostCentreId(0),
            name: f.name.trim().to_owned(),
            category,
            parent,
        },
        dropped: f.dropped(&["CATEGORY", "RESERVEDNAME"]),
    })
}

// ---------------------------------------------------------------------------------------------
// Stock items
// ---------------------------------------------------------------------------------------------

/// Opening stock in a named batch: the batch master must exist before the opening can name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BatchOpening {
    pub(crate) batch: String,
    pub(crate) godown: GodownId,
    pub(crate) qty: Qty,
    pub(crate) rate: Rate,
}

/// A stock item, its openings outside batches already in `item.opening`, and its openings in
/// named batches still to be added once the batches exist.
pub(crate) struct ItemPlan {
    pub(crate) item: StockItem,
    pub(crate) batch_openings: Vec<BatchOpening>,
    pub(crate) dropped: Vec<String>,
    /// "Applicable for Reverse Charge" as the export says it; `None` when it does not say, so a
    /// master already in the company keeps its own value (`item.reverse_charge` is then No).
    pub(crate) reverse_charge: Option<bool>,
    /// Whether the item comes with a GST rate of its own, so a purchase of it can be priced.
    pub(crate) priced: bool,
    /// Every taxable entry of the file's dated GST details, when some other entry of them was not
    /// taken; `None` when all were, or there are none ([`crate::kept_here::rates`]).
    pub(crate) gst_unread: Option<Vec<GstHistory>>,
}

/// An item's dated GST rates as a file gives them.
struct GstRates {
    /// The rates to take.
    taken: Vec<GstHistory>,
    /// As [`ItemPlan::gst_unread`].
    unread: Option<Vec<GstHistory>>,
    /// What was not taken.
    dropped: Vec<String>,
}

impl ItemPlan {
    /// Refuses a new item that comes with a rate but whose export does not say "Applicable for
    /// Reverse Charge": neither the schema page nor the help says what a missing flag means, so
    /// No would be a guess that prices a purchase of the item as forward charge. An item with no
    /// rate here prices nothing, so it is created (with No) and the note asks for both.
    ///
    /// # Errors
    /// [`MapError::Unsupported`] for such an item.
    pub(crate) fn check_new(&self, object: &str) -> Result<(), MapError> {
        if self.reverse_charge.is_none() && self.priced {
            return Err(unsupported(
                format!(
                    "{object}: its GST details give a rate but do not say whether \"Applicable \
                     for Reverse Charge\" is set"
                ),
                "a missing flag is not taken as No, which would tax a purchase of the item as \
                 forward charge; create the item here and set the flag with its rate, or export \
                 it with its GST details in full",
            ));
        }
        Ok(())
    }

    /// The batch masters the openings need, numbered from `first`.
    pub(crate) fn batches(&self, item: StockItemId, first: u64) -> Result<Vec<Batch>, MapError> {
        let mut out: Vec<Batch> = Vec::new();
        let mut next = first;
        for o in &self.batch_openings {
            if out.iter().any(|b| same(&b.name, &o.batch)) {
                continue;
            }
            out.push(Batch {
                id: BatchId(next),
                item,
                name: o.batch.clone(),
                mfg: None,
                expiry: None,
            });
            next = next
                .checked_add(1)
                .ok_or(MapError::IdOverflow { what: "batches" })?;
        }
        Ok(out)
    }

    /// The item with every opening, its batches numbered as in `batches`.
    pub(crate) fn with_batch_openings(&self, item: &StockItem, batches: &[Batch]) -> StockItem {
        let mut after = item.clone();
        for o in &self.batch_openings {
            let batch = batches
                .iter()
                .find(|b| same(&b.name, &o.batch))
                .map(|b| b.id);
            after.opening.push(OpeningStock {
                godown: o.godown,
                batch,
                qty: o.qty,
                rate: o.rate,
            });
        }
        after
    }
}

const ITEM_FIELDS: [&str; 13] = [
    "BASEUNITS",
    "OPENINGBALANCE",
    "OPENINGRATE",
    "OPENINGVALUE",
    "GODOWN",
    "BATCHNAME",
    "BATCHALLOCATIONS.LIST",
    "GSTDETAILS.LIST",
    "HSNDETAILS.LIST",
    "COSTINGMETHOD",
    "NAME.LIST",
    "LANGUAGENAME.LIST",
    "RESERVEDNAME",
];

/// A stock item. `batch_names_used` says whether vouchers name a batch of it (the live pull
/// looks ahead), which marks the item as kept in batches as a named opening batch does.
pub(crate) fn stock_item(
    f: &Fields<'_>,
    m: &Masters,
    batch_names_used: bool,
) -> Result<ItemPlan, MapError> {
    let object = f.object();
    let unit_name = extra_text(f.extra, "BASEUNITS").ok_or_else(|| {
        unsupported(
            format!("{object} has no <BASEUNITS>"),
            "the unit of measure of a stock item is mandatory",
        )
    })?;
    let unit_id = unit_named(m, unit_name).ok_or_else(|| unknown(&object, "unit", unit_name))?;
    let unit_symbol = m
        .units
        .get(&unit_id)
        .map_or_else(String::new, |u| u.symbol.clone());
    let group = match normalize_parent(f.parent) {
        None => None,
        Some(p) => Some(
            stock_group_named(m, &p).ok_or_else(|| MapError::UnknownParent {
                kind: "stock item",
                name: f.name.to_owned(),
                parent: p,
            })?,
        ),
    };
    let mut dropped = f.dropped(&ITEM_FIELDS);
    let (opening, batch_openings) = item_openings(&object, f.extra, m, &unit_symbol)?;
    let rates = gst_history(&object, f.extra)?;
    dropped.extend(rates.dropped);
    let gst_history = rates.taken;
    let valuation = match extra_text(f.extra, "COSTINGMETHOD").map(clean).as_deref() {
        None | Some("Average Cost" | AVG_COST) => ValuationMethod::AverageCost,
        Some("FIFO") => ValuationMethod::Fifo,
        Some("Last Purchase Cost") => ValuationMethod::LastPurchaseCost,
        Some(other) => {
            return Err(unsupported(
                format!("{object} has costing method '{other}'"),
                "only Average Cost, FIFO and Last Purchase Cost are imported (standard costs are \
                 not read from the export)",
            ));
        }
    };
    let aliases = item_aliases(f);
    let reverse_charge = reverse_charge_said(&object, f.extra)?;
    let priced = !gst_history.is_empty();
    if reverse_charge.is_none() && children(f.extra, "GSTDETAILS.LIST").next().is_some() {
        dropped.push(
            "the GST details do not say whether \"Applicable for Reverse Charge\" is set: an \
             item already here keeps its own; set it on the item with its GST rate"
                .to_owned(),
        );
    }
    Ok(ItemPlan {
        item: StockItem {
            id: StockItemId(0),
            name: f.name.trim().to_owned(),
            aliases,
            group,
            unit: unit_id,
            alt_unit: None,
            hsn: item_hsn(&object, f.extra)?,
            gst_history,
            valuation,
            batches_enabled: batch_names_used || !batch_openings.is_empty(),
            track_mfg_date: false,
            use_expiry_dates: false,
            reverse_charge: reverse_charge.unwrap_or(false),
            opening,
            standard_costs: Vec::new(),
            ineligible_itc: None,
            tally: f.tally.clone(),
            prices: Vec::new(),
            standard_prices: Vec::new(),
            boms: Vec::new(),
        },
        batch_openings,
        dropped,
        reverse_charge,
        priced,
        gst_unread: rates.unread,
    })
}

/// The tag of "Applicable for Reverse Charge" in a `GSTDETAILS.LIST` entry (module sources).
const REVERSE_CHARGE_TAG: &str = "ISREVERSECHARGEAPPLICABLE";

/// What a master's GST details say of "Applicable for Reverse Charge": `Some` when every
/// `GSTDETAILS.LIST` entry gives the same value, `None` when none gives one. Entries that differ,
/// or that give it only in part, are refused: the books keep one undated flag, and a flag that
/// changes on a date (or is unknown on one) cannot be held without being wrong on some purchase.
///
/// # Errors
/// [`MapError::Unsupported`] for entries that do not agree; [`MapError::BadValue`] for a value
/// other than Yes or No.
pub(crate) fn reverse_charge_said(
    object: &str,
    extra: &[RawElement],
) -> Result<Option<bool>, MapError> {
    let mut said: Vec<Option<bool>> = Vec::new();
    for details in children(extra, "GSTDETAILS.LIST") {
        said.push(match extra_text(&details.children, REVERSE_CHARGE_TAG) {
            None => None,
            Some(text) => Some(parse_yes_no(object, REVERSE_CHARGE_TAG, text)?),
        });
    }
    match said.split_first() {
        None => Ok(None),
        Some((first, rest)) if rest.iter().all(|s| s == first) => Ok(*first),
        Some(_) => Err(unsupported(
            format!(
                "{object}: its dated GST details do not all give the same \"Applicable for \
                 Reverse Charge\""
            ),
            "the books keep one undated reverse-charge flag per item or ledger (a dated flag is \
             not built yet), so a flag that changes on a date is not imported with either value",
        )),
    }
}

/// The tag of the nature of transaction in a `GSTDETAILS.LIST` entry (module sources).
const NATURE_TAG: &str = "GSTNATUREOFTRANSACTION";

/// A ledger's GST details (round s48): its classification, and what was not imported, in words.
///
/// - "Applicable for Reverse Charge" as [`reverse_charge_said`];
/// - the taxability and IGST rate when every `GSTDETAILS.LIST` entry gives the same Taxable
///   taxability and rate (the books keep one undated classification per ledger, so a rate that
///   changes on a date is not imported with either value); a taxable entry without its rate is
///   left out with a note (the rate is not guessed);
/// - the HSN/SAC from `HSNDETAILS.LIST` or `GSTDETAILS.LIST`;
/// - the nature of transaction (`GSTNATUREOFTRANSACTION`) when every entry gives the same one the
///   books know (System Inferred, Exports Taxable, Exports – LUT/Bond, Sales to SEZ – Taxable, Sales
///   to SEZ – LUT/Bond); another nature is left out with a note, so a sale through the ledger asks
///   the choice (IGST Act s.16(3)) rather than taking one.
///
/// A ledger whose details give no taxability (taken from its group), or dated ones that differ,
/// has no classification here, with a note; such a ledger marked "Applicable for Reverse Charge"
/// Yes is refused, since the mark lives in the classification and would be lost. Taxable details
/// that do not say the flag are left out too, with a note: as for an item, a missing flag is never
/// taken as No.
///
/// # Errors
/// [`MapError::Unsupported`] and [`MapError::BadValue`] as above.
pub(crate) fn ledger_gst(
    object: &str,
    extra: &[RawElement],
) -> Result<(Option<GstClassification>, Vec<String>), MapError> {
    let reverse_charge = reverse_charge_said(object, extra)?;
    let entries: Vec<&RawElement> = children(extra, "GSTDETAILS.LIST").collect();
    let mut notes = Vec::new();
    let mut said: Vec<(Option<String>, Option<Rate>)> = Vec::new();
    for details in &entries {
        let taxability = extra_text(&details.children, "TAXABILITY").map(clean);
        let rate = igst_rate(object, details)?;
        said.push((taxability, rate));
    }
    let agreed = agreed_details(&said, &mut notes);
    let taxability = match agreed {
        None => None,
        Some((None, _)) => {
            notes.push(
                "its GST details are taken from its group, which is not imported: set the \
                 ledger's GST details here"
                    .to_owned(),
            );
            None
        }
        Some((Some(text), rate)) if text == "Taxable" => Some((Taxability::Taxable, rate)),
        Some((Some(text), _)) => {
            notes.push(format!(
                "GST taxability '{text}' is not imported: set the ledger's GST details here"
            ));
            None
        }
    };
    let Some((taxability, rate_percent)) = taxability else {
        if reverse_charge == Some(true) {
            return Err(unsupported(
                format!("{object} is set \"Applicable for Reverse Charge\" in its GST details"),
                "its taxability and rate cannot be imported (see the notes), and the mark is held \
                 with them, so it would be lost and a purchase through the ledger taken as forward \
                 charge; create the ledger here with its GST details instead",
            ));
        }
        return Ok((None, notes));
    };
    // As for an item, a flag the details leave out is never taken as No; the mark lives in the
    // classification, so the classification is left out with it.
    let Some(reverse_charge) = reverse_charge else {
        notes.push(
            "its GST details do not say whether \"Applicable for Reverse Charge\" is Yes or No, \
             so they are not imported: set the ledger's GST details here"
                .to_owned(),
        );
        return Ok((None, notes));
    };
    let nature = ledger_nature(&entries, &mut notes);
    Ok((
        Some(GstClassification {
            hsn: item_hsn(object, extra)?,
            taxability,
            rate_percent,
            nature,
            reverse_charge,
        }),
        notes,
    ))
}

/// The one taxability and rate every dated entry gives; `None` with a note when an entry is
/// taxable without its rate, or the entries differ.
fn agreed_details(
    said: &[(Option<String>, Option<Rate>)],
    notes: &mut Vec<String>,
) -> Option<(Option<String>, Option<Rate>)> {
    match said.split_first() {
        None => None,
        // The rate is not guessed: the ledger comes in without its details (refused below only
        // when it says reverse charge Yes).
        Some(_)
            if said
                .iter()
                .any(|(t, r)| t.as_deref() == Some("Taxable") && r.is_none()) =>
        {
            notes.push(
                "its taxable GST details have no IGST rate, so they are not imported: set the \
                 ledger's GST details here"
                    .to_owned(),
            );
            None
        }
        Some((first, rest)) if rest.iter().all(|s| s == first) => Some(first.clone()),
        Some(_) => {
            notes.push(
                "its dated GST details differ; the books keep one undated classification per \
                 ledger, so none is imported: set the ledger's GST details here"
                    .to_owned(),
            );
            None
        }
    }
}

/// The nature of transaction every entry gives, when the books know it; a note otherwise.
fn ledger_nature(entries: &[&RawElement], notes: &mut Vec<String>) -> Option<NatureOfTransaction> {
    let said: Vec<Option<String>> = entries
        .iter()
        .map(|d| extra_text(&d.children, NATURE_TAG).map(clean))
        .collect();
    let first = said.first().cloned().flatten();
    if said.iter().any(|s| *s != first) {
        notes.push(
            "its dated GST details differ on the nature of transaction; none is imported"
                .to_owned(),
        );
        return None;
    }
    let text = first?;
    let nature = nature_of(&text);
    if nature.is_none() {
        notes.push(format!(
            "nature of transaction '{text}' is not one the books know; it is not imported"
        ));
    }
    nature
}

/// The nature of transaction named `text`, as the product labels it (any case; a dash may be a
/// hyphen or an en dash, with any spacing around it).
fn nature_of(text: &str) -> Option<NatureOfTransaction> {
    let words: String = text
        .replace('\u{2013}', "-")
        .replace('-', " - ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    match words.as_str() {
        "system inferred" => Some(NatureOfTransaction::SystemInferred),
        "exports taxable" => Some(NatureOfTransaction::ExportsTaxable),
        "exports - lut/bond" => Some(NatureOfTransaction::ExportsLutBond),
        "sales to sez - taxable" => Some(NatureOfTransaction::SalesToSezTaxable),
        "sales to sez - lut/bond" => Some(NatureOfTransaction::SalesToSezLutBond),
        // round s67: the deemed-exports natures with tax (the product's GSTR-1 page, read
        // 2026-12-09); their Exempt and Nil Rated forms are not held and are left out with a note
        "deemed exports taxable" => Some(NatureOfTransaction::DeemedExportsTaxable),
        "intrastate deemed exports taxable" => {
            Some(NatureOfTransaction::IntrastateDeemedExportsTaxable)
        }
        _ => None,
    }
}

fn item_aliases(f: &Fields<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let lists = children(f.extra, "NAME.LIST").chain(
        children(f.extra, "LANGUAGENAME.LIST")
            .flat_map(|l| l.children.iter().filter(|c| c.name == "NAME.LIST")),
    );
    for list in lists {
        for name in list.children.iter().filter(|c| c.name == "NAME") {
            let n = name.text.trim();
            if !n.is_empty() && !same(n, f.name) && !out.iter().any(|a| same(a, n)) {
                out.push(n.to_owned());
            }
        }
    }
    out
}

fn item_hsn(object: &str, extra: &[RawElement]) -> Result<Option<Hsn>, MapError> {
    let from = |list: &'static str| {
        children(extra, list)
            .filter_map(|l| extra_text(&l.children, "HSNCODE"))
            .last()
    };
    match from("HSNDETAILS.LIST").or_else(|| from("GSTDETAILS.LIST")) {
        None => Ok(None),
        Some(code) => Hsn::parse(code)
            .map(Some)
            .map_err(|e| bad(object, "HSNCODE", code, &e.to_string())),
    }
}

/// GST rate history from `GSTDETAILS.LIST`: a taxable entry takes the IGST rate of the `Any`
/// state (the whole rate). An entry with no taxability takes its details from the stock group or
/// company, which is not imported; it is listed, as is one that is not taxable.
///
/// A rate runs until the next entry's date. The rates before an entry that is not imported would
/// run on past it, 18 per cent on goods since exempt, so only the entries after the last such one are
/// taken: before them the item has no rate, and its tax is refused, not wrong (round s110).
fn gst_history(object: &str, extra: &[RawElement]) -> Result<GstRates, MapError> {
    let mut out: Vec<GstHistory> = Vec::new();
    let mut dropped = Vec::new();
    let mut unread: Option<Date> = None;
    let mut undated = false;
    for details in children(extra, "GSTDETAILS.LIST") {
        let Some(from) = extra_text(&details.children, "APPLICABLEFROM") else {
            dropped.push("GST details without an applicable-from date are not imported".to_owned());
            undated = true;
            continue;
        };
        let effective_from = parse_from(object, from)?;
        let taxability = extra_text(&details.children, "TAXABILITY").map(clean);
        if taxability.as_deref() != Some("Taxable") {
            unread = unread.max(Some(effective_from));
        }
        match taxability.as_deref() {
            None => dropped.push(format!(
                "GST details from {effective_from} are taken from the stock group or company; \
                 they are not imported"
            )),
            Some("Taxable") => {
                let rate = igst_rate(object, details)?.ok_or_else(|| {
                    unsupported(
                        format!(
                            "{object}: taxable GST details from {effective_from} have no IGST rate"
                        ),
                        "the rate is not guessed",
                    )
                })?;
                out.push(GstHistory {
                    effective_from,
                    taxability: Taxability::Taxable,
                    rate_percent: Some(rate),
                });
            }
            Some(other) => dropped.push(format!(
                "GST taxability '{other}' from {effective_from} is not imported"
            )),
        }
    }
    out.sort_by_key(|h| h.effective_from);
    let all_taxable = (undated || unread.is_some()).then(|| out.clone());
    if let Some(unread) = unread {
        let all = out.len();
        out.retain(|h| h.effective_from > unread);
        if out.len() < all {
            dropped.push(format!(
                "its GST rates up to {unread} are not imported either: the last of them would \
                 seem to go on after that date. Set the item's GST details here"
            ));
        }
    }
    Ok(GstRates {
        taken: out,
        unread: all_taxable,
        dropped,
    })
}

fn igst_rate(object: &str, details: &RawElement) -> Result<Option<Rate>, MapError> {
    for state in details
        .children
        .iter()
        .filter(|c| c.name == "STATEWISEDETAILS.LIST")
    {
        let name = extra_text(&state.children, "STATENAME").map(clean);
        if name.as_deref().is_some_and(|n| n != "Any") {
            continue;
        }
        for rate in state
            .children
            .iter()
            .filter(|c| c.name == "RATEDETAILS.LIST")
        {
            if extra_text(&rate.children, "GSTRATEDUTYHEAD") == Some("IGST") {
                let Some(text) = extra_text(&rate.children, "GSTRATE") else {
                    return Ok(None);
                };
                let value = Decimal::from_str(text.trim())
                    .map_err(|_| bad(object, "GSTRATE", text, "is not a number"))?;
                return Ok(Some(Rate(value)));
            }
        }
    }
    Ok(None)
}

/// Opening lines: one per `BATCHALLOCATIONS.LIST`, or the item's own fields when it has none.
fn item_openings(
    object: &str,
    extra: &[RawElement],
    m: &Masters,
    unit_symbol: &str,
) -> Result<(Vec<OpeningStock>, Vec<BatchOpening>), MapError> {
    let mut plain = Vec::new();
    let mut batched = Vec::new();
    let allocations: Vec<&RawElement> = children(extra, "BATCHALLOCATIONS.LIST").collect();
    let sources: Vec<(&[RawElement], &str, &str)> = if allocations.is_empty() {
        vec![(extra, "GODOWN", "BATCHNAME")]
    } else {
        allocations
            .iter()
            .map(|a| (a.children.as_slice(), "GODOWNNAME", "BATCHNAME"))
            .collect()
    };
    for (fields, godown_tag, batch_tag) in sources {
        let Some(line) = opening_line(object, fields, unit_symbol)? else {
            continue;
        };
        let godown_name =
            extra_text(fields, godown_tag).map_or_else(|| MAIN_LOCATION_NAME.to_owned(), clean);
        let godown =
            godown_named(m, &godown_name).ok_or_else(|| unknown(object, "godown", &godown_name))?;
        let (qty, rate) = line;
        match extra_text(fields, batch_tag).map(clean) {
            Some(b) if !same(&b, PRIMARY_BATCH) => batched.push(BatchOpening {
                batch: b,
                godown,
                qty,
                rate,
            }),
            Some(_) | None => plain.push(OpeningStock {
                godown,
                batch: None,
                qty,
                rate,
            }),
        }
    }
    Ok((plain, batched))
}

/// The quantity and rate of one opening; `None` when there is no quantity or it is zero.
fn opening_line(
    object: &str,
    fields: &[RawElement],
    unit_symbol: &str,
) -> Result<Option<(Qty, Rate)>, MapError> {
    let Some(qty_text) = extra_text(fields, "OPENINGBALANCE") else {
        return Ok(None);
    };
    let qty = parse_quantity("OPENINGBALANCE", qty_text).map_err(|e| read(object, &e))?;
    check_unit(object, "OPENINGBALANCE", &qty.unit, unit_symbol)?;
    if qty.qty.0.is_zero() {
        return Ok(None);
    }
    if qty.qty.0.is_sign_negative() {
        return Err(unsupported(
            format!("{object} has a negative opening quantity {qty_text}"),
            "negative opening stock is not imported",
        ));
    }
    let given_rate = match extra_text(fields, "OPENINGRATE") {
        None => None,
        Some(t) => {
            let r = parse_rate_text("OPENINGRATE", t).map_err(|e| read(object, &e))?;
            check_unit(object, "OPENINGRATE", &r.unit, unit_symbol)?;
            Some(r.rate)
        }
    };
    let value = match extra_text(fields, "OPENINGVALUE") {
        None => None,
        Some(t) => Some(
            parse_amount("OPENINGVALUE", t)
                .map_err(|e| read(object, &e))?
                .checked_abs()
                .map_err(|e| MapError::Money {
                    context: format!("{object}, opening value"),
                    source: e,
                })?,
        ),
    };
    let rate = match (value, given_rate) {
        (None, Some(r)) => r,
        (None, None) => {
            return Err(unsupported(
                format!("{object} has an opening quantity {qty_text} with no rate or value"),
                "the value of the opening stock is not guessed",
            ));
        }
        (Some(v), given) => {
            let value = Decimal::new(v.get(), 2);
            let derived = value
                .checked_div(qty.qty.0)
                .filter(|r| r.checked_mul(qty.qty.0).is_some_and(|back| back == value));
            match (derived, given) {
                (Some(d), Some(g)) if d != g.0 => {
                    return Err(unsupported(
                        format!(
                            "{object}: opening value {value} is not quantity {} × rate {}",
                            qty.qty.0, g.0
                        ),
                        "only quantity and rate are kept, so a value that differs from them would \
                         change the stock value",
                    ));
                }
                (Some(d), _) => Rate(d.normalize()),
                (None, _) => {
                    return Err(unsupported(
                        format!(
                            "{object}: opening value {value} for quantity {} has no exact rate",
                            qty.qty.0
                        ),
                        "only quantity and rate are kept, so a rounded rate would change the \
                         stock value",
                    ));
                }
            }
        }
    };
    Ok(Some((Qty(qty.qty.0), rate)))
}

/// A unit written with a quantity or rate must be the item's unit (or none).
fn check_unit(object: &str, tag: &str, written: &str, unit_symbol: &str) -> Result<(), MapError> {
    if written.trim().is_empty() || same(written, unit_symbol) {
        Ok(())
    } else {
        Err(unsupported(
            format!("{object}: <{tag}> is in '{written}', not the unit '{unit_symbol}'"),
            "quantities in another unit are not converted",
        ))
    }
}

// ---------------------------------------------------------------------------------------------
// Party details
// ---------------------------------------------------------------------------------------------

/// The ledger fields party details are read from.
pub(crate) const PARTY_FIELDS: [&str; 7] = [
    "PARTYGSTIN",
    "LEDSTATENAME",
    "INCOMETAXNUMBER",
    "ADDRESS.LIST",
    "PINCODE",
    "COUNTRYNAME",
    "GSTREGISTRATIONTYPE",
];

/// The party's GSTIN or UIN. The field ("GSTIN/UIN") holds a GSTIN, or the UIN of a UN body or
/// embassy; a number that is not a GSTIN but is a UIN is kept as the party's UIN, never dropped.
fn party_number(
    object: &str,
    extra: &[RawElement],
) -> Result<(Option<Gstin>, Option<Uin>), MapError> {
    let Some(t) = extra_text(extra, "PARTYGSTIN") else {
        return Ok((None, None));
    };
    match Gstin::parse(t.trim()) {
        Ok(g) => Ok((Some(g), None)),
        Err(e) => match Uin::parse(t.trim()) {
            Ok(u) => Ok((None, Some(u))),
            Err(_) => Err(bad(object, "PARTYGSTIN", t, &e.to_string())),
        },
    }
}

/// The Indian State or territory called `name` (case and control characters ignored).
pub(crate) fn state_named(name: &str) -> Option<StateCode> {
    let name = clean(name);
    StateCode::all().find(|s| same(s.name(), &name))
}

/// The party's state by name; a name that is not an Indian state is left out and said so.
fn party_state(extra: &[RawElement], dropped: &mut Vec<String>) -> Option<StateCode> {
    let name = extra_text(extra, "LEDSTATENAME").map(clean)?;
    let found = state_named(&name);
    if found.is_none() {
        dropped.push(format!(
            "state '{name}' is not an Indian state; not imported"
        ));
    }
    found
}

/// A party's GST and address details from the undated fields, when the ledger carries any
/// ([`crate::party_history`] adds the dated ones). A registration type that is
/// not one of the documented ones, or a GSTIN with no registration type, leaves the details out
/// and says so; a GSTIN or PAN that is not valid is refused.
pub(crate) fn undated_party(
    object: &str,
    extra: &[RawElement],
) -> Result<(Option<PartyDetails>, Vec<String>), MapError> {
    if !PARTY_FIELDS.iter().any(|t| child(extra, t).is_some()) {
        return Ok((None, Vec::new()));
    }
    let mut dropped = Vec::new();
    let (gstin, uin) = party_number(object, extra)?;
    let pan = match extra_text(extra, "INCOMETAXNUMBER") {
        None => None,
        Some(t) => Some(
            Pan::parse(t.trim()).map_err(|e| bad(object, "INCOMETAXNUMBER", t, &e.to_string()))?,
        ),
    };
    let state = party_state(extra, &mut dropped);
    let registration = match extra_text(extra, "GSTREGISTRATIONTYPE")
        .map(clean)
        .as_deref()
    {
        _ if uin.is_some() => {
            dropped.push(
                "the party's number is a UIN, so it is imported as a UIN holder whatever its \
                 registration type says"
                    .to_owned(),
            );
            Some(RegistrationType::Uin)
        }
        Some("Regular") => Some(RegistrationType::Regular),
        Some("Composition") => Some(RegistrationType::Composition),
        Some("Regular - SEZ" | "Regular – SEZ") => Some(RegistrationType::Sez),
        Some("Unregistered" | "Unregistered/Consumer") => Some(RegistrationType::Unregistered),
        Some("Consumer") => Some(RegistrationType::Consumer),
        Some(other) => {
            dropped.push(format!(
                "GST registration type '{other}' is not imported, so the party's GST details are \
                 left out"
            ));
            return Ok((None, dropped));
        }
        None if gstin.is_some() => {
            dropped.push(
                "a GSTIN without a registration type is not imported, so the party's GST details \
                 are left out"
                    .to_owned(),
            );
            return Ok((None, dropped));
        }
        None => Some(RegistrationType::Unregistered),
    };
    let Some(registration) = registration else {
        return Ok((None, dropped));
    };
    let lines = children(extra, "ADDRESS.LIST")
        .flat_map(|l| l.children.iter().filter(|c| c.name == "ADDRESS"))
        .map(|a| a.text.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect();
    Ok((
        Some(PartyDetails {
            registration,
            gstin,
            pan,
            state,
            address: Address {
                lines,
                pincode: extra_text(extra, "PINCODE").map(|p| p.trim().to_owned()),
                state,
                country: extra_text(extra, "COUNTRYNAME").map_or_else(String::new, clean),
            },
            price_level: None,
            uin,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        dropped,
    ))
}

// ---------------------------------------------------------------------------------------------
// Vouchers: cost centres
// ---------------------------------------------------------------------------------------------

/// Whether a child of a ledger line is read by this module rather than dropped.
pub(crate) fn is_read_here(node: &RawNode) -> bool {
    matches!(
        node.name.as_str(),
        "CATEGORYALLOCATIONS.LIST" | "INVENTORYALLOCATIONS.LIST"
    )
}

fn node_text<'a>(node: &'a RawNode, tag: &str) -> Option<&'a str> {
    node.children
        .iter()
        .find(|c| c.name == tag)
        .map(|c| c.text.trim())
        .filter(|t| !t.is_empty())
}

/// Whether a list has an entry: one the other program writes empty says nothing.
fn holds_something(node: &RawNode) -> bool {
    !node.children.is_empty() || !node.text.trim().is_empty()
}

/// The cost-centre allocations of a ledger line. Each category's centres must total the line in
/// the line's sign (debit negative), and each centre must be in its category.
pub(crate) fn line_cost(
    label: &str,
    entry: &TLedgerEntry,
    m: &Masters,
) -> Result<Vec<CostAllocation>, MapError> {
    let money = |e| MapError::Money {
        context: format!("{label}, cost centres on '{}'", entry.ledger_name),
        source: e,
    };
    let line = match entry.side {
        DrCr::Dr => entry.amount.checked_neg().map_err(money)?,
        DrCr::Cr => entry.amount,
    };
    let mut out = Vec::new();
    for cat in entry
        .extra
        .iter()
        .filter(|n| n.name == "CATEGORYALLOCATIONS.LIST" && holds_something(n))
    {
        let name =
            node_text(cat, "CATEGORY").map_or_else(|| PRIMARY_COST_CATEGORY.to_owned(), clean);
        let category =
            category_named(m, &name).ok_or_else(|| unknown(label, "cost category", &name))?;
        let mut total = Paise::ZERO;
        for alloc in cat
            .children
            .iter()
            .filter(|c| c.name == "COSTCENTREALLOCATIONS.LIST" && holds_something(c))
        {
            let centre_name = node_text(alloc, "NAME").ok_or_else(|| {
                unsupported(
                    format!(
                        "{label}: a cost-centre allocation on '{}' has no name",
                        entry.ledger_name
                    ),
                    "the centre is not guessed",
                )
            })?;
            let centre = centre_named(m, centre_name)
                .ok_or_else(|| unknown(label, "cost centre", centre_name))?;
            if centre.category != category {
                return Err(unsupported(
                    format!("{label}: cost centre '{centre_name}' is not in category '{name}'"),
                    "a centre is allocated only in its own category",
                ));
            }
            let raw = node_text(alloc, "AMOUNT").ok_or_else(|| {
                unsupported(
                    format!("{label}: cost centre '{centre_name}' has no amount"),
                    "the amount is not guessed",
                )
            })?;
            let amount = parse_amount("AMOUNT", raw).map_err(|e| read(label, &e))?;
            if amount.is_negative() != line.is_negative() && !amount.is_zero() {
                return Err(unsupported(
                    format!(
                        "{label}: cost centre '{centre_name}' is on the other side of the line \
                         for '{}'",
                        entry.ledger_name
                    ),
                    "an allocation against the line's side is not imported",
                ));
            }
            total = total.checked_add(amount).map_err(money)?;
            out.push(CostAllocation {
                category,
                centre: centre.id,
                amount: amount.checked_abs().map_err(money)?,
            });
        }
        if total != line {
            return Err(MapError::CostSumMismatch {
                voucher: label.to_owned(),
                ledger: entry.ledger_name.clone(),
                category: name,
                allocated: total.get(),
                line: line.get(),
            });
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Vouchers: stock
// ---------------------------------------------------------------------------------------------

/// The stock side of a voucher.
#[derive(Debug, Default)]
pub(crate) struct VoucherStock {
    /// Ledger lines of the inventory lines' accounting allocations (the sales or purchase
    /// ledger), in order, items of one ledger on one line (`crate::same_ledger`). The books post
    /// ledger lines only.
    pub(crate) ledger_lines: Vec<LedgerLine>,
    /// The inventory lines.
    pub(crate) inventory: Vec<InventoryLine>,
    /// Batches the voucher names that are not in the masters, numbered from the `first_batch`
    /// given.
    pub(crate) new_batches: Vec<Batch>,
    /// Items that must be marked as kept in batches first.
    pub(crate) enable_batches: Vec<StockItemId>,
    /// Fields read but not imported.
    pub(crate) dropped: Vec<String>,
    /// The tracking numbers of a credit note's lines ([`crate::returned_once`]).
    pub(crate) credit_tracking: Vec<String>,
}

/// Inward or outward stock.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    In,
    Out,
}

fn way_of(label: &str, kind: BaseVoucherKind) -> Result<Way, MapError> {
    match kind {
        BaseVoucherKind::Purchase
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::CreditNote => Ok(Way::In),
        BaseVoucherKind::Sales | BaseVoucherKind::DeliveryNote | BaseVoucherKind::RejectionOut => {
            Ok(Way::Out)
        }
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal
        | BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::DebitNote
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Err(unsupported(
            format!("{label} has inventory lines"),
            "the stock effect of this kind of voucher is not imported yet (pending)",
        )),
    }
}

/// Whether a voucher kind posts its stock lines to a sales or purchase ledger (so each line
/// needs its accounting allocation).
fn needs_ledger(kind: BaseVoucherKind) -> bool {
    matches!(
        kind,
        BaseVoucherKind::Sales | BaseVoucherKind::Purchase | BaseVoucherKind::CreditNote
    )
}

/// Reads the stock side of `v`, a voucher of `kind`. `ledger_of` resolves a ledger name.
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the voucher's stock lines, in the order the export writes them"
)]
pub(crate) fn voucher_stock(
    label: &str,
    v: &TVoucher,
    kind: BaseVoucherKind,
    m: &Masters,
    ledger_of: &dyn Fn(&str) -> Result<LedgerId, MapError>,
    first_batch: u64,
) -> Result<VoucherStock, MapError> {
    let mut out = VoucherStock::default();
    let voucher_mode: Vec<(&TLedgerEntry, &RawNode)> = v
        .ledger_entries
        .iter()
        .flat_map(|e| {
            e.extra
                .iter()
                .filter(|n| n.name == "INVENTORYALLOCATIONS.LIST" && holds_something(n))
                .map(move |n| (e, n))
        })
        .collect();
    if v.inventory_entries.is_empty() && voucher_mode.is_empty() {
        return Ok(out);
    }
    let way = way_of(label, kind)?;
    let mut next_batch = first_batch;
    for entry in &v.inventory_entries {
        let allocations: Vec<&RawNode> = entry
            .extra
            .iter()
            .filter(|n| n.name == "ACCOUNTINGALLOCATIONS.LIST" && holds_something(n))
            .collect();
        let mut item_cost = Vec::new();
        let ledger = match allocations.as_slice() {
            [] if needs_ledger(kind) => {
                return Err(unsupported(
                    format!(
                        "{label}: stock item '{}' has no accounting allocation",
                        entry.stock_item
                    ),
                    "the sales or purchase ledger of the line is not guessed",
                ));
            }
            [] => None,
            [one] => {
                let alloc = ledger_entry_of(one).map_err(|e| read(label, &e))?;
                let id = ledger_of(&alloc.ledger_name)?;
                let item_amount =
                    entry
                        .amount
                        .map(Paise::checked_abs)
                        .transpose()
                        .map_err(|e| MapError::Money {
                            context: label.to_owned(),
                            source: e,
                        })?;
                if item_amount != Some(alloc.amount) {
                    return Err(unsupported(
                        format!(
                            "{label}: the accounting allocation of '{}' is not the line's amount",
                            entry.stock_item
                        ),
                        "additional costs on an item line are not imported (pending)",
                    ));
                }
                if !alloc.bill_allocations.is_empty() {
                    return Err(unsupported(
                        format!(
                            "{label}: bills on the accounting allocation of '{}'",
                            entry.stock_item
                        ),
                        "bills on a sales or purchase ledger are not imported",
                    ));
                }
                let cost = line_cost(label, &alloc, m)?;
                for node in alloc.extra.iter().filter(|n| !is_read_here(n)) {
                    out.dropped.push(format!(
                        "<{}> on the accounting allocation of '{}' is not imported",
                        node.name, entry.stock_item
                    ));
                }
                item_cost.clone_from(&cost);
                let line = LedgerLine {
                    rare: ledgerly_model::LineRare::new(),
                    ledger: id,
                    amount: ledgerly_core::SignedAmount {
                        amount: alloc.amount,
                        side: alloc.side,
                    },
                    bills: Vec::new().into(),
                    cost: cost.into(),
                };
                crate::same_ledger::add_line(&mut out.ledger_lines, line).map_err(|e| {
                    MapError::Money {
                        context: format!("{label}, the lines of '{}'", alloc.ledger_name),
                        source: e,
                    }
                })?;
                Some(id)
            }
            [..] => {
                return Err(unsupported(
                    format!(
                        "{label}: stock item '{}' is allocated to more than one ledger",
                        entry.stock_item
                    ),
                    "an item line split across ledgers is not imported (pending)",
                ));
            }
        };
        for node in entry
            .extra
            .iter()
            .filter(|n| n.name != "ACCOUNTINGALLOCATIONS.LIST")
        {
            out.dropped.push(format!(
                "<{}> on stock item '{}' is not imported",
                node.name, entry.stock_item
            ));
        }
        let mut line = inventory_line(label, entry, way, ledger, m, &mut out, &mut next_batch)?;
        // The item keeps its own cost centres: its ledger line may hold those of other items too.
        line.refs.cost = item_cost.into();
        line.refs.tracking = tracking(label, entry, kind, &mut out)?;
        out.inventory.push(line);
    }
    for (ledger_entry, node) in voucher_mode {
        let entry = inventory_entry_of(node).map_err(|e| read(label, &e))?;
        let ledger = ledger_of(&ledger_entry.ledger_name)?;
        for extra in &entry.extra {
            out.dropped.push(format!(
                "<{}> on stock item '{}' is not imported",
                extra.name, entry.stock_item
            ));
        }
        let mut line = inventory_line(
            label,
            &entry,
            way,
            Some(ledger),
            m,
            &mut out,
            &mut next_batch,
        )?;
        line.refs.tracking = tracking(label, &entry, kind, &mut out)?;
        out.inventory.push(line);
    }
    Ok(out)
}

/// What a field with nothing chosen says, after `&#4;`.
const NOT_APPLICABLE: &str = "Not Applicable";
/// The tag of a godown allocation's tracking number, as in the native voucher sample on
/// <https://help.tallysolutions.com/tally-prime-integration-using-json-1/> (read 2026-12-25).
const TRACKING_NUMBER: &str = "TRACKINGNUMBER";

/// The tracking number of an item line, which its godown allocations carry. It links an invoice to
/// the note that moved the goods, so that they move once
/// (<https://help.tallysolutions.com/delivery-note/>, read 2026-11-29): left out, the invoice would
/// move them again. A credit note's lines have none here, so its number is said and kept with the
/// voucher ([`crate::returned_once`]).
fn tracking(
    label: &str,
    entry: &TInventoryEntry,
    kind: BaseVoucherKind,
    out: &mut VoucherStock,
) -> Result<Option<String>, MapError> {
    let mut numbers = entry.batches.iter().map(|b| {
        let node = b.extra.iter().find(|n| n.name == TRACKING_NUMBER);
        node.map(|n| clean(&n.text))
            .filter(|t| !t.is_empty() && !same(t, NOT_APPLICABLE))
    });
    let first = numbers.next().flatten();
    if numbers.any(|n| n != first) {
        return Err(unsupported(
            format!(
                "{label}: stock item '{}' has allocations with different tracking numbers",
                entry.stock_item
            ),
            "a line has one tracking number here: split the line and export again",
        ));
    }
    match first {
        Some(number) if kind == BaseVoucherKind::CreditNote => {
            out.dropped.push(format!(
                "tracking number '{number}' of stock item '{}' is not set on its line: the credit \
                 note brings the goods back",
                entry.stock_item
            ));
            if !out.credit_tracking.contains(&number) {
                out.credit_tracking.push(number);
            }
            Ok(None)
        }
        found => Ok(found),
    }
}

/// One quantity from `BILLEDQTY` and `ACTUALQTY`: they must agree when both are written.
fn one_qty(
    label: &str,
    what: &str,
    billed: Option<&TQty>,
    actual: Option<&TQty>,
) -> Result<TQty, MapError> {
    match (billed, actual) {
        (Some(b), Some(a)) if b.qty.0 != a.qty.0 || !same(&b.unit, &a.unit) => Err(unsupported(
            format!(
                "{label}: {what} has billed quantity {} and actual quantity {}",
                b.qty.0, a.qty.0
            ),
            "a billed quantity that differs from the actual one is not imported (pending)",
        )),
        (Some(q), _) | (None, Some(q)) => Ok(q.clone()),
        (None, None) => Err(unsupported(
            format!("{label}: {what} has no quantity"),
            "the quantity is not guessed",
        )),
    }
}

fn magnitude(label: &str, what: &str, amount: Paise, way: Way) -> Result<Paise, MapError> {
    // Outward lines are written positive (credit), inward negative (debit), as the ledger lines.
    let wrong = match way {
        Way::Out => amount.is_negative(),
        Way::In => !amount.is_negative() && !amount.is_zero(),
    };
    if wrong {
        return Err(unsupported(
            format!("{label}: the amount of {what} is on the wrong side for this voucher"),
            "a stock line against the voucher's direction is not imported",
        ));
    }
    amount.checked_abs().map_err(|e| MapError::Money {
        context: label.to_owned(),
        source: e,
    })
}

fn inventory_line(
    label: &str,
    entry: &TInventoryEntry,
    way: Way,
    ledger: Option<LedgerId>,
    m: &Masters,
    out: &mut VoucherStock,
    next_batch: &mut u64,
) -> Result<InventoryLine, MapError> {
    let what = format!("stock item '{}'", entry.stock_item);
    let item = item_named(m, &entry.stock_item)
        .ok_or_else(|| unknown(label, "stock item", &entry.stock_item))?;
    let expected_flag = way == Way::In;
    if entry.is_deemed_positive.is_some_and(|f| f != expected_flag) {
        return Err(unsupported(
            format!("{label}: {what} has ISDEEMEDPOSITIVE against the voucher's direction"),
            "a stock line against the voucher's direction is not imported",
        ));
    }
    let qty = one_qty(
        label,
        &what,
        entry.billed_qty.as_ref(),
        entry.actual_qty.as_ref(),
    )?;
    if qty.qty.0.is_sign_negative() {
        return Err(unsupported(
            format!("{label}: {what} has a negative quantity"),
            "a negative quantity is not imported",
        ));
    }
    let unit = line_unit(label, &what, item, &qty.unit, m)?;
    let rate = entry.rate.as_ref().ok_or_else(|| {
        unsupported(
            format!("{label}: {what} has no rate"),
            "the rate is not guessed",
        )
    })?;
    let unit_symbol = m.units.get(&unit).map_or("", |u| u.symbol.as_str());
    if !rate.unit.trim().is_empty() && !same(&rate.unit, unit_symbol) {
        return Err(unsupported(
            format!(
                "{label}: the rate of {what} is per '{}', not per '{unit_symbol}'",
                rate.unit
            ),
            "a rate in another unit is not converted",
        ));
    }
    let amount = entry.amount.ok_or_else(|| {
        unsupported(
            format!("{label}: {what} has no amount"),
            "the amount is not guessed",
        )
    })?;
    let amount = magnitude(label, &what, amount, way)?;
    let godowns = allocations(
        label,
        &what,
        entry,
        item,
        way,
        (qty.qty, amount),
        m,
        out,
        next_batch,
    )?;
    Ok(InventoryLine {
        refs: ledgerly_model::LineRefs::default(),
        item: item.id,
        qty: Qty(qty.qty.0),
        unit,
        rate: Rate(rate.rate.0),
        discount_percent: None,
        amount,
        ledger,
        godowns,
    })
}

fn line_unit(
    label: &str,
    what: &str,
    item: &StockItem,
    written: &str,
    m: &Masters,
) -> Result<UnitId, MapError> {
    if written.trim().is_empty() {
        return Ok(item.unit);
    }
    let base = m.units.get(&item.unit);
    if base.is_some_and(|u| same(&u.symbol, written)) {
        return Ok(item.unit);
    }
    if let Some(alt) = item.alt_unit
        && m.units
            .get(&alt.unit)
            .is_some_and(|u| same(&u.symbol, written))
    {
        return Ok(alt.unit);
    }
    Err(unsupported(
        format!("{label}: {what} is in '{written}', which is not its unit"),
        "quantities in another unit are not converted",
    ))
}

#[allow(clippy::too_many_arguments, reason = "one call site per voucher path")]
fn allocations(
    label: &str,
    what: &str,
    entry: &TInventoryEntry,
    item: &StockItem,
    way: Way,
    (line_qty, line_amount): (Qty, Paise),
    m: &Masters,
    out: &mut VoucherStock,
    next_batch: &mut u64,
) -> Result<Vec<GodownAllocation>, MapError> {
    if entry.batches.is_empty() {
        return Ok(vec![GodownAllocation {
            godown: MAIN_LOCATION,
            batch: None,
            qty: line_qty,
            amount: line_amount,
        }]);
    }
    let single = entry.batches.len() == 1;
    let mut result = Vec::new();
    let mut qty_total = Decimal::ZERO;
    let mut amount_total = Paise::ZERO;
    for b in &entry.batches {
        let alloc = allocation(
            label,
            what,
            b,
            item,
            way,
            single,
            (line_qty, line_amount),
            m,
            out,
            next_batch,
        )?;
        qty_total += alloc.qty.0;
        amount_total = amount_total
            .checked_add(alloc.amount)
            .map_err(|e| MapError::Money {
                context: label.to_owned(),
                source: e,
            })?;
        result.push(alloc);
    }
    if qty_total != line_qty.0 || amount_total != line_amount {
        return Err(unsupported(
            format!("{label}: the godown allocations of {what} do not add up to the line"),
            "allocations must total the line's quantity and amount",
        ));
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments, reason = "one call site")]
fn allocation(
    label: &str,
    what: &str,
    b: &TBatchAllocation,
    item: &StockItem,
    way: Way,
    single: bool,
    (line_qty, line_amount): (Qty, Paise),
    m: &Masters,
    out: &mut VoucherStock,
    next_batch: &mut u64,
) -> Result<GodownAllocation, MapError> {
    let godown_name = b
        .godown
        .as_deref()
        .map_or_else(|| MAIN_LOCATION_NAME.to_owned(), clean);
    let godown =
        godown_named(m, &godown_name).ok_or_else(|| unknown(label, "godown", &godown_name))?;
    for node in &b.extra {
        let same_destination =
            node.name == "DESTINATIONGODOWNNAME" && same(&node.text, &godown_name);
        // `Not Applicable` is none; a tracking number is read by [`tracking`].
        let none = same(&clean(&node.text), NOT_APPLICABLE) || node.name == TRACKING_NUMBER;
        if !same_destination && !none {
            out.dropped.push(format!(
                "<{}> on the godown allocation of {what} is not imported",
                node.name
            ));
        }
    }
    let qty = match (b.billed_qty.as_ref(), b.actual_qty.as_ref()) {
        (None, None) if single => line_qty,
        (billed, actual) => Qty(one_qty(label, what, billed, actual)?.qty.0),
    };
    let amount = match b.amount {
        None if single => line_amount,
        None => {
            return Err(unsupported(
                format!("{label}: a godown allocation of {what} has no amount"),
                "the amount is not guessed",
            ));
        }
        Some(a) => magnitude(label, what, a, way)?,
    };
    let batch = match b.batch.as_deref().map(clean) {
        None => None,
        Some(name) if same(&name, PRIMARY_BATCH) => None,
        Some(name) => Some(batch_id(label, what, item, &name, way, m, out, next_batch)?),
    };
    Ok(GodownAllocation {
        godown,
        batch,
        qty,
        amount,
    })
}

#[allow(clippy::too_many_arguments, reason = "one call site")]
fn batch_id(
    label: &str,
    what: &str,
    item: &StockItem,
    name: &str,
    way: Way,
    m: &Masters,
    out: &mut VoucherStock,
    next_batch: &mut u64,
) -> Result<BatchId, MapError> {
    if let Some(id) = batch_named(m, item.id, name) {
        return Ok(id);
    }
    if let Some(b) = out
        .new_batches
        .iter()
        .find(|b| b.item == item.id && same(&b.name, name))
    {
        return Ok(b.id);
    }
    if way == Way::Out {
        return Err(unsupported(
            format!("{label}: {what} goes out of batch '{name}', which was never received"),
            "a batch is created by the stock coming in",
        ));
    }
    let id = BatchId(*next_batch);
    *next_batch = next_batch
        .checked_add(1)
        .ok_or(MapError::IdOverflow { what: "batches" })?;
    out.new_batches.push(Batch {
        id,
        item: item.id,
        name: name.to_owned(),
        mfg: None,
        expiry: None,
    });
    if !item.batches_enabled && !out.enable_batches.contains(&item.id) {
        out.enable_batches.push(item.id);
    }
    Ok(id)
}

/// Whether any voucher names a batch other than Primary Batch for the item called `name`.
pub(crate) fn vouchers_name_a_batch(vouchers: &[TVoucher], name: &str) -> bool {
    vouchers.iter().any(|v| {
        let direct = v.inventory_entries.iter();
        direct
            .filter(|e| same(&e.stock_item, name))
            .flat_map(|e| e.batches.iter())
            .any(|b| {
                b.batch
                    .as_deref()
                    .is_some_and(|n| !same(&clean(n), PRIMARY_BATCH))
            })
    })
}

/// What a duty ledger's type tags say, and what of them was not imported.
pub(crate) struct TaxRead {
    /// The ledger's tax details, when the tags name a head the books have.
    pub(crate) tax: Option<TaxDetails>,
    /// Notes naming each tag and value that was not imported.
    pub(crate) notes: Vec<String>,
    /// `SGST/UTGST` was read with no company State to settle it: `tax` holds State tax as a
    /// stand-in, and the caller settles it once the State is known (see
    /// [`crate::import::settle_state_heads`]).
    pub(crate) state_pending: bool,
}

/// The tags a ledger's type of tax is read from: `TaxType`, `GSTDutyHead` (Ledger storage names,
/// rows 96 and 97 of <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read
/// 2026-12-20) and `RateOfTaxCalculation` (the sample ledgers of
/// `om_tally_base/data/sample/tally_masters.xml` in github.com/odoomates/odooapps, read
/// 2026-12-20: 9 on a CGST ledger, 0 on a TDS ledger). Round s86 adds the two tags that say what
/// a TDS ledger is for, read only to name them in a note: `TDSRATENAME` (the nature of payment;
/// the `TdsRateName` column of the Ledger table at
/// <https://cdn.cdata.com/help/HTK/jp/tableau/pg_table-ledger.htm>, read 2026-12-20, and the
/// import sheet's "Nature of Payment/Goods" field, alias "TDS Rate Name", at
/// <https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/>, read
/// 2026-12-20) and `ISTDSAPPLICABLE` (the `IsTDSApplicable` column of the same table; the
/// "Is TDS Applicable" option of an expense ledger at
/// <https://help.tallysolutions.com/tally/create-tds-masters/>, read 2026-12-20). Both spellings
/// are **pending** an observed capture; no page read shows a value of either.
pub(crate) const TAX_FIELDS: [&str; 5] = [
    "TAXTYPE",
    "GSTDUTYHEAD",
    "RATEOFTAXCALCULATION",
    "TDSRATENAME",
    "ISTDSAPPLICABLE",
];

/// The head a `GSTDutyHead` value names.
enum HeadSaid {
    Head(TaxLedgerKind),
    /// `SGST/UTGST`: one ledger for both, told apart by the company's State.
    StateOrUt,
    Unknown,
}

/// The values read for `GSTDutyHead`, listed one by one. Spellings: the values captured from
/// TallyPrime 7.1 (`CGST`, `IGST`, `State Tax`, `SGST/UTGST`, `UT Tax`, `Cess`; section 8.3 of
/// `docs/tally/TALLY_PROTOCOL_REFERENCE_READS_AND_DATES.md` in github.com/ComplyEaze/bridge, read
/// 2026-12-20) and the older labels `Central Tax`, `Integrated Tax` and `State Tax` of the
/// listed older releases (`CommonENums.cs` in github.com/Accounting-Companion/TallyConnector,
/// read 2026-12-20). Nothing else is mapped.
fn head_said(value: &str) -> HeadSaid {
    match value {
        "CGST" | "Central Tax" => HeadSaid::Head(TaxLedgerKind::Cgst),
        "IGST" | "Integrated Tax" => HeadSaid::Head(TaxLedgerKind::Igst),
        "State Tax" => HeadSaid::Head(TaxLedgerKind::Sgst),
        "UT Tax" => HeadSaid::Head(TaxLedgerKind::Utgst),
        "Cess" => HeadSaid::Head(TaxLedgerKind::Cess),
        "SGST/UTGST" => HeadSaid::StateOrUt,
        _ => HeadSaid::Unknown,
    }
}

/// Reads a ledger's type of tax. `TaxType` `TDS` or `TCS` (the display strings of the type of
/// duty, `CommonENums.cs` in github.com/Accounting-Companion/TallyConnector, read 2026-12-20) sets
/// the ledger's type of duty; its nature and role are not imported, and a note says to set them.
/// A value this program does not know, a head whose `TaxType` is not `GST`, and a head beside a
/// `TDS` or `TCS` type leave the ledger plain with a note naming the value. `company_state` is the
/// company's own State, or `None` where the importer has none; it settles `SGST/UTGST` as
/// [`ledgerly_core::StateCode::is_utgst_territory`] does for the engine. The ledger's name is
/// never read.
pub(crate) fn ledger_tax(extra: &[RawElement], company_state: Option<StateCode>) -> TaxRead {
    let type_text = extra_text(extra, "TAXTYPE").map(clean);
    let head_text = extra_text(extra, "GSTDUTYHEAD").map(clean);
    let plain = |why: String| TaxRead {
        tax: None,
        notes: vec![why],
        state_pending: false,
    };
    match (type_text.as_deref(), head_text.as_deref()) {
        (None, None) => {
            let mut notes = expense_role_notes(extra);
            notes.extend(lone_rate_note(extra));
            TaxRead {
                tax: None,
                notes,
                state_pending: false,
            }
        }
        (Some(kind), Some(head)) if kind != "GST" => plain(format!(
            "its <TAXTYPE> is '{kind}' but its <GSTDUTYHEAD> is '{head}': they disagree, so \
             its type of tax is not imported: set it here"
        )),
        (Some("TDS"), None) => withholding_duty(extra, TaxLedgerKind::Tds, "TDS"),
        (Some("TCS"), None) => withholding_duty(extra, TaxLedgerKind::Tcs, "TCS"),
        (Some(kind), None) if kind != "GST" => plain(format!(
            "its <TAXTYPE> is '{kind}': the type of tax is not imported: set it here"
        )),
        (_, None) => plain(
            "its <TAXTYPE> is 'GST' but it has no <GSTDUTYHEAD>: the type of tax is not \
             imported: set it here"
                .to_owned(),
        ),
        (_, Some(head)) => head_to_tax(extra, head, company_state),
    }
}

/// A duty ledger of type `TDS` or `TCS`: the type is imported with no rate (a rate of tax
/// deducted or collected comes from the nature and the party, never from the ledger), and the
/// notes name what is not imported.
fn withholding_duty(extra: &[RawElement], kind: TaxLedgerKind, label: &str) -> TaxRead {
    let nature = if kind == TaxLedgerKind::Tds {
        extra_text(extra, "TDSRATENAME").map(clean)
    } else {
        None
    };
    let what = match nature {
        Some(nature) => format!("its nature of payment ('{nature}') and role are"),
        None => "its nature and role are".to_owned(),
    };
    let mut notes = vec![format!(
        "it is a {label} ledger; {what} not imported: set them here"
    )];
    if let Some(text) = extra_text(extra, "RATEOFTAXCALCULATION").map(clean)
        && !Decimal::from_str(&text).is_ok_and(|d| d.is_zero())
    {
        notes.push(format!(
            "its <RATEOFTAXCALCULATION> is '{text}': the rate of a {label} ledger comes from its \
             nature, so it is not imported"
        ));
    }
    TaxRead {
        tax: Some(TaxDetails {
            kind,
            rate_percent: None,
        }),
        notes,
        state_pending: false,
    }
}

/// A note for an expense ledger the file marks as one TDS applies to: its nature of payment and
/// role are not imported.
fn expense_role_notes(extra: &[RawElement]) -> Vec<String> {
    let applies = extra_text(extra, "ISTDSAPPLICABLE").map(clean).as_deref() == Some("Yes");
    if !applies {
        return Vec::new();
    }
    let nature = match extra_text(extra, "TDSRATENAME").map(clean) {
        Some(nature) => format!(" ('{nature}')"),
        None => String::new(),
    };
    vec![format!(
        "TDS applies to it; its nature of payment{nature} and role are not imported: set them here"
    )]
}

fn head_to_tax(extra: &[RawElement], head: &str, company_state: Option<StateCode>) -> TaxRead {
    let (kind, state_pending) = match head_said(head) {
        HeadSaid::Head(kind) => (kind, false),
        HeadSaid::StateOrUt => match company_state {
            Some(state) if state.is_utgst_territory() => (TaxLedgerKind::Utgst, false),
            Some(_) => (TaxLedgerKind::Sgst, false),
            None => (TaxLedgerKind::Sgst, true),
        },
        HeadSaid::Unknown => {
            return TaxRead {
                tax: None,
                notes: vec![format!(
                    "its <GSTDUTYHEAD> is '{head}': this program does not know that spelling, \
                     so the type of tax is not imported: set it here"
                )],
                state_pending: false,
            };
        }
    };
    let mut notes = Vec::new();
    let rate_percent = match extra_text(extra, "RATEOFTAXCALCULATION").map(clean) {
        None => None,
        Some(text) => match Decimal::from_str(&text) {
            Ok(d) if d.is_zero() => None,
            Ok(d) if d.is_sign_negative() => {
                notes.push(format!(
                    "its <RATEOFTAXCALCULATION> is '{text}': a negative rate is not imported"
                ));
                None
            }
            Ok(d) => Some(Rate(d)),
            Err(_) => {
                notes.push(format!(
                    "its <RATEOFTAXCALCULATION> is '{text}', which is not a number: no rate is \
                     imported"
                ));
                None
            }
        },
    };
    TaxRead {
        tax: Some(TaxDetails { kind, rate_percent }),
        notes,
        state_pending,
    }
}

/// A rate with no type of tax beside it is not imported; a zero or empty one says nothing.
fn lone_rate_note(extra: &[RawElement]) -> Vec<String> {
    let Some(text) = extra_text(extra, "RATEOFTAXCALCULATION").map(clean) else {
        return Vec::new();
    };
    if Decimal::from_str(&text).is_ok_and(|d| d.is_zero()) {
        return Vec::new();
    }
    vec![format!(
        "its <RATEOFTAXCALCULATION> is '{text}' but it has no type of tax: the rate is not \
         imported"
    )]
}
