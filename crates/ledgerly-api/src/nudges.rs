//! Nudges for the Home screen: things the books and the GST calendar say need a look.
//!
//! Each nudge is raised by a named rule, never by a model:
//!
//! * the GSTR-1 due date (the GST calendar);
//! * possible duplicate payments (rule D-02, our own rule, described on [`Api::home_nudges`]).
//!
//! A figure or a flag is worked out here, so the screen only words and draws it (rule C4).

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, DrCr, Gstin, LedgerId, Month, Outcome, Paise, Period, Unsupported, VoucherId,
};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, TypeOver, Voucher, VoucherStatus};

use ledgerly_store::Event;

use crate::error::ApiError;
use crate::facade::Api;

/// The day of the month the monthly GSTR-1 falls due, in the month after the tax period.
/// CBIC notification 83/2020-Central Tax of 10 Nov 2020, under section 37 of the CGST Act.
const GSTR1_DUE_DAY: u8 = 11;
/// Two payments are a possible duplicate only when this many days or fewer apart (rule D-02),
/// unless the company set another number (round s32).
const DUPLICATE_WINDOW_DAYS: u16 = 30;
/// The widest window rule D-02 takes, in days (a year, leap day included).
pub const MAX_DUPLICATE_WINDOW: u16 = 366;
/// The setting key of rule D-02's window in days (round s32).
pub const DUPLICATE_WINDOW_KEY: &str = "rule.d02.window_days";
/// The setting key of whether rule D-02 needs the narrations to match (`yes` or `no`).
pub const DUPLICATE_NARRATION_KEY: &str = "rule.d02.match_narration";

/// Rule D-02's own settings (round s32, the comparison's "Adjust rule", mock `home.adjust-rule`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuplicateRule {
    /// Two payments are compared only when this many days or fewer apart (1 to
    /// [`MAX_DUPLICATE_WINDOW`]).
    pub window_days: u16,
    /// Whether the narrations must be the same (and not empty).
    pub match_narration: bool,
}

impl Default for DuplicateRule {
    /// The rule as it was built before it could be adjusted: 30 days, the narration must match.
    fn default() -> Self {
        Self {
            window_days: DUPLICATE_WINDOW_DAYS,
            match_narration: true,
        }
    }
}

/// The GSTR-1 for the return period that is next due.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstr1Due {
    /// The month the return is for.
    pub period: Period,
    /// The day it is due.
    pub due: Date,
    /// How many vouchers of the month are not settled in the return (need correction or do not
    /// agree with themselves), or why that cannot be counted.
    pub needs_correction: Outcome<usize>,
}

/// One payment voucher in a possible duplicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentRef {
    /// The voucher.
    pub id: VoucherId,
    /// Its number, when it has one.
    pub number: Option<String>,
    /// Its date.
    pub date: Date,
    /// `true` when the date is on or before the lock date, so a correction goes in a later month.
    pub locked: bool,
    /// The date the bank cleared the payment, from a bank line a user confirmed against a
    /// statement; `None` when no line of the payment has been matched.
    pub bank_date: Option<Date>,
    /// The statement line (1-based) the payment was last confirmed against, while it still has
    /// its bank date (round s32, the mock's "L03"); `None` when it has no bank date or the date
    /// was not set by a confirmed match.
    pub statement_line: Option<u32>,
}

/// Two payments rule D-02 flags: same ledger, same amount, same narration, close in date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicatePayment {
    /// The earlier payment.
    pub first: PaymentRef,
    /// The later payment.
    pub second: PaymentRef,
    /// Name of the ledger both pay.
    pub ledger: String,
    /// Name of the party both vouchers name, when both name the same one.
    pub payee: Option<String>,
    /// The amount of each.
    pub amount: Paise,
    /// The later payment's narration.
    pub narration: String,
    /// Whether both narrations are the same (trimmed, single-spaced, lower-cased) and not empty:
    /// always so while the rule needs it; a pair flagged with the narration condition off may
    /// differ (round s32).
    pub same_narration: bool,
    /// Whole days from the first to the second.
    pub days_apart: i64,
    /// The rule's settings when the pair was flagged (round s32).
    pub rule: DuplicateRule,
}

/// What the Home screen's nudges are built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeNudges {
    /// The GSTR-1 next due; `None` when the company has no single regular GST registration.
    pub gstr1: Option<Gstr1Due>,
    /// The possible duplicate payments, oldest first.
    pub duplicates: Outcome<Vec<DuplicatePayment>>,
}

/// The monthly GSTR-1 return period that is next due on `today`, and its due date: the earliest
/// month whose due date (the 11th of the month after it, notification 83/2020-CT) is on or after
/// `today`. No holiday shift is applied, and the quarterly (QRMP) dates are not used: the GST
/// screen opens monthly returns only. `None` at the edge of the calendar.
#[must_use]
pub fn gstr1_next_due(today: Date) -> Option<(Period, Date)> {
    let this_month = today.replace_day(1).ok()?;
    let due_this_month = today.replace_day(GSTR1_DUE_DAY).ok()?;
    if today <= due_this_month {
        // The previous month's return is still due (this month's 11th has not passed).
        let last_day = this_month.previous_day()?;
        let first_day = last_day.replace_day(1).ok()?;
        return Some((Period::new(first_day, last_day).ok()?, due_this_month));
    }
    let next_year = if this_month.month() == Month::December {
        this_month.year().checked_add(1)?
    } else {
        this_month.year()
    };
    let next_month = Date::from_calendar_date(next_year, this_month.month().next(), 1).ok()?;
    let period = Period::new(this_month, next_month.previous_day()?).ok()?;
    Some((period, next_month.replace_day(GSTR1_DUE_DAY).ok()?))
}

impl Api {
    /// The Home screen's nudges as of `today`.
    ///
    /// **GSTR-1.** Raised for the monthly return next due ([`gstr1_next_due`]) when the company
    /// has one regular GST registration. No filing record is kept, so a return the user already
    /// filed is still nudged until its due date passes.
    ///
    /// **Rule D-02, possible duplicate payment (our own rule, not taken from any accounting
    /// package).** Two payment vouchers are flagged when all of these hold: both are live
    /// (regular, or post-dated and dated on or before `today`); each has exactly one debit
    /// ledger line; the debit ledger and the amount are the same; the narration is the same once
    /// trimmed, single-spaced and lower-cased, and not empty (unless the company turned this
    /// condition off, [`Api::set_duplicate_rule`]); the dates are 30 days or fewer apart (or the
    /// number of days the company set); and they do not settle different bills (the bill names on the debit lines match,
    /// or neither has any). Among payments with the same ledger, amount and narration, each is
    /// compared with the one before it in date order, so a long run flags neighbouring pairs. A
    /// pair the user marked not a duplicate ([`Api::mark_not_duplicate`]) is skipped.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn home_nudges(&self, today: Date) -> Result<HomeNudges, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => {
                return Ok(HomeNudges {
                    gstr1: None,
                    duplicates: Outcome::Unsupported(u),
                });
            }
        };
        let lock = self.lock_date();
        let rule = self.duplicate_rule()?;
        Ok(HomeNudges {
            gstr1: self.gstr1_due(books, today),
            duplicates: self
                .duplicates_shown(books, duplicate_payments(books, today, lock, rule))?,
        })
    }

    /// Rule D-02's pairs as of `today`, for the Review queue (the same pairs Home raises).
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub(crate) fn duplicate_payments_on(
        &self,
        today: Date,
    ) -> Result<Outcome<Vec<DuplicatePayment>>, ApiError> {
        Ok(match self.cached_books()? {
            Outcome::Value(books) => {
                let rule = self.duplicate_rule()?;
                let found = duplicate_payments(books, today, self.lock_date(), rule);
                self.duplicates_shown(books, found)?
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        })
    }

    /// The pairs of `found` still open, or that they are not shown when the signed-in user's level
    /// has no access to the vouchers of one.
    fn duplicates_shown(
        &self,
        books: &Books,
        found: Outcome<Vec<DuplicatePayment>>,
    ) -> Result<Outcome<Vec<DuplicatePayment>>, ApiError> {
        let found = self.without_dismissed(found)?;
        let Outcome::Value(pairs) = &found else {
            return Ok(found);
        };
        for id in pairs.iter().flat_map(|p| [p.first.id, p.second.id]) {
            let Some(v) = books.vouchers.get(&id) else {
                continue;
            };
            match self.guard_see(crate::security::Facility::VoucherType(v.type_id)) {
                Ok(()) => {}
                Err(ApiError::AccessDenied(why)) => {
                    return Ok(crate::home::not_shown("duplicate payments", &why));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(found)
    }

    /// Records that the pair of payments `first` and `second`, which rule D-02 flags as of
    /// `today`, is not a duplicate. The rule skips the pair from then on, on Home and in the
    /// Review queue, and after the company file is opened again; the vouchers are unchanged and
    /// the audit trail lists the decision. This is the mock's Alt+D, "Not a duplicate"
    /// (`design/mock-v2/index.html`, `home.nudge-open`).
    ///
    /// A pair the rule does not flag as of `today` is not recorded: the answer says why.
    ///
    /// # Errors
    /// - [`ApiError::Stale`] after a saved change whose reload failed.
    /// - [`ApiError::Store`] when the decision cannot be committed.
    pub fn mark_not_duplicate(
        &mut self,
        first: VoucherId,
        second: VoucherId,
        today: Date,
    ) -> Result<Outcome<()>, ApiError> {
        let flagged = match self.duplicate_payments_on(today)? {
            Outcome::Value(pairs) => pairs
                .iter()
                .any(|p| p.first.id == first && p.second.id == second),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !flagged {
            return Ok(Outcome::Unsupported(Unsupported {
                what: "not a duplicate".to_owned(),
                reason: format!(
                    "rule D-02 does not flag vouchers {} and {} as of {today}, so there is \
                     nothing to answer",
                    first.0, second.0
                ),
            }));
        }
        let actor = self.actor().clone();
        self.commit_as(&[Event::DuplicateDismissed { first, second }], &actor)?;
        Ok(Outcome::Value(()))
    }

    /// Rule D-02's settings: the stored ones, or [`DuplicateRule::default`] for what was never
    /// stored.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the audit log cannot be read; [`ApiError::RuleSetting`] when a
    /// stored value is not one the rule takes.
    pub fn duplicate_rule(&self) -> Result<DuplicateRule, ApiError> {
        let mut rule = DuplicateRule::default();
        if let Some(text) = self.setting(DUPLICATE_WINDOW_KEY)? {
            rule.window_days = text
                .parse::<u16>()
                .ok()
                .filter(|d| (1..=MAX_DUPLICATE_WINDOW).contains(d))
                .ok_or_else(|| window_refused(text.clone()))?;
        }
        if let Some(text) = self.setting(DUPLICATE_NARRATION_KEY)? {
            rule.match_narration = match text.as_str() {
                "yes" => true,
                "no" => false,
                _ => {
                    return Err(ApiError::RuleSetting {
                        key: DUPLICATE_NARRATION_KEY,
                        value: text.clone(),
                        reason: "it is yes or no".to_owned(),
                    });
                }
            };
        }
        Ok(rule)
    }

    /// Stores rule D-02's settings, each changed value as one audited setting change. Pairs
    /// marked not a duplicate stay skipped.
    ///
    /// # Errors
    /// [`ApiError::RuleSetting`] when the window is not 1 to [`MAX_DUPLICATE_WINDOW`] days
    /// (nothing is stored); [`ApiError::Store`] when the change cannot be written.
    pub fn set_duplicate_rule(&mut self, rule: &DuplicateRule) -> Result<(), ApiError> {
        if !(1..=MAX_DUPLICATE_WINDOW).contains(&rule.window_days) {
            return Err(window_refused(rule.window_days.to_string()));
        }
        self.change_setting(DUPLICATE_WINDOW_KEY, &rule.window_days.to_string())?;
        self.change_setting(
            DUPLICATE_NARRATION_KEY,
            if rule.match_narration { "yes" } else { "no" },
        )?;
        Ok(())
    }

    /// `found` without the pairs the user marked not a duplicate, each payment with the statement
    /// line it was confirmed against.
    fn without_dismissed(
        &self,
        found: Outcome<Vec<DuplicatePayment>>,
    ) -> Result<Outcome<Vec<DuplicatePayment>>, ApiError> {
        let Outcome::Value(mut pairs) = found else {
            return Ok(found);
        };
        let records = self.journal()?;
        let dismissed: BTreeSet<(VoucherId, VoucherId)> = records
            .iter()
            .filter_map(|r| {
                if let Event::DuplicateDismissed { first, second } = &r.event {
                    Some((*first, *second))
                } else {
                    None
                }
            })
            .collect();
        pairs.retain(|p| !dismissed.contains(&(p.first.id, p.second.id)));
        // The last confirmed match of each voucher names its statement line.
        let mut lines: BTreeMap<VoucherId, u32> = BTreeMap::new();
        for m in crate::bank_ai::live_matches(records.iter().map(|r| &r.event)) {
            if let Some(line) = m.statement_lines.first() {
                for id in &m.vouchers {
                    lines.insert(*id, *line);
                }
            }
        }
        for p in &mut pairs {
            for payment in [&mut p.first, &mut p.second] {
                if payment.bank_date.is_some() {
                    payment.statement_line = lines.get(&payment.id).copied();
                }
            }
        }
        Ok(Outcome::Value(pairs))
    }

    /// The GSTR-1 nudge, when the company has a regular registration with GST on. For several
    /// GSTINs it counts what is left to fix in the return of each (round s110).
    fn gstr1_due(&self, books: &Books, today: Date) -> Option<Gstr1Due> {
        let (period, due) = gstr1_next_due(today)?;
        let gstins = regular_gstins(books, period);
        let (first, rest) = gstins.split_first()?;
        let mut needs_correction = self.left_to_fix(first, period);
        for gstin in rest {
            needs_correction = match (needs_correction, self.left_to_fix(gstin, period)) {
                (Outcome::Value(a), Outcome::Value(b)) => Outcome::Value(a.saturating_add(b)),
                (Outcome::Unsupported(u), _) | (Outcome::Value(_), Outcome::Unsupported(u)) => {
                    Outcome::Unsupported(u)
                }
            };
        }
        Some(Gstr1Due {
            period,
            due,
            needs_correction,
        })
    }

    /// How many vouchers and advances of the GSTR-1 of `gstin` are left to fix.
    fn left_to_fix(&self, gstin: &Gstin, period: Period) -> Outcome<usize> {
        match self.gstr1(gstin, period) {
            Ok(Outcome::Value(ret)) => {
                let held = |voucher| {
                    ret.buckets
                        .iter()
                        .any(|b| b.voucher == voucher && unsettled(b.bucket))
                };
                let buckets = ret.buckets.iter().filter(|b| unsettled(b.bucket)).count();
                // An advance entry that is not a held voucher (an invoice set against an advance
                // that cannot be worked out) is also left to fix.
                let advances = ret
                    .advances
                    .issues
                    .iter()
                    .filter(|i| !held(i.voucher))
                    .count();
                // A credit note that takes a Table 14 row below zero is left to fix too.
                let operator_rows = ret
                    .ecommerce
                    .issues
                    .iter()
                    .filter(|i| !held(i.voucher))
                    .count();
                Outcome::Value(
                    buckets
                        .saturating_add(advances)
                        .saturating_add(operator_rows),
                )
            }
            Ok(Outcome::Unsupported(u)) => Outcome::Unsupported(u),
            Err(e) => Outcome::Unsupported(Unsupported {
                what: "GSTR-1".to_owned(),
                reason: format!("the return could not be worked out: {e}"),
            }),
        }
    }
}

/// `true` when the voucher is not settled in the return.
fn unsettled(bucket: Bucket) -> bool {
    match bucket {
        Bucket::Ready | Bucket::NotRelevant => false,
        Bucket::Mismatch | Bucket::NeedsCorrection => true,
    }
}

/// The GSTIN of the company's one registration, when GST is on, there is exactly one and it is not
/// composition over the whole of `period`. A period with a change inside is given, so that the
/// return's own refusal, which names the date, is shown.
pub(crate) fn single_regular_gstin(books: &Books, period: Period) -> Option<Gstin> {
    match books.company.registrations.as_slice() {
        [_] => regular_gstins(books, period).pop(),
        [] | [_, _, ..] => None,
    }
}

/// The company's GSTINs that are not composition over the whole of `period`, when GST is on.
fn regular_gstins(books: &Books, period: Period) -> Vec<Gstin> {
    if !books.company.features.gst {
        return Vec::new();
    }
    let all = books.company.registrations.iter();
    all.filter(|r| r.type_over(period) != TypeOver::Composition)
        .map(|r| r.gstin.clone())
        .collect()
}

/// The refusal of a window that is not 1 to [`MAX_DUPLICATE_WINDOW`] days.
fn window_refused(value: String) -> ApiError {
    ApiError::RuleSetting {
        key: DUPLICATE_WINDOW_KEY,
        value,
        reason: format!("the days apart must be from 1 to {MAX_DUPLICATE_WINDOW}"),
    }
}

/// What rule D-02 matches on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    ledger: LedgerId,
    amount: i64,
    narration: String,
}

/// One live payment, ready to compare.
struct Candidate<'a> {
    voucher: &'a Voucher,
    bills: BTreeSet<&'a str>,
}

/// The bills a payment's debit settles or opens (new and against references; advances and on
/// account are not bills).
fn bill_names(debit: &ledgerly_model::LedgerLine) -> BTreeSet<&str> {
    debit
        .bills
        .iter()
        .filter(|b| match b.kind {
            BillRefKind::New | BillRefKind::Against => true,
            BillRefKind::Advance | BillRefKind::OnAccount => false,
        })
        .map(|b| b.name.as_str())
        .collect()
}

/// Rule D-02 over `books` (see [`Api::home_nudges`]).
fn duplicate_payments(
    books: &Books,
    today: Date,
    lock: Option<Date>,
    rule: DuplicateRule,
) -> Outcome<Vec<DuplicatePayment>> {
    let mut groups: BTreeMap<Key, Vec<Candidate<'_>>> = BTreeMap::new();
    for voucher in books.vouchers.values() {
        let is_payment = books
            .masters
            .voucher_types
            .get(&voucher.type_id)
            .is_some_and(|t| t.base == BaseVoucherKind::Payment);
        if !is_payment || !live(voucher, today) {
            continue;
        }
        let mut debits = voucher
            .ledger_lines
            .iter()
            .filter(|l| l.amount.side == DrCr::Dr);
        let (Some(debit), None) = (debits.next(), debits.next()) else {
            continue;
        };
        // Without the narration condition every narration is the same key.
        let narration = if rule.match_narration {
            normalise(&voucher.narration)
        } else {
            String::new()
        };
        if rule.match_narration && narration.is_empty() {
            continue;
        }
        let key = Key {
            ledger: debit.ledger,
            amount: debit.amount.amount.get(),
            narration,
        };
        let bills = bill_names(debit);
        groups
            .entry(key)
            .or_default()
            .push(Candidate { voucher, bills });
    }
    let mut found = Vec::new();
    for (key, mut group) in groups {
        group.sort_by_key(|c| (c.voucher.date, c.voucher.id));
        let Some(ledger) = books.masters.ledgers.get(&key.ledger) else {
            return Outcome::unsupported(
                "possible duplicate payments (rule D-02)",
                format!("ledger {} is not in the books", key.ledger.0),
            );
        };
        for pair in group.windows(2) {
            let [a, b] = pair else { continue };
            let days_apart = (b.voucher.date - a.voucher.date).whole_days();
            if days_apart > i64::from(rule.window_days) || a.bills != b.bills {
                continue;
            }
            let payee = match (a.voucher.party, b.voucher.party) {
                (Some(x), Some(y)) if x == y => {
                    books.masters.ledgers.get(&x).map(|l| l.name.clone())
                }
                _ => None,
            };
            found.push(DuplicatePayment {
                first: payment_ref(a.voucher, lock),
                second: payment_ref(b.voucher, lock),
                ledger: ledger.name.clone(),
                payee,
                amount: Paise::new(key.amount),
                narration: b.voucher.narration.trim().to_owned(),
                same_narration: {
                    let n = normalise(&a.voucher.narration);
                    !n.is_empty() && n == normalise(&b.voucher.narration)
                },
                days_apart,
                rule,
            });
        }
    }
    found.sort_by_key(|d| (d.second.date, d.second.id));
    Outcome::Value(found)
}

/// Regular vouchers, and post-dated ones dated on or before `today`.
fn live(voucher: &Voucher, today: Date) -> bool {
    match voucher.status {
        VoucherStatus::Regular => true,
        VoucherStatus::PostDated => voucher.date <= today,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// Trimmed, single-spaced and lower-cased.
fn normalise(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn payment_ref(voucher: &Voucher, lock: Option<Date>) -> PaymentRef {
    PaymentRef {
        id: voucher.id,
        number: voucher.number.as_deref().map(str::to_owned),
        date: voucher.date,
        locked: lock.is_some_and(|lock| voucher.date <= lock),
        bank_date: voucher
            .ledger_lines
            .iter()
            .filter(|l| l.amount.side == DrCr::Cr)
            .find_map(|l| l.rare.bank.as_ref().and_then(|b| b.bank_date)),
        statement_line: None,
    }
}
