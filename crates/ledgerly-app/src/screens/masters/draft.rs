//! Form drafts: the text a user typed for one master, and the check that turns it into a
//! [`MasterSnapshot`].
//!
//! A draft never touches the store. [`MasterDraft::build`] validates against the open books and
//! returns the full master the host should create or alter; fields the form has no control for
//! are copied from the master being altered, never reset. A new master carries
//! [`UNASSIGNED_ID`] until the store assigns the real id on commit.

use std::str::FromStr;

use ledgerly_core::{
    CostCategoryId, CostCentreId, Decimal, DrCr, FinancialYear, GodownId, GroupId, Gstin, Hsn,
    Outcome, Paise, Pan, Rate, RoundingRule, SignedAmount, StateCode, StockGroupId, StockItemId,
    Uin, UnitId, VoucherTypeId, round_rupees_to_paise,
};
use ledgerly_model::{
    Address, BankDetails, BillWiseConfig, Books, ClosingValue, CostCategory, CostCentre, Features,
    Godown, GodownPlace, Group, GstClassification, Ledger, MasterSnapshot, Nature,
    NatureOfTransaction, NumberingMethod, PartyDetails, RegistrationType, Renumbering,
    ReservedLedger, RestartPeriod, StandardCost, StockGroup, StockItem, TaxDetails, TaxLedgerKind,
    Taxability, Unit, UnitKind, ValuationMethod, VoucherType,
};

use super::check::{check_unique, clean_labels, clean_name, creates_cycle, invalid, join_aliases};
use super::item_gst::{self, ItemGstRow};
use super::{MasterError, MasterKind};

/// The id a new master carries until the store assigns one on commit.
pub const UNASSIGNED_ID: u64 = 0;

/// Most decimals a unit may allow. Our own limit; no source gives one.
const UNIT_MAX_DECIMALS: u8 = 6;

// ---------------------------------------------------------------------------------------------
// Drafts
// ---------------------------------------------------------------------------------------------

/// A group form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupDraft {
    /// Name.
    pub name: String,
    /// Aliases, separated by commas or lines.
    pub aliases: String,
    /// Parent group; `None` makes a primary group.
    pub parent: Option<GroupId>,
    /// Nature, asked only for a primary group (spec 5: nature only on primaries).
    pub nature: Option<Nature>,
    /// Whether a primary group's ledgers count in gross profit. A sub-group inherits it.
    pub affects_gross_profit: bool,
}

/// Party details of a ledger form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyDraft {
    /// Registration type.
    pub registration: RegistrationType,
    /// GSTIN text.
    pub gstin: String,
    /// UIN text of a UIN holder (round s74); shown, and read, only when the registration is
    /// [`RegistrationType::Uin`].
    pub uin: String,
    /// PAN text.
    pub pan: String,
    /// State; taken from the GSTIN when left empty.
    pub state: Option<StateCode>,
    /// Address lines, one per line.
    pub address_lines: String,
    /// PIN code.
    pub pincode: String,
    /// Country.
    pub country: String,
    /// The party's default price level, blank for none (round s25; the sales with price list
    /// page: "The Price Level appears automatically as defined in the party ledger").
    pub price_level: String,
    /// The GSTIN the party collects tax at source under as an e-commerce operator (round s99);
    /// blank when the party is not one. Saving it marks the ledger as an operator, and clearing it
    /// takes the mark off.
    pub ecommerce_gstin: String,
    /// The dated changes of the registration above (round s110).
    pub changes: Vec<super::party_changes::PartyChangeRow>,
}

impl Default for PartyDraft {
    fn default() -> Self {
        PartyDraft {
            registration: RegistrationType::Regular,
            gstin: String::new(),
            uin: String::new(),
            pan: String::new(),
            state: None,
            address_lines: String::new(),
            pincode: String::new(),
            country: "India".to_owned(),
            price_level: String::new(),
            ecommerce_gstin: String::new(),
            changes: Vec::new(),
        }
    }
}

/// Bank details of a ledger form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BankDraft {
    /// Account number.
    pub account_number: String,
    /// IFSC.
    pub ifsc: String,
    /// Bank name.
    pub bank_name: String,
    /// Branch.
    pub branch: String,
}

/// Tax details (a duty or tax ledger) of a ledger form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxDraft {
    /// Which tax.
    pub kind: TaxLedgerKind,
    /// Rate in percent; empty when the ledger has none.
    pub rate_percent: String,
}

/// GST classification of a ledger form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstDraft {
    /// HSN or SAC; empty for none.
    pub hsn: String,
    /// Taxability.
    pub taxability: Taxability,
    /// Rate in percent; empty when none. Only a taxable ledger may carry one.
    pub rate_percent: String,
    /// The nature of transaction of a sales ledger for exports and SEZ supplies; `None` when not
    /// set.
    pub nature: Option<NatureOfTransaction>,
    /// "Applicable for Reverse Charge": a purchase through the ledger is marked reverse charge.
    pub reverse_charge: bool,
    /// "Is ineligible for input credit?": `None` leaves it to the groups and the company.
    pub ineligible_itc: Option<bool>,
}

/// A ledger form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerDraft {
    /// Name.
    pub name: String,
    /// Aliases, separated by commas or lines.
    pub aliases: String,
    /// Group.
    pub group: Option<GroupId>,
    /// Opening balance in rupees, for example `12,34,567.00`; empty is zero.
    pub opening: String,
    /// Side of the opening balance.
    pub opening_side: DrCr,
    /// Bill-wise tracking.
    pub bill_wise: bool,
    /// Default credit days, digits; only for a bill-wise ledger.
    pub credit_days: String,
    /// Cost centres apply.
    pub cost_centres: bool,
    /// Party details, when the ledger is a party.
    pub party: Option<PartyDraft>,
    /// Bank details.
    pub bank: Option<BankDraft>,
    /// Tax details.
    pub tax: Option<TaxDraft>,
    /// GST classification.
    pub gst: Option<GstDraft>,
    /// The "Is ineligible for input credit?" setting the ledger stores. The GST section shows
    /// and changes it; while the section is off it is kept as it is, and turning the section on
    /// starts it from here, so a stored value is never lost by opening the section.
    pub itc_kept: Option<bool>,
    /// The closing stock entered by hand on a ledger under Stock-in-Hand (round s100), in the
    /// order shown. A row with both cells blank is left out when saved.
    pub closing: Vec<ClosingRow>,
    /// The credit limit and the MSME details of a party (round s111), saved with the ledger.
    pub terms: super::party_terms::TermsDraft,
}

/// One closing stock row as typed: the date and the value of the stock at its end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClosingRow {
    /// The date, as typed, with its year (day-month-year).
    pub date: String,
    /// The value in rupees, for example `12,34,567.00`.
    pub value: String,
}

impl Default for LedgerDraft {
    fn default() -> Self {
        LedgerDraft {
            name: String::new(),
            aliases: String::new(),
            group: None,
            opening: String::new(),
            opening_side: DrCr::Dr,
            bill_wise: false,
            credit_days: String::new(),
            cost_centres: false,
            party: None,
            bank: None,
            tax: None,
            gst: None,
            itc_kept: None,
            closing: Vec::new(),
            terms: super::party_terms::TermsDraft::default(),
        }
    }
}

/// A simple unit form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDraft {
    /// Symbol, for example `Nos`.
    pub symbol: String,
    /// Formal name.
    pub formal_name: String,
    /// Decimal places, digits.
    pub decimals: String,
    /// GST unit quantity code: three capital letters, or empty.
    pub uqc: String,
}

impl Default for UnitDraft {
    fn default() -> Self {
        UnitDraft {
            symbol: String::new(),
            formal_name: String::new(),
            decimals: "0".to_owned(),
            uqc: String::new(),
        }
    }
}

/// A voucher type's form (round s35 alteration, round s36 creation and numbering).
///
/// Creation is a Name and "Select type of voucher": "the new voucher type will inherit all the
/// properties of the selected voucher type" (help.tallysolutions.com/voucher-types-tally/, read
/// 2026-12-06), so [`VoucherTypeDraft::inherit`] copies the chosen type into the form. The
/// numbering fields follow help.tallysolutions.com/use-voucher-numbering-methods/ (read
/// 2026-12-06). Name and type of voucher are fixed once a type exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoucherTypeDraft {
    /// The type the form starts from: the stored type when altering, the selected type of
    /// voucher when creating (`None` until one is selected).
    pub stored: Option<VoucherType>,
    /// Name (typed when creating, shown when altering).
    pub name: String,
    /// Abbreviation.
    pub abbreviation: String,
    /// Method of voucher numbering.
    pub method: NumberingMethod,
    /// Prefix of automatic numbers.
    pub prefix: String,
    /// Suffix of automatic numbers.
    pub suffix: String,
    /// Width of the numerical part, as typed.
    pub width: String,
    /// When the automatic counter restarts.
    pub restart: RestartPeriod,
    /// "Starting Number", as typed (round s37).
    pub start: String,
    /// "Prefill with zero" (round s37).
    pub prefill_zero: bool,
    /// "Print voucher after saving": the print preview opens once a voucher of the type is saved
    /// (help.tallysolutions.com/voucher-types-tally/, read 2026-12-06).
    pub print_after_save: bool,
    /// "Renumber Vouchers" or "Retain Original Voucher No." when a voucher of the type is deleted
    /// (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06; round s37).
    pub renumber: Renumbering,
}

impl VoucherTypeDraft {
    /// A form showing `t`: the stored type when altering, the selected type when creating.
    #[must_use]
    pub fn of(t: &VoucherType) -> Self {
        Self {
            stored: Some(t.clone()),
            name: t.name.clone(),
            abbreviation: t.abbreviation.clone(),
            method: t.numbering.method,
            prefix: t.numbering.prefix.clone(),
            suffix: t.numbering.suffix.clone(),
            width: t.numbering.width.to_string(),
            restart: t.numbering.restart,
            start: t.numbering.start.to_string(),
            prefill_zero: t.numbering.prefill_zero,
            print_after_save: t.print_after_save,
            renumber: t.renumber,
        }
    }

    /// An empty creation form: no name, no type of voucher selected yet.
    #[must_use]
    pub fn blank() -> Self {
        Self {
            stored: None,
            name: String::new(),
            abbreviation: String::new(),
            method: NumberingMethod::Automatic,
            prefix: String::new(),
            suffix: String::new(),
            width: String::new(),
            restart: RestartPeriod::Never,
            start: "1".to_owned(),
            prefill_zero: true,
            print_after_save: false,
            // Renumber Vouchers is the default when you "create ... a voucher type".
            renumber: Renumbering::Renumber,
        }
    }

    /// Selects the type of voucher a new type is made from: its properties fill the form, the
    /// typed name stays.
    pub fn inherit(&mut self, parent: &VoucherType) {
        let name = std::mem::take(&mut self.name);
        *self = Self {
            name,
            ..Self::of(parent)
        };
    }

    /// Whether the Renumber / Retain choice is shown: for automatic numbering (the page gives it
    /// under the Automatic method), and not for a type whose vouchers are never deleted (the
    /// sales-side and `prevent_renumbering` types are cancelled instead).
    #[must_use]
    pub fn shows_renumbering(&self) -> bool {
        // Renumber and Retain are given under the Automatic method only (round s38).
        self.method == NumberingMethod::Automatic
            && !self
                .stored
                .as_ref()
                .is_some_and(|t| t.numbering.prevent_renumbering)
    }

    /// Whether the additional numbering rows (prefix, suffix, width, restart) apply.
    #[must_use]
    pub fn shows_numbering_details(&self) -> bool {
        match self.method {
            // "not available for Manual or None" (use-voucher-numbering-methods, round s38).
            NumberingMethod::Automatic
            | NumberingMethod::AutomaticManualOverride
            | NumberingMethod::MultiUserAuto => true,
            NumberingMethod::Manual | NumberingMethod::None => false,
        }
    }
}

/// A stock group or cost category form: a name and an optional parent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TreeDraft {
    /// Name.
    pub name: String,
    /// Parent id (a `StockGroupId` as its raw number).
    pub parent: Option<u64>,
}

/// A godown form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GodownDraft {
    /// Name.
    pub name: String,
    /// Parent id (a `GodownId` as its raw number).
    pub parent: Option<u64>,
    /// Which GSTIN of the company its stock is under; `None` when not said.
    pub gst_place: Option<GodownPlace>,
}

/// A cost centre form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CostCentreDraft {
    /// Name.
    pub name: String,
    /// Category.
    pub category: Option<CostCategoryId>,
    /// Parent centre.
    pub parent: Option<CostCentreId>,
}

/// A stock item form.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one switch per setting of the stock item master"
)]
pub struct StockItemDraft {
    /// Name.
    pub name: String,
    /// Aliases, separated by commas or lines.
    pub aliases: String,
    /// Stock group.
    pub group: Option<StockGroupId>,
    /// Unit.
    pub unit: Option<UnitId>,
    /// Valuation method.
    pub valuation: ValuationMethod,
    /// HSN or SAC; empty for none.
    pub hsn: String,
    /// Batch tracking.
    pub batches: bool,
    /// "Track date of manufacturing" (batches only, round s25).
    pub mfg_date: bool,
    /// "Use expiry dates" (batches only, round s25).
    pub expiry_dates: bool,
    /// "Applicable for Reverse Charge": a purchase of the item is marked reverse charge.
    pub reverse_charge: bool,
    /// "Is ineligible for input credit?": `None` leaves it to the stock group and the company.
    pub ineligible_itc: Option<bool>,
    /// The dated GST entries (rate and taxability), in the order shown.
    pub gst: Vec<ItemGstRow>,
    /// "Correct a past entry": the entries the item was saved with can be edited too.
    pub gst_correcting: bool,
    /// The Standard Selling Price rows (round s25), in the order shown.
    pub standard_prices: Vec<StandardPriceRow>,
    /// The Standard Cost rows (round s25), in the order shown; the same two cells as the selling
    /// price rows (the set up standard selling price page's Standard Rates screen has both).
    pub standard_costs: Vec<StandardPriceRow>,
}

/// One Standard Selling Price row as typed: "Applicable From" and "Rate per" the item's unit (the
/// set up standard selling price page, <https://help.tallysolutions.com/set-up-standard-selling-price/>,
/// read 2026-11-29). A row with both blank is left out when saved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StandardPriceRow {
    /// Applicable From, as typed (day-month or day-month-year).
    pub from: String,
    /// Rate per the item's base unit, as typed.
    pub rate: String,
}

impl Default for StockItemDraft {
    fn default() -> Self {
        StockItemDraft {
            name: String::new(),
            aliases: String::new(),
            group: None,
            unit: None,
            valuation: ValuationMethod::AverageCost,
            hsn: String::new(),
            batches: false,
            mfg_date: false,
            expiry_dates: false,
            reverse_charge: false,
            ineligible_itc: None,
            gst: Vec::new(),
            gst_correcting: false,
            standard_prices: Vec::new(),
            standard_costs: Vec::new(),
        }
    }
}

/// One form, of any master kind this screen edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MasterDraft {
    /// A group.
    Group(GroupDraft),
    /// A ledger.
    Ledger(Box<LedgerDraft>),
    /// A simple unit.
    Unit(UnitDraft),
    /// A stock group.
    StockGroup(TreeDraft),
    /// A stock item.
    StockItem(StockItemDraft),
    /// A godown.
    Godown(GodownDraft),
    /// A cost category (the parent is unused).
    CostCategory(TreeDraft),
    /// A cost centre.
    CostCentre(CostCentreDraft),
    /// A voucher type, altered only.
    VoucherType(VoucherTypeDraft),
}

fn unsupported(what: &str, reason: &str) -> MasterError {
    MasterError::Unsupported {
        what: what.to_owned(),
        reason: reason.to_owned(),
    }
}

/// Fails when `kind` needs a feature the company has switched off (spec 5: feature flags).
///
/// # Errors
/// [`MasterError::FeatureOff`] naming the feature.
pub fn creation_allowed(kind: MasterKind, features: &Features) -> Result<(), MasterError> {
    let (on, feature) = match kind {
        MasterKind::Group | MasterKind::Ledger | MasterKind::VoucherType | MasterKind::Batch => {
            (true, "")
        }
        MasterKind::Unit | MasterKind::StockGroup | MasterKind::StockItem => {
            (features.inventory, "Inventory")
        }
        MasterKind::Godown => (features.godowns, "Godowns"),
        MasterKind::CostCategory | MasterKind::CostCentre => {
            (features.cost_centres, "Cost centres")
        }
    };
    if on {
        Ok(())
    } else {
        Err(MasterError::FeatureOff { feature })
    }
}

impl MasterDraft {
    /// Gives the form the name the user typed in the field the master is made for; a unit is
    /// picked by its symbol, so there it is the symbol (round s110).
    pub(crate) fn set_name(&mut self, name: String) {
        match self {
            MasterDraft::Group(d) => d.name = name,
            MasterDraft::Ledger(d) => d.name = name,
            MasterDraft::Unit(d) => d.symbol = name,
            MasterDraft::StockItem(d) => d.name = name,
            MasterDraft::StockGroup(d) | MasterDraft::CostCategory(d) => d.name = name,
            MasterDraft::Godown(d) => d.name = name,
            MasterDraft::CostCentre(d) => d.name = name,
            MasterDraft::VoucherType(d) => d.name = name,
        }
    }

    /// An empty form for a new master.
    #[must_use]
    pub fn blank(kind: MasterKind) -> Outcome<MasterDraft> {
        match kind {
            MasterKind::Group => Outcome::Value(MasterDraft::Group(GroupDraft::default())),
            MasterKind::Ledger => Outcome::Value(MasterDraft::Ledger(Box::default())),
            MasterKind::Unit => Outcome::Value(MasterDraft::Unit(UnitDraft::default())),
            MasterKind::StockGroup => Outcome::Value(MasterDraft::StockGroup(TreeDraft::default())),
            MasterKind::StockItem => {
                Outcome::Value(MasterDraft::StockItem(StockItemDraft::default()))
            }
            MasterKind::Godown => Outcome::Value(MasterDraft::Godown(GodownDraft::default())),
            MasterKind::CostCategory => {
                Outcome::Value(MasterDraft::CostCategory(TreeDraft::default()))
            }
            MasterKind::CostCentre => {
                Outcome::Value(MasterDraft::CostCentre(CostCentreDraft::default()))
            }
            MasterKind::VoucherType => {
                Outcome::Value(MasterDraft::VoucherType(VoucherTypeDraft::blank()))
            }
            MasterKind::Batch => Outcome::unsupported(
                "batch form",
                "batches are created from stock entry, not from this screen",
            ),
        }
    }

    /// A form filled with an existing master, for altering it.
    #[must_use]
    pub fn from_existing(master: &MasterSnapshot) -> Outcome<MasterDraft> {
        match master {
            MasterSnapshot::Group(g) => Outcome::Value(MasterDraft::Group(GroupDraft {
                name: g.name.clone(),
                aliases: join_aliases(&g.aliases),
                parent: g.parent,
                nature: g.nature,
                affects_gross_profit: g.affects_gross_profit,
            })),
            MasterSnapshot::Ledger(l) => {
                Outcome::Value(MasterDraft::Ledger(Box::new(ledger_draft(l))))
            }
            MasterSnapshot::Unit(u) => unit_draft(u),
            MasterSnapshot::StockGroup(g) => Outcome::Value(MasterDraft::StockGroup(TreeDraft {
                name: g.name.clone(),
                parent: g.parent.map(|p| p.0),
            })),
            MasterSnapshot::StockItem(i) => {
                Outcome::Value(MasterDraft::StockItem(stock_item_draft(i)))
            }
            MasterSnapshot::Godown(g) => Outcome::Value(MasterDraft::Godown(GodownDraft {
                name: g.name.clone(),
                parent: g.parent.map(|p| p.0),
                gst_place: g.gst_place.clone(),
            })),
            MasterSnapshot::CostCategory(c) => {
                Outcome::Value(MasterDraft::CostCategory(TreeDraft {
                    name: c.name.clone(),
                    parent: None,
                }))
            }
            MasterSnapshot::CostCentre(c) => {
                Outcome::Value(MasterDraft::CostCentre(CostCentreDraft {
                    name: c.name.clone(),
                    category: Some(c.category),
                    parent: c.parent,
                }))
            }
            MasterSnapshot::VoucherType(t) => {
                Outcome::Value(MasterDraft::VoucherType(VoucherTypeDraft::of(t)))
            }
            MasterSnapshot::Batch(_) => MasterDraft::blank(MasterKind::Batch),
            MasterSnapshot::Currency(_)
            | MasterSnapshot::LedgerCurrency(_)
            | MasterSnapshot::OpeningBills(_) => Outcome::unsupported(
                "currency form",
                "currencies are altered on the currency screen",
            ),
            MasterSnapshot::VoucherClasses(_) => Outcome::unsupported(
                "voucher class form",
                "voucher classes are made on the currencies screen (Alt+V)",
            ),
            MasterSnapshot::CreditTerms(_) => {
                Outcome::unsupported("credit limit form", super::command::CREDIT_ON_THEIR_OWN)
            }
        }
    }

    /// Which kind of master this form edits.
    #[must_use]
    pub fn kind(&self) -> MasterKind {
        match self {
            MasterDraft::Group(_) => MasterKind::Group,
            MasterDraft::Ledger(_) => MasterKind::Ledger,
            MasterDraft::Unit(_) => MasterKind::Unit,
            MasterDraft::StockGroup(_) => MasterKind::StockGroup,
            MasterDraft::StockItem(_) => MasterKind::StockItem,
            MasterDraft::Godown(_) => MasterKind::Godown,
            MasterDraft::CostCategory(_) => MasterKind::CostCategory,
            MasterDraft::CostCentre(_) => MasterKind::CostCentre,
            MasterDraft::VoucherType(_) => MasterKind::VoucherType,
        }
    }

    /// Validates the form against `books` and returns the master to create (`editing` is
    /// `None`) or the altered master (`editing` is its id).
    ///
    /// # Errors
    /// A [`MasterError`] naming the first field that is wrong, or what the company has switched
    /// off, or [`MasterError::Unsupported`] for a combination with no verified behaviour.
    pub fn build(
        &self,
        books: &Books,
        editing: Option<u64>,
    ) -> Result<MasterSnapshot, MasterError> {
        if editing.is_none() {
            creation_allowed(self.kind(), &books.company.features)?;
        }
        match self {
            MasterDraft::Group(d) => build_group(d, books, editing.map(GroupId)),
            MasterDraft::Ledger(d) => build_ledger(d, books, editing),
            MasterDraft::Unit(d) => build_unit(d, books, editing.map(UnitId)),
            MasterDraft::StockGroup(d) => build_stock_group(d, books, editing.map(StockGroupId)),
            MasterDraft::StockItem(d) => build_stock_item(d, books, editing.map(StockItemId)),
            MasterDraft::Godown(d) => build_godown(d, books, editing.map(GodownId)),
            MasterDraft::CostCategory(d) => {
                build_cost_category(d, books, editing.map(CostCategoryId))
            }
            MasterDraft::CostCentre(d) => build_cost_centre(d, books, editing.map(CostCentreId)),
            MasterDraft::VoucherType(d) => build_voucher_type(d, books, editing.map(VoucherTypeId)),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Parsing helpers
// ---------------------------------------------------------------------------------------------

/// `true` when `int_part` is plain digits or Indian grouping (`12,34,567`): a first group of
/// one or two digits, then groups of two, then a last group of three.
fn indian_grouping_ok(int_part: &str) -> bool {
    let parts: Vec<&str> = int_part.split(',').collect();
    let Some((first, tail)) = parts.split_first() else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if tail.is_empty() {
        return digits(first);
    }
    let Some((last, middle)) = tail.split_last() else {
        return false;
    };
    digits(first)
        && (1..=2).contains(&first.len())
        && middle.iter().all(|m| digits(m) && m.len() == 2)
        && digits(last)
        && last.len() == 3
}

/// Parses an amount of rupees such as `1234.50` or `12,34,567.00` into paise.
///
/// No rounding happens: more than two decimals is an error, and commas must follow Indian
/// grouping so `1,00` is never read as a hundred.
///
/// # Errors
/// [`MasterError::Invalid`] naming `field`, or [`MasterError::Money`] on overflow.
pub fn parse_rupees(field: &str, text: &str) -> Result<Paise, MasterError> {
    let text = text.trim();
    let (int_part, frac_part) = match text.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (text, None),
    };
    let frac_ok = frac_part
        .is_none_or(|f| f.len() <= 2 && !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()));
    if !indian_grouping_ok(int_part) || !frac_ok {
        return Err(invalid(
            field,
            "type rupees with at most two decimals, for example 12,34,567.00 (use the Dr/Cr \
             selector instead of a minus sign)",
        ));
    }
    let cleaned: String = text.chars().filter(|c| *c != ',').collect();
    let value = Decimal::from_str(&cleaned).map_err(|_| invalid(field, "not a number"))?;
    Ok(round_rupees_to_paise(value, RoundingRule::HalfUpToPaise)?)
}

/// Parses a percentage `0..=100`; empty is `None`.
pub(super) fn parse_percent(field: &str, text: &str) -> Result<Option<Rate>, MasterError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let plain = text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let value = Decimal::from_str(text).ok().filter(|_| plain);
    match value {
        Some(v) if (Decimal::ZERO..=Decimal::ONE_HUNDRED).contains(&v) => Ok(Some(Rate(v))),
        Some(_) | None => Err(invalid(field, "type a percentage from 0 to 100")),
    }
}

fn parse_digits_u32(field: &str, text: &str) -> Result<Option<u32>, MasterError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(field, "type a whole number"));
    }
    text.parse::<u32>()
        .map(Some)
        .map_err(|_| invalid(field, "the number is too large"))
}

fn parse_hsn(text: &str) -> Result<Option<Hsn>, MasterError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    Hsn::parse(text)
        .map(Some)
        .map_err(|e| invalid("HSN/SAC", e.to_string()))
}

fn original<T>(
    found: Option<&T>,
    editing: bool,
    kind: MasterKind,
) -> Result<Option<&T>, MasterError> {
    match (found, editing) {
        (Some(o), _) => Ok(Some(o)),
        (None, false) => Ok(None),
        (None, true) => Err(MasterError::NotFound { kind: kind.label() }),
    }
}

// ---------------------------------------------------------------------------------------------
// Group
// ---------------------------------------------------------------------------------------------

fn build_group(
    d: &GroupDraft,
    books: &Books,
    editing: Option<GroupId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    let orig = original(
        editing.and_then(|id| masters.groups.get(&id)),
        editing.is_some(),
        MasterKind::Group,
    )?;
    let labels = clean_labels(&d.name, &d.aliases)?;
    check_unique(masters, MasterKind::Group, editing.map(|g| g.0), &labels)?;
    let parent = match d.parent {
        Some(p) => Some(
            masters
                .groups
                .get(&p)
                .ok_or_else(|| invalid("Under", "the parent group does not exist"))?,
        ),
        None => None,
    };
    if let (Some(id), Some(p)) = (editing, d.parent) {
        let parent_of = |g: u64| {
            masters
                .groups
                .get(&GroupId(g))
                .and_then(|x| x.parent)
                .map(|x| x.0)
        };
        if creates_cycle(id.0, p.0, parent_of, masters.groups.len()) {
            return Err(invalid(
                "Under",
                "a group cannot sit under itself or one of its own sub-groups",
            ));
        }
    }
    let (nature, affects) = group_class(d, parent, orig)?;
    let mut names = labels.into_iter();
    let name = names.next().unwrap_or_default();
    Ok(MasterSnapshot::Group(Group {
        // The group form does not show the setting; an alteration keeps what is stored.
        ineligible_itc: orig.and_then(|o| o.ineligible_itc),
        id: editing.unwrap_or(GroupId(UNASSIGNED_ID)),
        name,
        aliases: names.collect(),
        parent: d.parent,
        reserved: orig.and_then(|o| o.reserved),
        nature,
        affects_gross_profit: affects,
        tally: orig.and_then(|o| o.tally.clone()),
    }))
}

/// The nature and gross-profit flag a group form results in.
fn group_class(
    d: &GroupDraft,
    parent: Option<&Group>,
    orig: Option<&Group>,
) -> Result<(Option<Nature>, bool), MasterError> {
    if let Some(o) = orig.filter(|o| o.reserved.is_some()) {
        let moved = d.parent != o.parent
            || (o.parent.is_none()
                && (d.nature != o.nature || d.affects_gross_profit != o.affects_gross_profit));
        if moved {
            return Err(MasterError::Reserved {
                name: o.name.clone(),
                what: "moved or reclassified (only its name and aliases can change)".to_owned(),
            });
        }
        return Ok((o.nature, o.affects_gross_profit));
    }
    match parent {
        // Spec 5: nature only on primaries, inherited by sub-groups.
        Some(p) => Ok((None, p.affects_gross_profit)),
        None => match d.nature {
            Some(n) => Ok((Some(n), d.affects_gross_profit)),
            None => Err(invalid("Nature", "a primary group needs a nature")),
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Ledger
// ---------------------------------------------------------------------------------------------

fn plain_rupees(amount: Paise) -> String {
    let abs = amount.get().unsigned_abs();
    format!("{}.{:02}", abs / 100, abs % 100)
}

/// The item form filled with an existing item.
fn stock_item_draft(i: &StockItem) -> StockItemDraft {
    StockItemDraft {
        name: i.name.clone(),
        aliases: join_aliases(&i.aliases),
        group: i.group,
        unit: Some(i.unit),
        valuation: i.valuation,
        hsn: i.hsn.as_ref().map_or_default(|h| h.as_str().to_owned()),
        batches: i.batches_enabled,
        mfg_date: i.track_mfg_date,
        expiry_dates: i.use_expiry_dates,
        reverse_charge: i.reverse_charge,
        ineligible_itc: i.ineligible_itc,
        gst: item_gst::rows_of(i),
        gst_correcting: false,
        // Shown exactly as stored, so an unchanged row saves the same rate.
        standard_prices: rate_rows(&i.standard_prices),
        standard_costs: rate_rows(&i.standard_costs),
    }
}

/// The form of an existing unit; a compound unit has none.
fn unit_draft(u: &ledgerly_model::Unit) -> Outcome<MasterDraft> {
    match u.kind {
        UnitKind::Simple => Outcome::Value(MasterDraft::Unit(UnitDraft {
            symbol: u.symbol.clone(),
            formal_name: u.formal_name.clone(),
            decimals: u.decimals.to_string(),
            uqc: u.uqc.clone().unwrap_or_default(),
        })),
        UnitKind::Compound { .. } => Outcome::unsupported(
            "compound unit form",
            "compound units (a box of twelve) are listed but not edited here yet",
        ),
    }
}

fn ledger_draft(l: &Ledger) -> LedgerDraft {
    LedgerDraft {
        name: l.name.clone(),
        aliases: join_aliases(&l.aliases),
        group: l.group,
        opening: if l.opening.amount.is_zero() {
            String::new()
        } else {
            plain_rupees(l.opening.amount)
        },
        opening_side: l.opening.side,
        bill_wise: l.bill_wise.is_some(),
        credit_days: l
            .bill_wise
            .and_then(|b| b.default_credit_days)
            .map_or_default(|d| d.to_string()),
        cost_centres: l.cost_centres_applicable,
        party: l.party.as_ref().map(|p| PartyDraft {
            registration: p.registration,
            gstin: p.gstin.as_ref().map_or_default(|g| g.as_str().to_owned()),
            uin: p.uin.as_ref().map_or_default(|u| u.as_str().to_owned()),
            pan: p.pan.as_ref().map_or_default(|g| g.as_str().to_owned()),
            state: p.state,
            address_lines: p.address.lines.join("\n"),
            pincode: p.address.pincode.clone().unwrap_or_default(),
            country: p.address.country.clone(),
            price_level: p.price_level.clone().unwrap_or_default(),
            ecommerce_gstin: p
                .ecommerce_operator
                .as_ref()
                .map_or_default(|g| g.as_str().to_owned()),
            changes: super::party_changes::rows_of(p),
        }),
        bank: l.bank.as_ref().map(|b| BankDraft {
            account_number: b.account_number.clone(),
            ifsc: b.ifsc.clone(),
            bank_name: b.bank_name.clone(),
            branch: b.branch.clone(),
        }),
        tax: l.tax.map(|t| TaxDraft {
            kind: t.kind,
            rate_percent: t.rate_percent.map_or_default(|r| r.0.to_string()),
        }),
        gst: l.gst.as_ref().map(|g| GstDraft {
            hsn: g.hsn.as_ref().map_or_default(|h| h.as_str().to_owned()),
            taxability: g.taxability,
            rate_percent: g.rate_percent.map_or_default(|r| r.0.to_string()),
            nature: g.nature,
            reverse_charge: g.reverse_charge,
            ineligible_itc: l.ineligible_itc,
        }),
        itc_kept: l.ineligible_itc,
        closing: l
            .closing_values
            .iter()
            .map(|v| ClosingRow {
                date: crate::screens::voucher_entry::format_entry_date(v.date),
                value: plain_rupees(v.amount),
            })
            .collect(),
        // Read from the company file once the form is open.
        terms: super::party_terms::TermsDraft::default(),
    }
}

/// The opening balance. A zero balance is always stored as Dr so two zero openings compare equal.
fn build_opening(d: &LedgerDraft) -> Result<SignedAmount, MasterError> {
    let text = d.opening.trim();
    let amount = if text.is_empty() {
        Paise::ZERO
    } else {
        parse_rupees("Opening balance", text)?
    };
    Ok(if amount.is_zero() {
        SignedAmount::dr(Paise::ZERO)
    } else if d.opening_side == DrCr::Dr {
        SignedAmount::dr(amount)
    } else {
        SignedAmount::cr(amount)
    })
}

fn build_ledger(
    d: &LedgerDraft,
    books: &Books,
    editing: Option<u64>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    let id = editing.map(ledgerly_core::LedgerId);
    let orig = original(
        id.and_then(|i| masters.ledgers.get(&i)),
        id.is_some(),
        MasterKind::Ledger,
    )?;
    let labels = clean_labels(&d.name, &d.aliases)?;
    check_unique(masters, MasterKind::Ledger, editing, &labels)?;
    // TallyPrime's predefined Profit & Loss A/c sits under Primary
    // (<https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/>,
    // read 2026-11-27); every other ledger is under a group.
    let under_primary = orig
        .is_some_and(|o| o.group.is_none() && o.reserved == Some(ReservedLedger::ProfitAndLoss));
    let group = match d.group {
        None if under_primary => None,
        None => return Err(invalid("Under", "choose a group")),
        Some(g) if !masters.groups.contains_key(&g) => {
            return Err(invalid("Under", "the group does not exist"));
        }
        Some(g) => Some(g),
    };
    if let Some(o) = orig.filter(|o| o.reserved.is_some() && o.group != group) {
        return Err(MasterError::Reserved {
            name: o.name.clone(),
            what: "moved to another group".to_owned(),
        });
    }
    let bill_wise = build_bill_wise(d, &books.company.features, orig)?;
    if d.cost_centres
        && !books.company.features.cost_centres
        && !orig.is_some_and(|o| o.cost_centres_applicable)
    {
        return Err(MasterError::FeatureOff {
            feature: "Cost centres",
        });
    }
    let mut names = labels.into_iter();
    let name = names.next().unwrap_or_default();
    Ok(MasterSnapshot::Ledger(Ledger {
        // The GST section holds the setting; without it, an alteration keeps what is stored.
        ineligible_itc: match &d.gst {
            Some(g) => g.ineligible_itc,
            None => d.itc_kept,
        },
        id: id.unwrap_or(ledgerly_core::LedgerId(UNASSIGNED_ID)),
        name,
        aliases: names.collect(),
        group,
        opening: build_opening(d)?,
        bill_wise,
        cost_centres_applicable: d.cost_centres,
        party: d
            .party
            .as_ref()
            .map(|p| super::party_changes::build(&p.changes, build_party(p)?, books))
            .transpose()?,
        bank: d.bank.as_ref().map(build_bank).transpose()?,
        tax: d.tax.as_ref().map(build_tax).transpose()?,
        gst: d.gst.as_ref().map(build_gst).transpose()?,
        reserved: orig.and_then(|o| o.reserved),
        tally: orig.and_then(|o| o.tally.clone()),
        closing_values: build_closing(d, books)?,
    }))
}

/// The closing stock rows as the ledger holds them, in the order typed. A row with both cells blank
/// is left out. Half a row, a date that cannot be read or has no year, an amount that cannot be read, a date
/// before the books begin and a date typed twice are refused here, naming the row.
fn build_closing(d: &LedgerDraft, books: &Books) -> Result<Vec<ClosingValue>, MasterError> {
    const FIELD: &str = "Closing stock";
    let fy = FinancialYear::containing(books.company.fy_start)
        .map_err(|e| invalid(FIELD, e.to_string()))?;
    let mut out: Vec<ClosingValue> = Vec::new();
    for row in &d.closing {
        let (typed, amount) = (row.date.trim(), row.value.trim());
        if typed.is_empty() && amount.is_empty() {
            continue;
        }
        if typed.is_empty() {
            return Err(invalid(FIELD, format!("the value {amount} has no date")));
        }
        if amount.is_empty() {
            return Err(invalid(FIELD, format!("the row for {typed} has no value")));
        }
        // The rows run over many years, so a day and month alone would be put in the first one.
        if typed.split(['-', '/']).count() == 2 {
            return Err(invalid(
                FIELD,
                format!("{typed} has no year; enter the date with its year"),
            ));
        }
        let date = crate::screens::voucher_entry::parse_entry_date(typed, fy)
            .map_err(|e| invalid(FIELD, e.to_string()))?;
        if date < books.company.books_begin {
            return Err(invalid(
                FIELD,
                format!("{typed} is before the books begin; enter a later date"),
            ));
        }
        if out.iter().any(|v| v.date == date) {
            return Err(invalid(
                FIELD,
                format!("{typed} is entered twice; keep one value for a date"),
            ));
        }
        out.push(ClosingValue {
            date,
            amount: parse_rupees(FIELD, amount)?,
        });
    }
    Ok(out)
}

fn build_bill_wise(
    d: &LedgerDraft,
    features: &Features,
    orig: Option<&Ledger>,
) -> Result<Option<BillWiseConfig>, MasterError> {
    let days = parse_digits_u32("Credit days", &d.credit_days)?;
    if !d.bill_wise {
        if days.is_some() {
            return Err(invalid(
                "Credit days",
                "credit days apply only to a bill-wise ledger",
            ));
        }
        return Ok(None);
    }
    if !features.bill_wise && orig.is_none_or(|o| o.bill_wise.is_none()) {
        return Err(MasterError::FeatureOff {
            feature: "Bill-wise details",
        });
    }
    Ok(Some(BillWiseConfig {
        default_credit_days: days,
    }))
}

/// A registration type needs (or must not have) a GSTIN, or a UIN for a UIN holder.
fn check_registration(
    registration: RegistrationType,
    has_gstin: bool,
    has_uin: bool,
) -> Result<(), MasterError> {
    match registration {
        RegistrationType::Regular | RegistrationType::Composition | RegistrationType::Sez => {
            if !has_gstin {
                return Err(invalid("GSTIN", "a registered party needs a GSTIN"));
            }
        }
        RegistrationType::Unregistered
        | RegistrationType::Consumer
        | RegistrationType::Overseas => {
            if has_gstin {
                return Err(invalid("GSTIN", "this registration type has no GSTIN"));
            }
        }
        RegistrationType::Uin => {
            if !has_uin {
                return Err(unsupported(
                    "a UIN holder without its UIN",
                    "type the UIN of the UN body, embassy or other notified person; without it no sale to it can be reported",
                ));
            }
        }
    }
    Ok(())
}

fn build_party(p: &PartyDraft) -> Result<PartyDetails, MasterError> {
    let gstin_text = p.gstin.trim();
    let uin_text = p.uin.trim();
    // A UIN holder has a UIN and no GSTIN; the form shows one field of the two, so the other is
    // read as empty and a stale entry typed before the registration type changed is dropped.
    let is_uin_holder = p.registration == RegistrationType::Uin;
    let gstin = if gstin_text.is_empty() || is_uin_holder {
        None
    } else {
        Some(
            Gstin::parse(gstin_text)
                .map_err(|e| invalid("GSTIN", super::view::gstin_message(&e)))?,
        )
    };
    let uin = if is_uin_holder && !uin_text.is_empty() {
        Some(Uin::parse(uin_text).map_err(|e| invalid("UIN", e.to_string()))?)
    } else {
        None
    };
    check_registration(p.registration, gstin.is_some(), uin.is_some())?;
    let from_gstin = gstin
        .as_ref()
        .and_then(Gstin::state)
        .or_else(|| uin.as_ref().and_then(Uin::state));
    let state = match (p.state, from_gstin) {
        (Some(s), Some(g)) if s != g && gstin.is_some() => {
            return Err(invalid(
                "State",
                "the state does not match the first two digits of the GSTIN",
            ));
        }
        (Some(s), _) => Some(s),
        (None, g) => g,
    };
    let pan = build_pan(&p.pan, gstin.as_ref())?;
    let ecommerce_operator = build_operator(&p.ecommerce_gstin)?;
    let country = clean_name("Country", &p.country)?;
    // The country is picked from the e-invoice system's Country Codes master, as the accounting
    // product picks it from a list (`ledgerly_model::country`).
    if !ledgerly_model::country::is_listed_country(&country) {
        return Err(invalid("Country", "choose a country from the list"));
    }
    let pincode = p.pincode.trim();
    let pin_ok = pincode.is_empty()
        || p.registration == RegistrationType::Overseas
        || (pincode.len() == 6 && pincode.bytes().all(|b| b.is_ascii_digit()));
    if !pin_ok {
        return Err(invalid("PIN code", "an Indian PIN code has six digits"));
    }
    Ok(PartyDetails {
        registration: p.registration,
        gstin,
        pan,
        state,
        address: Address {
            lines: split_lines(&p.address_lines),
            pincode: (!pincode.is_empty()).then(|| pincode.to_owned()),
            state,
            country,
        },
        price_level: Some(p.price_level.trim())
            .filter(|l| !l.is_empty())
            .map(str::to_owned),
        uin,
        ecommerce_operator,
        registration_changes: Vec::new(),
    })
}

/// The registration an e-commerce operator collects tax at source under (round s99); `None` when
/// the field is blank, which takes the mark off the ledger.
fn build_operator(text: &str) -> Result<Option<Gstin>, MasterError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    Gstin::parse(text)
        .map(Some)
        .map_err(|e| invalid("E-commerce operator GSTIN", super::view::gstin_message(&e)))
}

fn split_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

fn build_pan(text: &str, gstin: Option<&Gstin>) -> Result<Option<Pan>, MasterError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let pan = Pan::parse(text).map_err(|e| invalid("PAN", e.to_string()))?;
    if gstin.is_some_and(|g| g.pan_str() != pan.as_str()) {
        return Err(invalid(
            "PAN",
            "the PAN differs from the one inside the GSTIN",
        ));
    }
    Ok(Some(pan))
}

fn build_bank(b: &BankDraft) -> Result<BankDetails, MasterError> {
    let account_number = clean_name("Account number", &b.account_number)?;
    let bank_name = clean_name("Bank name", &b.bank_name)?;
    let ifsc = b.ifsc.trim();
    let bytes = ifsc.as_bytes();
    // IFSC shape: four capital letters, a zero, six letters or digits.
    let ifsc_ok = bytes.len() == 11
        && bytes.iter().take(4).all(u8::is_ascii_uppercase)
        && bytes.get(4) == Some(&b'0')
        && bytes
            .iter()
            .skip(5)
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if !ifsc_ok {
        return Err(invalid(
            "IFSC",
            "four capital letters, a zero, then six letters or digits",
        ));
    }
    Ok(BankDetails {
        account_number,
        ifsc: ifsc.to_owned(),
        bank_name,
        branch: b.branch.trim().to_owned(),
    })
}

fn build_tax(t: &TaxDraft) -> Result<TaxDetails, MasterError> {
    Ok(TaxDetails {
        kind: t.kind,
        rate_percent: parse_percent("Tax rate", &t.rate_percent)?,
    })
}

fn build_gst(g: &GstDraft) -> Result<GstClassification, MasterError> {
    let rate_percent = parse_percent("GST rate", &g.rate_percent)?;
    if rate_percent.is_some() && g.taxability != Taxability::Taxable {
        return Err(invalid("GST rate", "only a taxable ledger carries a rate"));
    }
    Ok(GstClassification {
        hsn: parse_hsn(&g.hsn)?,
        taxability: g.taxability,
        rate_percent,
        nature: g.nature,
        reverse_charge: g.reverse_charge,
    })
}

// ---------------------------------------------------------------------------------------------
// Inventory and cost masters
// ---------------------------------------------------------------------------------------------

fn build_unit(
    d: &UnitDraft,
    books: &Books,
    editing: Option<UnitId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    let orig = original(
        editing.and_then(|id| masters.units.get(&id)),
        editing.is_some(),
        MasterKind::Unit,
    )?;
    if orig.is_some_and(|o| matches!(o.kind, UnitKind::Compound { .. })) {
        return Err(unsupported(
            "altering a compound unit",
            "compound units are listed but not edited here yet",
        ));
    }
    let symbol = clean_name("Symbol", &d.symbol)?;
    let formal_name = clean_name("Formal name", &d.formal_name)?;
    check_unique(
        masters,
        MasterKind::Unit,
        editing.map(|u| u.0),
        std::slice::from_ref(&symbol),
    )?;
    let decimals = d
        .decimals
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|n| {
            *n <= UNIT_MAX_DECIMALS && d.decimals.trim().bytes().all(|b| b.is_ascii_digit())
        })
        .ok_or_else(|| {
            invalid(
                "Decimals",
                format!("type a whole number from 0 to {UNIT_MAX_DECIMALS}"),
            )
        })?;
    let uqc = d.uqc.trim();
    let uqc_ok = uqc.is_empty() || (uqc.len() == 3 && uqc.bytes().all(|b| b.is_ascii_uppercase()));
    if !uqc_ok {
        return Err(invalid("UQC", "three capital letters, for example NOS"));
    }
    Ok(MasterSnapshot::Unit(Unit {
        id: editing.unwrap_or(UnitId(UNASSIGNED_ID)),
        symbol,
        formal_name,
        decimals,
        kind: UnitKind::Simple,
        uqc: (!uqc.is_empty()).then(|| uqc.to_owned()),
        tally: orig.and_then(|o| o.tally.clone()),
    }))
}

fn build_stock_group(
    d: &TreeDraft,
    books: &Books,
    editing: Option<StockGroupId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    let orig = original(
        editing.and_then(|id| masters.stock_groups.get(&id)),
        editing.is_some(),
        MasterKind::StockGroup,
    )?;
    let name = clean_name("Name", &d.name)?;
    check_unique(
        masters,
        MasterKind::StockGroup,
        editing.map(|g| g.0),
        std::slice::from_ref(&name),
    )?;
    if let Some(p) = d.parent {
        if !masters.stock_groups.contains_key(&StockGroupId(p)) {
            return Err(invalid("Under", "the parent stock group does not exist"));
        }
        if let Some(id) = editing {
            let parent_of = |g: u64| {
                masters
                    .stock_groups
                    .get(&StockGroupId(g))
                    .and_then(|x| x.parent)
                    .map(|x| x.0)
            };
            if creates_cycle(id.0, p, parent_of, masters.stock_groups.len()) {
                return Err(invalid(
                    "Under",
                    "a stock group cannot sit under itself or its own sub-groups",
                ));
            }
        }
    }
    Ok(MasterSnapshot::StockGroup(StockGroup {
        // The stock group form does not show the setting; an alteration keeps what is stored.
        ineligible_itc: orig.and_then(|o| o.ineligible_itc),
        id: editing.unwrap_or(StockGroupId(UNASSIGNED_ID)),
        name,
        parent: d.parent.map(StockGroupId),
        tally: orig.and_then(|o| o.tally.clone()),
    }))
}

fn build_godown(
    d: &GodownDraft,
    books: &Books,
    editing: Option<GodownId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    let orig = original(
        editing.and_then(|id| masters.godowns.get(&id)),
        editing.is_some(),
        MasterKind::Godown,
    )?;
    let name = clean_name("Name", &d.name)?;
    check_unique(
        masters,
        MasterKind::Godown,
        editing.map(|g| g.0),
        std::slice::from_ref(&name),
    )?;
    if let Some(p) = d.parent {
        if !masters.godowns.contains_key(&GodownId(p)) {
            return Err(invalid("Under", "the parent godown does not exist"));
        }
        if let Some(id) = editing {
            let parent_of = |g: u64| {
                masters
                    .godowns
                    .get(&GodownId(g))
                    .and_then(|x| x.parent)
                    .map(|x| x.0)
            };
            if creates_cycle(id.0, p, parent_of, masters.godowns.len()) {
                return Err(invalid(
                    "Under",
                    "a godown cannot sit under itself or its own sub-godowns",
                ));
            }
        }
    }
    Ok(MasterSnapshot::Godown(Godown {
        id: editing.unwrap_or(GodownId(UNASSIGNED_ID)),
        name,
        parent: d.parent.map(GodownId),
        tally: orig.and_then(|o| o.tally.clone()),
        gst_place: d.gst_place.clone(),
    }))
}

/// A voucher type from the form. Altering starts from the type as stored in the books (not the
/// form's copy), so only the fields the form edits change; creating starts from the selected type
/// of voucher, which the new type inherits (help.tallysolutions.com/voucher-types-tally/, read
/// 2026-12-06), with id 0 for the API to assign and no link to the parent's imported record.
fn build_voucher_type(
    d: &VoucherTypeDraft,
    books: &Books,
    editing: Option<VoucherTypeId>,
) -> Result<MasterSnapshot, MasterError> {
    let width = d
        .width
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|w| *w <= VOUCHER_NUMBER_WIDTH_MAX)
        .ok_or_else(|| {
            invalid(
                "Width of numerical part",
                format!("type a number of digits from 0 to {VOUCHER_NUMBER_WIDTH_MAX}"),
            )
        })?;
    let start = d.start.trim().parse::<u64>().ok().ok_or_else(|| {
        invalid(
            "Starting number",
            "type the number the first voucher of each numbering period takes, such as 1",
        )
    })?;
    let mut vt = if let Some(id) = editing {
        original(
            books.masters.voucher_types.get(&id),
            true,
            MasterKind::VoucherType,
        )?
        .ok_or(MasterError::NotFound {
            kind: MasterKind::VoucherType.label(),
        })?
        .clone()
    } else {
        let parent = d.stored.as_ref().ok_or_else(|| {
            invalid(
                "Select type of voucher",
                "choose the type of voucher the new type is made from",
            )
        })?;
        let name = clean_name("Name", &d.name)?;
        check_unique(
            &books.masters,
            MasterKind::VoucherType,
            None,
            std::slice::from_ref(&name),
        )?;
        VoucherType {
            id: VoucherTypeId(0),
            name,
            tally: None,
            ..parent.clone()
        }
    };
    d.abbreviation.trim().clone_into(&mut vt.abbreviation);
    vt.numbering.method = d.method;
    vt.numbering.prefix.clone_from(&d.prefix);
    vt.numbering.suffix.clone_from(&d.suffix);
    vt.numbering.width = width;
    vt.numbering.start = start;
    vt.numbering.prefill_zero = d.prefill_zero;
    vt.numbering.restart = d.restart;
    vt.print_after_save = d.print_after_save;
    vt.renumber = d.renumber;
    Ok(MasterSnapshot::VoucherType(vt))
}

/// The widest numerical part the form accepts: a GST invoice number is at most 16 characters
/// (CGST Rules 2017, rule 46(b)), and no other type needs more digits than that.
const VOUCHER_NUMBER_WIDTH_MAX: u8 = 16;

fn build_cost_category(
    d: &TreeDraft,
    books: &Books,
    editing: Option<CostCategoryId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    original(
        editing.and_then(|id| masters.cost_categories.get(&id)),
        editing.is_some(),
        MasterKind::CostCategory,
    )?;
    let name = clean_name("Name", &d.name)?;
    check_unique(
        masters,
        MasterKind::CostCategory,
        editing.map(|c| c.0),
        std::slice::from_ref(&name),
    )?;
    Ok(MasterSnapshot::CostCategory(CostCategory {
        id: editing.unwrap_or(CostCategoryId(UNASSIGNED_ID)),
        name,
    }))
}

fn build_cost_centre(
    d: &CostCentreDraft,
    books: &Books,
    editing: Option<CostCentreId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    original(
        editing.and_then(|id| masters.cost_centres.get(&id)),
        editing.is_some(),
        MasterKind::CostCentre,
    )?;
    let name = clean_name("Name", &d.name)?;
    check_unique(
        masters,
        MasterKind::CostCentre,
        editing.map(|c| c.0),
        std::slice::from_ref(&name),
    )?;
    let category = d
        .category
        .ok_or_else(|| invalid("Category", "choose a cost category"))?;
    if !masters.cost_categories.contains_key(&category) {
        return Err(invalid("Category", "the cost category does not exist"));
    }
    if let Some(p) = d.parent {
        if !masters.cost_centres.contains_key(&p) {
            return Err(invalid("Under", "the parent cost centre does not exist"));
        }
        if let Some(id) = editing {
            let parent_of = |c: u64| {
                masters
                    .cost_centres
                    .get(&CostCentreId(c))
                    .and_then(|x| x.parent)
                    .map(|x| x.0)
            };
            if creates_cycle(id.0, p.0, parent_of, masters.cost_centres.len()) {
                return Err(invalid(
                    "Under",
                    "a cost centre cannot sit under itself or its own sub-centres",
                ));
            }
        }
    }
    Ok(MasterSnapshot::CostCentre(CostCentre {
        id: editing.unwrap_or(CostCentreId(UNASSIGNED_ID)),
        name,
        category,
        parent: d.parent,
    }))
}

fn build_stock_item(
    d: &StockItemDraft,
    books: &Books,
    editing: Option<StockItemId>,
) -> Result<MasterSnapshot, MasterError> {
    let masters = &books.masters;
    let orig = original(
        editing.and_then(|id| masters.stock_items.get(&id)),
        editing.is_some(),
        MasterKind::StockItem,
    )?;
    let labels = clean_labels(&d.name, &d.aliases)?;
    check_unique(
        masters,
        MasterKind::StockItem,
        editing.map(|i| i.0),
        &labels,
    )?;
    if let Some(g) = d.group
        && !masters.stock_groups.contains_key(&g)
    {
        return Err(invalid("Under", "the stock group does not exist"));
    }
    let unit = d.unit.ok_or_else(|| invalid("Unit", "choose a unit"))?;
    if !masters.units.contains_key(&unit) {
        return Err(invalid("Unit", "the unit does not exist"));
    }
    // In date order, as the engine wants them; the rows may be typed in any order.
    let mut standard_costs = parse_rate_rows(&d.standard_costs, books, "Standard Cost")?;
    standard_costs.sort_by_key(|c| c.from);
    check_item_rules(d, books, orig, editing, unit, &standard_costs)?;
    let mut names = labels.into_iter();
    let name = names.next().unwrap_or_default();
    Ok(MasterSnapshot::StockItem(StockItem {
        ineligible_itc: d.ineligible_itc,
        id: editing.unwrap_or(StockItemId(UNASSIGNED_ID)),
        name,
        aliases: names.collect(),
        group: d.group,
        unit,
        alt_unit: orig.and_then(|o| o.alt_unit),
        hsn: parse_hsn(&d.hsn)?,
        gst_history: item_gst::build(d, books, orig)?,
        valuation: d.valuation,
        batches_enabled: d.batches,
        track_mfg_date: d.batches && d.mfg_date,
        use_expiry_dates: d.batches && d.expiry_dates,
        reverse_charge: d.reverse_charge,
        opening: orig.map_or_default(|o| o.opening.clone()),
        standard_costs: standard_costs.clone(),
        tally: orig.and_then(|o| o.tally.clone()),
        // The price lists are edited on the price list screen (round s25), not on this form.
        prices: orig.map_or_default(|o| o.prices.clone()),
        standard_prices: parse_rate_rows(&d.standard_prices, books, "Standard Selling Price")?,
        // The bills of materials are edited on their own screen (round s25), not on this form.
        boms: orig.map_or_default(|o| o.boms.clone()),
    }))
}

/// Dated rates as the form shows them: each date as dd-mm-yyyy and each rate exactly as stored, so
/// an unchanged row saves the same rate.
fn rate_rows(rates: &[StandardCost]) -> Vec<StandardPriceRow> {
    rates
        .iter()
        .map(|p| StandardPriceRow {
            from: crate::screens::voucher_entry::format_entry_date(p.from),
            rate: p.rate.0.to_string(),
        })
        .collect()
}

/// The Standard Selling Price or Standard Cost rows (`field`) as the master holds them, in the
/// order typed. A row with both cells blank is left out; half a row, a date that cannot be read
/// or a rate that is not a number is refused here. Two rates for one date and a rate below zero
/// are the engine's to refuse (`ledgerly_stock::prices::check_item` and the stock item checks),
/// so the form does not decide them.
fn parse_rate_rows(
    rows: &[StandardPriceRow],
    books: &Books,
    field: &'static str,
) -> Result<Vec<StandardCost>, MasterError> {
    let fy = FinancialYear::containing(books.company.fy_start)
        .map_err(|e| invalid(field, e.to_string()))?;
    let mut out = Vec::new();
    for row in rows {
        let (from, rate) = (row.from.trim(), row.rate.trim());
        if from.is_empty() && rate.is_empty() {
            continue;
        }
        if from.is_empty() {
            return Err(invalid(
                field,
                format!("the rate {rate} has no Applicable From date"),
            ));
        }
        if rate.is_empty() {
            return Err(invalid(field, format!("the row from {from} has no rate")));
        }
        let date = crate::screens::voucher_entry::parse_entry_date(from, fy)
            .map_err(|e| invalid(field, e.to_string()))?;
        let plain = rate
            .strip_prefix('-')
            .unwrap_or(rate)
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.');
        let value = Decimal::from_str(rate)
            .ok()
            .filter(|_| plain)
            .ok_or_else(|| invalid(field, format!("'{rate}' is not a rate")))?;
        out.push(StandardCost {
            from: date,
            rate: Rate(value),
        });
    }
    Ok(out)
}

/// Rules that depend on what the item already has: a unit change, batches and standard cost.
fn check_item_rules(
    d: &StockItemDraft,
    books: &Books,
    orig: Option<&StockItem>,
    editing: Option<StockItemId>,
    unit: UnitId,
    standard_costs: &[StandardCost],
) -> Result<(), MasterError> {
    if let (Some(o), Some(id)) = (orig, editing)
        && o.unit != unit
    {
        let has_stock = !o.opening.is_empty()
            || books.stock_moves.iter().any(|m| m.item == id)
            || books
                .vouchers
                .values()
                .any(|v| v.inventory_lines.iter().any(|l| l.item == id));
        if has_stock {
            return Err(invalid(
                "Unit",
                "the item already has stock or vouchers, so its unit cannot change",
            ));
        }
    }
    if d.batches && !books.company.features.batches && !orig.is_some_and(|o| o.batches_enabled) {
        return Err(MasterError::FeatureOff { feature: "Batches" });
    }
    if d.valuation == ValuationMethod::StandardCost && standard_costs.is_empty() {
        return Err(unsupported(
            "standard cost valuation",
            "the item has no Standard Cost row (they are entered when the item is altered), and \
             valuation has no rate without one",
        ));
    }
    Ok(())
}

impl LedgerDraft {
    /// The group and the registration of a supplier as its bill prints them (round s112). Its State
    /// is the GSTIN's; a composition supplier's GSTIN looks the same, so the person corrects the
    /// registration when it is one.
    pub(crate) fn fill_supplier(&mut self, books: &Books, gstin: Option<String>) {
        self.group = books
            .masters
            .groups
            .values()
            .find(|g| g.reserved == Some(ledgerly_model::ReservedGroup::SundryCreditors))
            .map(|g| g.id);
        let party = self.party.get_or_insert_with(PartyDraft::default);
        party.registration = if gstin.is_some() {
            RegistrationType::Regular
        } else {
            RegistrationType::Unregistered
        };
        party.state = gstin
            .as_deref()
            .and_then(|g| Gstin::parse(g).ok())
            .and_then(|g| g.state());
        party.gstin = gstin.unwrap_or_default();
    }
}
