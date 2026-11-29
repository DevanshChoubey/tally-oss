//! What the TDS screen asks the engine, run on the worker. Every figure comes from
//! `ledgerly_api::Api`'s TDS calls; this module only gathers them and the names the screen shows.

use std::collections::BTreeMap;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::{DeductorDetails, TcsLedgerRole, TdsLedgerRole};
use ledgerly_api::tds::payment::PendingDeduction;
use ledgerly_api::tds::reports::{Outstandings, ReturnData};
use ledgerly_api::tds::rules::{Regime, regime_for};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{ReservedGroup, Voucher};
use time::Month;

use crate::screens::wire::unsupported_text;

/// One ledger with a TDS or TCS role, as the details tab lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    /// The ledger's name.
    pub ledger: String,
    /// The translation key of the role.
    pub role: &'static str,
    /// The deductee type or nature, in the rule pack's words.
    pub kind: String,
}

/// What a stat payment is for: the period of the deductions, the bank and the payment date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayRequest {
    /// First day of the deductions paid for.
    pub from: Date,
    /// Last day of the deductions paid for.
    pub to: Date,
    /// The bank credited.
    pub bank: LedgerId,
    /// The payment date.
    pub date: Date,
}

/// The challan typed on the payment tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChallanInput {
    /// BSR code.
    pub bsr: String,
    /// Challan serial number.
    pub number: String,
    /// Challan date.
    pub date: Date,
}

/// Everything the screen shows for one tax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TdsData {
    /// TDS or TCS.
    pub tax: TaxKind,
    /// The company's name.
    pub company: String,
    /// The company as a deductor or collector.
    pub details: DeductorDetails,
    /// The Act on the report date.
    pub regime: Outcome<Regime>,
    /// The report date.
    pub as_of: Date,
    /// Tax deducted and not paid on the report date.
    pub outstandings: Outcome<Outstandings>,
    /// The last quarter that ended before the report date.
    pub ret: Outcome<ReturnData>,
    /// Ledgers with a role, by name.
    pub roles: Vec<RoleRow>,
    /// Bank ledgers a payment can come from.
    pub banks: Vec<(LedgerId, String)>,
    /// Deductions with tax still to pay, in date order.
    pub pending: Outcome<Vec<PendingDeduction>>,
    /// The stat payment the engine drafts for `request`, not posted.
    pub draft: Option<Outcome<Voucher>>,
    /// What `draft` was made for.
    pub request: Option<PayRequest>,
    /// Ledger names.
    pub names: BTreeMap<LedgerId, String>,
    /// Voucher numbers.
    pub numbers: BTreeMap<VoucherId, String>,
    /// Whether the other tax (TCS for TDS, TDS for TCS) has deductor details.
    pub other_enabled: bool,
}

/// What the screen has from the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TdsFeed {
    /// The first answer has not come.
    Loading,
    /// The company has no deductor details for this tax.
    NotEnabled {
        /// The company's name.
        company: String,
    },
    /// The figures.
    Ready(Box<TdsData>),
    /// The call failed or the engine could not read the books; the words say why.
    Failed(String),
}

/// The tax year and quarter (1 to 4) of the last quarter that ended before `today`.
#[must_use]
pub fn last_quarter(today: Date) -> (i32, u8) {
    let month = u8::from(today.month());
    // The quarter today is in, counted from April: April to June is 1.
    let current = (month + 8) % 12 / 3 + 1;
    let year = if month >= 4 {
        today.year()
    } else {
        today.year() - 1
    };
    match current {
        1 => (year - 1, 4),
        q => (year, q - 1),
    }
}

/// The first and last day of the month `date` is in.
#[must_use]
pub fn month_of(date: Date) -> Option<(Date, Date)> {
    let first = date.replace_day(1).ok()?;
    let next: Date = if date.month() == Month::December {
        Date::from_calendar_date(date.year() + 1, Month::January, 1).ok()?
    } else {
        Date::from_calendar_date(date.year(), date.month().next(), 1).ok()?
    };
    Some((first, next.previous_day()?))
}

fn tds_role(role: &TdsLedgerRole) -> (&'static str, String) {
    match role {
        TdsLedgerRole::Deductee { deductee, .. } => ("tds.role.deductee", deductee.label().into()),
        TdsLedgerRole::Expense { nature } => ("tds.role.expense", nature.label().into()),
        TdsLedgerRole::Duty { nature } => (
            "tds.role.duty",
            nature.map_or_else(
                || crate::i18n::current().t("tds.any_nature"),
                |n| n.label().into(),
            ),
        ),
    }
}

fn tcs_role(role: &TcsLedgerRole) -> (&'static str, String) {
    match role {
        TcsLedgerRole::Buyer { buyer, .. } => ("tds.role.buyer", buyer.label().into()),
        TcsLedgerRole::Goods { nature } => ("tds.role.goods", nature.label().into()),
        TcsLedgerRole::Duty { nature } => (
            "tds.role.tcs_duty",
            nature.map_or_else(
                || crate::i18n::current().t("tds.any_nature"),
                |n| n.label().into(),
            ),
        ),
    }
}

fn roles(
    api: &Api,
    tax: TaxKind,
    names: &BTreeMap<LedgerId, String>,
) -> Result<Vec<RoleRow>, String> {
    let rows: Vec<(LedgerId, (&'static str, String))> = match tax {
        TaxKind::Tds => api
            .tds_ledger_roles()
            .map_err(|e| e.to_string())?
            .iter()
            .map(|(id, r)| (*id, tds_role(r)))
            .collect(),
        TaxKind::Tcs => api
            .tcs_ledger_roles()
            .map_err(|e| e.to_string())?
            .iter()
            .map(|(id, r)| (*id, tcs_role(r)))
            .collect(),
    };
    Ok(rows
        .into_iter()
        .map(|(id, (role, kind))| RoleRow {
            ledger: names.get(&id).cloned().unwrap_or_else(|| id.0.to_string()),
            role,
            kind,
        })
        .collect())
}

/// Reads everything the screen shows for `tax` on `today`, with the stat payment drafted for
/// `request` when one is given.
pub(super) fn fetch(api: &Api, tax: TaxKind, today: Date, request: Option<PayRequest>) -> TdsFeed {
    match gather(api, tax, today, request) {
        Ok(feed) => feed,
        Err(text) => TdsFeed::Failed(text),
    }
}

fn gather(
    api: &Api,
    tax: TaxKind,
    today: Date,
    request: Option<PayRequest>,
) -> Result<TdsFeed, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let company = books.company.name.clone();
    let Some(details) = api.deductor_details(tax).map_err(|e| e.to_string())? else {
        return Ok(TdsFeed::NotEnabled { company });
    };
    let names: BTreeMap<LedgerId, String> = books
        .masters
        .ledgers
        .values()
        .map(|l| (l.id, l.name.clone()))
        .collect();
    let numbers = books
        .vouchers
        .values()
        .filter_map(|v| v.number.clone().map(|n| (v.id, n)))
        .collect();
    let bank_groups: Vec<_> = reserved_groups()
        .into_iter()
        .filter(|g| g.reserved == Some(ReservedGroup::BankAccounts))
        .map(|g| g.id)
        .collect();
    let banks = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.bank.is_some() || l.group.is_some_and(|g| bank_groups.contains(&g)))
        .map(|l| (l.id, l.name.clone()))
        .collect();
    let other = match tax {
        TaxKind::Tds => TaxKind::Tcs,
        TaxKind::Tcs => TaxKind::Tds,
    };
    let other_enabled = api
        .deductor_details(other)
        .map_err(|e| e.to_string())?
        .is_some();
    let (year, quarter) = last_quarter(today);
    let draft = match request {
        Some(r) => Some(
            api.stat_payment_draft(tax, r.from, r.to, r.bank, r.date, VoucherId(0))
                .map_err(|e| e.to_string())?,
        ),
        None => None,
    };
    Ok(TdsFeed::Ready(Box::new(TdsData {
        tax,
        company,
        details,
        regime: regime_for(today),
        as_of: today,
        outstandings: api
            .tds_outstandings(tax, today)
            .map_err(|e| e.to_string())?,
        ret: api
            .quarterly_return(tax, year, quarter)
            .map_err(|e| e.to_string())?,
        roles: roles(api, tax, &names)?,
        banks,
        pending: api.pending_deductions(tax).map_err(|e| e.to_string())?,
        draft,
        request,
        names,
        numbers,
        other_enabled,
    })))
}

/// Posts the stat payment for `request` and, when given, fills its challan. Returns the posted
/// voucher's number and the amount credited to the bank, or why nothing was posted.
pub(super) fn post_payment(
    api: &mut Api,
    tax: TaxKind,
    request: PayRequest,
    challan: Option<&ChallanInput>,
) -> Result<(String, Paise), String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    // The engine keeps the id a voucher is posted with, so the payment takes the next free one.
    let next = books
        .vouchers
        .keys()
        .next_back()
        .map_or(Some(1), |id| id.0.checked_add(1))
        .ok_or_else(|| "no free voucher id is left".to_owned())?;
    let draft = match api
        .stat_payment_draft(
            tax,
            request.from,
            request.to,
            request.bank,
            request.date,
            VoucherId(next),
        )
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    let result = match api
        .execute(Command::PostVoucher(draft))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(r) => r,
        Outcome::Unsupported(u) => return Err(unsupported_text(&u)),
    };
    crate::shell::submit::note_changed();
    let Some(posted) = result.posted else {
        return Err("the engine did not return the posted voucher".to_owned());
    };
    if let Some(c) = challan
        && let Outcome::Unsupported(u) = api
            .set_challan(posted.id, &c.bsr, &c.number, c.date)
            .map_err(|e| e.to_string())?
    {
        return Err(unsupported_text(&u));
    }
    let number = posted
        .number
        .clone()
        .unwrap_or_else(|| posted.id.0.to_string());
    let paid = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == request.bank)
        .map(|l| l.amount.amount)
        .ok_or_else(|| format!("{number} was posted without a line on the bank"))?;
    Ok((number, paid))
}

/// Saves the deductor details; `Err` holds why they were refused.
pub(super) fn save_details(
    api: &mut Api,
    tax: TaxKind,
    details: &DeductorDetails,
) -> Result<(), String> {
    match api
        .set_deductor_details(tax, Some(details))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(()) => {
            crate::shell::submit::note_changed();
            Ok(())
        }
        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
    }
}
