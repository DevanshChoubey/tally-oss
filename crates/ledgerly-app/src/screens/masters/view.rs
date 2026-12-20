//! View models for the masters screen: the ledger and stock item rows, the party detail, and the
//! GSTIN check the screen shows.
//!
//! Everything here reads the masters and returns plain values. Nothing draws, writes or computes
//! a figure. Ledger balances and stock quantities and values are not in these types: the engine
//! does not supply them to this screen yet, so the screen shows them as not available rather than
//! inventing them (rule C4).

use ledgerly_core::{Gstin, LedgerId, StockItemId};
use ledgerly_model::{Features, Ledger, Masters};

use super::{MasterKind, MasterRef, list_rows};

/// The kinds the screen shows as tabs (mock v2: Ledgers, Stock items), in tab order.
pub const PRIMARY_KINDS: [MasterKind; 2] = [MasterKind::Ledger, MasterKind::StockItem];

/// The kinds behind "More master kinds" (decision 8: they live under Settings). Every kind except
/// the two tabs, in the order of [`MasterKind::ALL`].
pub const MORE_KINDS: [MasterKind; 8] = [
    MasterKind::Group,
    MasterKind::VoucherType,
    MasterKind::Unit,
    MasterKind::StockGroup,
    MasterKind::Godown,
    MasterKind::Batch,
    MasterKind::CostCategory,
    MasterKind::CostCentre,
];

/// The tabs a company shows: Stock items only when it keeps inventory.
#[must_use]
pub fn primary_kinds(features: &Features) -> Vec<MasterKind> {
    PRIMARY_KINDS
        .into_iter()
        .filter(|k| kind_shown(*k, features))
        .collect()
}

/// The kinds behind "More master kinds" that a company shows.
#[must_use]
pub fn more_kinds(features: &Features) -> Vec<MasterKind> {
    MORE_KINDS
        .into_iter()
        .filter(|k| kind_shown(*k, features))
        .collect()
}

/// Whether a company with `features` is offered `kind`. The inventory masters (units, stock
/// groups, stock items, batches) and the godowns that hold the stock are offered only when the
/// company keeps inventory (the help's Inventory Info menu shows only with "Maintain Accounts
/// only" set to No).
#[must_use]
pub fn kind_shown(kind: MasterKind, features: &Features) -> bool {
    match kind {
        MasterKind::Unit
        | MasterKind::StockGroup
        | MasterKind::StockItem
        | MasterKind::Godown
        | MasterKind::Batch => features.inventory,
        MasterKind::Group
        | MasterKind::Ledger
        | MasterKind::VoucherType
        | MasterKind::CostCategory
        | MasterKind::CostCentre => true,
    }
}

/// The kind after `from` in the order of [`MasterKind::ALL`] (or before it, going back) that
/// `features` offers; `from` itself at either end.
#[must_use]
pub fn step_shown(from: MasterKind, forward: bool, features: &Features) -> MasterKind {
    let all = MasterKind::ALL;
    let Some(pos) = all.iter().position(|k| *k == from) else {
        return from;
    };
    let found = if forward {
        all.iter()
            .skip(pos.saturating_add(1))
            .find(|k| kind_shown(**k, features))
    } else {
        all.iter()
            .take(pos)
            .rev()
            .find(|k| kind_shown(**k, features))
    };
    found.copied().unwrap_or(from)
}

/// The tab index of `kind`, or `None` when the kind is behind "More master kinds" and no tab is
/// selected.
#[must_use]
pub fn primary_tab(kind: MasterKind) -> Option<usize> {
    PRIMARY_KINDS.iter().position(|k| *k == kind)
}

/// What the GSTIN check says about a typed GSTIN. The check is [`Gstin::parse`]: length,
/// characters, state code, PAN shape and check character, all on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GstinCheck {
    /// Nothing typed, so there is nothing to check.
    Empty,
    /// Every check passes.
    Valid,
    /// The first problem found, as [`gstin_message`] words it.
    Invalid(String),
}

/// Checks `text` as a GSTIN. Surrounding spaces are ignored, as [`Gstin::parse`] ignores them.
#[must_use]
pub fn check_gstin(text: &str) -> GstinCheck {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return GstinCheck::Empty;
    }
    match Gstin::parse(trimmed) {
        Ok(_) => GstinCheck::Valid,
        Err(e) => GstinCheck::Invalid(gstin_message(&e)),
    }
}

/// The result of checking the text of a UIN field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UinCheck {
    /// Nothing typed, so there is nothing to check.
    Empty,
    /// The layout passes every check (the last character is not verified: no source read says how).
    Valid,
    /// The first problem found, in the words of [`ledgerly_core::UinError`].
    Invalid(String),
}

/// Checks `text` as a UIN. Surrounding spaces are ignored, as [`ledgerly_core::Uin::parse`]
/// ignores them.
#[must_use]
pub fn check_uin(text: &str) -> UinCheck {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return UinCheck::Empty;
    }
    match ledgerly_core::Uin::parse(trimmed) {
        Ok(_) => UinCheck::Valid,
        Err(e) => UinCheck::Invalid(e.to_string()),
    }
}

/// What the form says after a UIN with a good layout: the state its first two digits name, as
/// `state 27 Maharashtra`. `None` when `text` is not a valid UIN.
#[must_use]
pub fn uin_hint(text: &str) -> Option<String> {
    let uin = ledgerly_core::Uin::parse(text.trim()).ok()?;
    let code = uin.state()?;
    Some(crate::i18n::tf(
        "masters.uin_hint",
        &[
            ("code", &format!("{:02}", code.get())),
            ("state", code.name()),
        ],
    ))
}

/// Whether the party form's number field fails its check. A UIN holder's form shows the UIN
/// field and no GSTIN field, so only the field shown counts.
#[must_use]
pub fn party_number_invalid(p: &super::draft::PartyDraft) -> bool {
    if p.registration == ledgerly_model::RegistrationType::Uin {
        matches!(check_uin(&p.uin), UinCheck::Invalid(_))
    } else {
        matches!(check_gstin(&p.gstin), GstinCheck::Invalid(_))
    }
}

/// What a GSTIN field says when the GSTIN is refused. A wrong check character says what to check,
/// the registration certificate, and never names the expected character, so a real typo is not
/// "fixed" by editing the last character until the message goes (UX review F-32, copy guide).
/// The other refusals keep the words of `ledgerly_core`, which say what is wrong with the shape.
#[must_use]
pub fn gstin_message(error: &ledgerly_core::GstinError) -> String {
    match error {
        ledgerly_core::GstinError::CheckCharacter { .. } => crate::i18n::t("gstin.check_failed"),
        ledgerly_core::GstinError::Length(_)
        | ledgerly_core::GstinError::Charset
        | ledgerly_core::GstinError::StateCode(_)
        | ledgerly_core::GstinError::PanShape => error.to_string(),
    }
}

/// One ledger line in the ledger table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    /// Which ledger.
    pub master: MasterRef,
    /// Its name.
    pub name: String,
    /// Its aliases, joined with `, `; empty when it has none.
    pub alias: String,
    /// The name of its group, or a plain note when the group is missing from the books.
    pub group: String,
    /// Its GSTIN as stored; empty for a ledger with none.
    pub gstin: String,
}

/// The ledgers the filter keeps, in name order (the order of [`list_rows`]).
#[must_use]
pub fn ledger_rows(masters: &Masters, filter: &str) -> Vec<LedgerRow> {
    list_rows(masters, MasterKind::Ledger, filter)
        .into_iter()
        .filter_map(|row| {
            // `list_rows` reads these same ledgers, so every row has one; a row with no ledger
            // would be a bug in the list, and is left out rather than shown half-filled.
            let ledger = masters.ledgers.get(&LedgerId(row.master.id))?;
            Some(LedgerRow {
                master: row.master,
                name: row.name,
                alias: ledger.aliases.join(", "),
                group: group_name(masters, ledger),
                gstin: gstin_text(ledger),
            })
        })
        .collect()
}

/// One stock item line in the stock item table. Stock quantities and values are not here: they
/// are the engine's, joined to the line by its id (`masters::stock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRow {
    /// Which stock item.
    pub master: MasterRef,
    /// Its name.
    pub name: String,
    /// Its HSN code as stored; empty when none is stored.
    pub hsn: String,
    /// The GST rate of its latest entry in the GST history, as `18%`; empty when there is none.
    /// The history is not shown date by date yet.
    pub gst_rate: String,
    /// The symbol of its base unit, the unit the engine's quantities are in; empty when the unit
    /// is not in the masters.
    pub unit: String,
}

/// The stock items the filter keeps, in name order.
#[must_use]
pub fn item_rows(masters: &Masters, filter: &str) -> Vec<ItemRow> {
    list_rows(masters, MasterKind::StockItem, filter)
        .into_iter()
        .filter_map(|row| {
            // Same reasoning as `ledger_rows`: the row comes from these items.
            let item = masters.stock_items.get(&StockItemId(row.master.id))?;
            let hsn = item
                .hsn
                .as_ref()
                .map_or_else(String::new, |h| h.as_str().to_owned());
            let gst_rate = item
                .gst_history
                .iter()
                .max_by_key(|h| h.effective_from)
                .and_then(|h| h.rate_percent)
                .map_or_else(String::new, |r| format!("{}%", r.0));
            let unit = masters
                .units
                .get(&item.unit)
                .map_or_else(String::new, |u| u.symbol.clone());
            Some(ItemRow {
                master: row.master,
                name: row.name,
                hsn,
                gst_rate,
                unit,
            })
        })
        .collect()
}

/// The fields the party detail panel shows for one ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerDetail {
    /// Its name.
    pub name: String,
    /// Its aliases, joined with `, `; empty when it has none.
    pub alias: String,
    /// The name of its group.
    pub group: String,
    /// Its GSTIN as stored; empty when it has none.
    pub gstin: String,
    /// The check of [`LedgerDetail::gstin`].
    pub gstin_check: GstinCheck,
    /// The state as `27 Maharashtra`, from the party record or the GSTIN; empty when neither
    /// gives one.
    pub state: String,
    /// The default credit days of a bill-wise ledger; `None` when not set.
    pub credit_days: Option<u32>,
    /// `true` when the ledger tracks bills.
    pub bill_wise: bool,
    /// The address lines and PIN code, joined with `, `; empty when there is none.
    pub address: String,
}

/// The detail of the ledger with raw id `id`, or `None` when no such ledger exists.
#[must_use]
pub fn ledger_detail(masters: &Masters, id: u64) -> Option<LedgerDetail> {
    let ledger = masters.ledgers.get(&LedgerId(id))?;
    let gstin = gstin_text(ledger);
    let gstin_check = check_gstin(&gstin);
    Some(LedgerDetail {
        name: ledger.name.clone(),
        alias: ledger.aliases.join(", "),
        group: group_name(masters, ledger),
        gstin,
        gstin_check,
        state: state_text(ledger),
        credit_days: ledger
            .bill_wise
            .as_ref()
            .and_then(|b| b.default_credit_days),
        bill_wise: ledger.bill_wise.is_some(),
        address: address_text(ledger),
    })
}

/// The name of the group `ledger` sits under.
fn group_name(masters: &Masters, ledger: &Ledger) -> String {
    super::ledger_group_name(masters, ledger)
        .unwrap_or_else(|| crate::i18n::t("masters.group_not_found"))
}

/// The GSTIN (or, for a UIN holder, the UIN) stored on a ledger's party record, or empty.
fn gstin_text(ledger: &Ledger) -> String {
    let Some(party) = ledger.party.as_ref() else {
        return String::new();
    };
    // A UIN holder has a UIN where other parties have a GSTIN; the column shows whichever it holds.
    party.gstin.as_ref().map_or_else(
        || {
            party
                .uin
                .as_ref()
                .map_or_else(String::new, |u| u.as_str().to_owned())
        },
        |g| g.as_str().to_owned(),
    )
}

/// The state of a party ledger as `27 Maharashtra`. The state on the party record wins; the
/// GSTIN's own state fills in when the record has none.
fn state_text(ledger: &Ledger) -> String {
    let Some(party) = ledger.party.as_ref() else {
        return String::new();
    };
    let from_gstin = party
        .gstin
        .as_ref()
        .and_then(Gstin::state)
        .or_else(|| party.uin.as_ref().and_then(ledgerly_core::Uin::state));
    match party.state.or(from_gstin) {
        Some(code) => format!("{:02} {}", code.get(), code.name()),
        None => String::new(),
    }
}

/// The address lines of a party ledger and its PIN code, joined with `, `.
fn address_text(ledger: &Ledger) -> String {
    let Some(party) = ledger.party.as_ref() else {
        return String::new();
    };
    let mut fields: Vec<String> = party
        .address
        .lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .cloned()
        .collect();
    if let Some(pin) = party.address.pincode.as_ref() {
        fields.push(pin.clone());
    }
    fields.join(", ")
}

/// The placeholder of the list's filter for `kind`. It names only what the filter really matches
/// (mock v2 index.html:1796 for the ledgers: "name, group, GSTIN or alias").
#[must_use]
pub fn filter_hint(kind: MasterKind) -> String {
    filter_hint_in(kind, &crate::i18n::Tr::default())
}

/// The filter hint in language `tr`.
#[must_use]
pub fn filter_hint_in(kind: MasterKind, tr: &crate::i18n::Tr) -> String {
    match kind {
        MasterKind::Ledger => tr.t("masters.filter.ledger"),
        MasterKind::StockItem => tr.t("masters.filter.stock_item"),
        MasterKind::Group
        | MasterKind::VoucherType
        | MasterKind::Unit
        | MasterKind::StockGroup
        | MasterKind::Godown
        | MasterKind::Batch
        | MasterKind::CostCategory
        | MasterKind::CostCentre => tr.tf(
            "masters.filter.other",
            &[("plural", &kind.plural_in(tr).to_lowercase())],
        ),
    }
}

/// What the form says after a GSTIN that passes every check (mock v2 index.html:1810): the PAN
/// inside it and its state, as `PAN ZZZZZ0100Z · state 27 Maharashtra`. `None` when `text` is
/// not a valid GSTIN. Both parts are read out of the GSTIN; nothing is looked up.
#[must_use]
pub fn gstin_hint(text: &str) -> Option<String> {
    let gstin = Gstin::parse(text.trim()).ok()?;
    let pan = gstin.pan_str();
    Some(match gstin.state() {
        Some(code) => crate::i18n::tf(
            "masters.gstin_hint.pan_state",
            &[
                ("pan", pan),
                ("code", &format!("{:02}", code.get())),
                ("state", code.name()),
            ],
        ),
        None => crate::i18n::tf("masters.gstin_hint.pan", &[("pan", pan)]),
    })
}
