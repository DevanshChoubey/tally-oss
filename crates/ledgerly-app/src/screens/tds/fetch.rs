//! What the TDS screen asks the engine, run on the worker. Every figure comes from
//! `ledgerly_api::Api`'s TDS calls; this module only gathers them and the names the screen shows.

use std::collections::BTreeMap;

use ledgerly_api::ApiError;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::{DepositDetails, LateDeposit};
use ledgerly_api::tds::masters::{
    DeductorDetails, ReceiptCollection, TcsLedgerRole, TcsRoleChoice, TcsSurchargeAnswer,
    TdsLedgerRole, TdsRoleChoice,
};
use ledgerly_api::tds::payment::{ChallanDetails, PendingDeduction, StatPayment};
use ledgerly_api::tds::reports::{Outstandings, ReturnData};
use ledgerly_api::tds::rules::{
    DeducteeType, NonResidentAnswers, PayeeAge, Regime, TcsNature, TdsNature, regime_for,
};
use ledgerly_api::tds::statement::{StatementFile, StatementOptions};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, FinancialYear, LedgerId, Outcome, Paise, VoucherId};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{ReservedGroup, Voucher};
use time::Month;

use crate::screens::wire::unsupported_text;
use crate::shell::stand::draft_on_newest;
use crate::shell::submit::{save_opened, save_opened_as};

/// The first list of the role form: what the ledger is for the tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleKind {
    /// No role.
    None,
    /// A deductee (TDS) or a buyer (TCS).
    Party,
    /// An expense ledger with a nature of payment (TDS), or a sales ledger with a nature of goods
    /// (TCS).
    Nature,
    /// A duty ledger.
    Duty,
}

impl RoleKind {
    /// The kinds, in list order.
    pub const ALL: [RoleKind; 4] = [
        RoleKind::None,
        RoleKind::Party,
        RoleKind::Nature,
        RoleKind::Duty,
    ];
}

/// The age list of the role form, for a TDS deductee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeKind {
    /// Nothing recorded.
    NotRecorded,
    /// A date of birth, typed in the form's date field.
    BornOn,
    /// Not an individual.
    NotAnIndividual,
}

impl AgeKind {
    /// The kinds, in list order.
    pub const ALL: [AgeKind; 3] = [
        AgeKind::NotRecorded,
        AgeKind::BornOn,
        AgeKind::NotAnIndividual,
    ];

    /// The translation key of the kind's name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            AgeKind::NotRecorded => "tds.role.age_unrecorded",
            AgeKind::BornOn => "tds.role.age_born",
            AgeKind::NotAnIndividual => "tds.role.age_not_individual",
        }
    }
}

/// What the role form shows for a ledger: the kind, and the choice of each second list (kept
/// while the kind changes, so going back to a kind finds its choice again).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RolePick {
    /// What the ledger is.
    pub kind: RoleKind,
    /// The deductee or buyer type.
    pub party: DeducteeType,
    /// The nature, by its place in the rule pack's list.
    pub nature: usize,
    /// The duty ledger's nature: 0 for any, else one more than its place in the list.
    pub duty: usize,
    /// How many lower-deduction or lower-collection certificates the ledger has; they are kept.
    pub certificates: usize,
    /// A TDS deductee's recorded age.
    pub age: PayeeAge,
    /// Whether a TCS buyer's receipts collect TCS on the sale of goods.
    pub sale_of_goods: ReceiptCollection,
    /// Whether the deductee (s.206AB) or buyer (s.206CCA) was a specified person in 2024-25,
    /// the one year either section applies to; `None` when not answered.
    pub non_filer: Option<bool>,
    /// Whether the deductee (s.206AB) or buyer (s.206CCA) was a specified person in 2023-24;
    /// `None` when not answered.
    pub non_filer_2023_24: Option<bool>,
    /// Whether a TDS deductee's transporter's declaration is held for the financial year the form
    /// names (the one the report date is in); other years are not shown and are kept.
    pub transporter: bool,
    /// A TDS deductee's answers for a sum to a party outside India (s.195).
    pub non_resident: NonResidentAnswers,
    /// A TCS buyer's surcharge answer for the financial year the form names (the one the
    /// report date is in), read only for a buyer whose address is outside India; `None` when not
    /// answered. The answers of other years are not shown and are kept.
    pub tcs_surcharge: Option<TcsSurchargeAnswer>,
    /// Whether a TCS buyer outside India has a permanent establishment in India (not tied to
    /// a year); `None` when not answered.
    pub permanent_establishment: Option<bool>,
}

/// The one financial year, by its first calendar year, whose specified-person answer the role
/// form asks: the rule pack starts on 1-4-2024 and s.206AB and s.206CCA were omitted w.e.f.
/// 1-4-2025.
pub(super) const NON_FILER_YEAR: i32 = 2024;

/// The earlier financial year, by its first calendar year, whose s.206AB or s.206CCA answer the
/// role form asks: TDS on payments to residents and TCS are built from 1-4-2023.
pub(super) const NON_FILER_YEAR_2023_24: i32 = 2023;

/// The financial year `today` is in, by its first calendar year: the year the role form names
/// for a TCS buyer's surcharge answer, in its label, when it opens and when it saves.
pub(super) fn year_of(today: Date) -> i32 {
    if u8::from(today.month()) >= 4 {
        today.year()
    } else {
        today.year() - 1
    }
}

/// The name of the financial year starting in `year`, such as `2026-27`.
pub(super) fn year_label(year: i32) -> String {
    FinancialYear::april(year).map_or_else(|_| year.to_string(), FinancialYear::label)
}

impl RolePick {
    fn without_certificates(self) -> Self {
        Self {
            certificates: 0,
            ..self
        }
    }

    fn none() -> Self {
        Self {
            kind: RoleKind::None,
            party: DeducteeType::Firm,
            nature: 0,
            duty: 0,
            certificates: 0,
            age: PayeeAge::NotRecorded,
            sale_of_goods: ReceiptCollection::NotApplicable,
            non_filer: None,
            transporter: false,
            non_filer_2023_24: None,
            non_resident: NonResidentAnswers::default(),
            tcs_surcharge: None,
            permanent_establishment: None,
        }
    }
}

/// One ledger, with its TDS or TCS role when it has one, as the details tab lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    /// The ledger.
    pub id: LedgerId,
    /// The ledger's name.
    pub ledger: String,
    /// The translation key of the role; `None` when it has no role.
    pub role: Option<&'static str>,
    /// The deductee type or nature, in the rule pack's words.
    pub kind: String,
    /// The role as the role form opens on it.
    pub pick: RolePick,
}

/// What a stat payment is for: the period of the deductions, the bank and the payment date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayRequest {
    /// First day of the deductions paid for.
    pub from: Date,
    /// Last day of the deductions paid for.
    pub to: Date,
    /// The bank credited.
    pub bank: LedgerId,
    /// The payment date.
    pub date: Date,
    /// How the payment leaves the bank (round s32).
    pub instrument: ledgerly_api::PaymentInstrument,
    /// What the challan deposits beside the tax (round s110).
    pub deposit: Option<DepositDetails>,
}

impl PayRequest {
    /// The ledger paid from, with its instrument.
    #[must_use]
    pub fn paid_from(&self) -> ledgerly_api::PaidFrom {
        ledgerly_api::PaidFrom::bank(self.bank, self.instrument.clone())
    }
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
    /// The tax year and quarter `ret` and `abroad_ret` are for.
    pub quarter: (i32, u8),
    /// The return of the quarter chosen: at first the last that ended before the report date.
    pub ret: Outcome<ReturnData>,
    /// TDS: the same quarter's Form 27Q (Form 144) rows, sums to non-residents; `None` for TCS.
    pub abroad_ret: Option<Outcome<ReturnData>>,
    /// Every ledger, by name, with its role.
    pub roles: Vec<RoleRow>,
    /// The stat payments of the tax, with their challans, in date order.
    pub payments: Outcome<Vec<StatPayment>>,
    /// Bank ledgers a payment can come from.
    pub banks: Vec<(LedgerId, String)>,
    /// Deductions with tax still to pay, in date order.
    pub pending: Outcome<Vec<PendingDeduction>>,
    /// The stat payment the engine drafts for `request`, not posted.
    pub draft: Option<Outcome<Voucher>>,
    /// What `draft` comes to in interest when it is dated after a due date.
    pub draft_late: Option<LateDeposit>,
    /// The same for each stat payment that is late.
    pub late: BTreeMap<VoucherId, LateDeposit>,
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

/// The tax year and quarter (1 to 4) `today` is in: April to June is 1.
#[must_use]
pub fn running_quarter(today: Date) -> (i32, u8) {
    let month = u8::from(today.month());
    let year = if month >= 4 {
        today.year()
    } else {
        today.year() - 1
    };
    (year, (month + 8) % 12 / 3 + 1)
}

/// The quarter before `(year, quarter)`.
#[must_use]
pub fn quarter_before((year, quarter): (i32, u8)) -> (i32, u8) {
    match quarter {
        0 | 1 => (year - 1, 4),
        q => (year, q - 1),
    }
}

/// The quarter after `(year, quarter)`.
#[must_use]
pub fn quarter_after((year, quarter): (i32, u8)) -> (i32, u8) {
    match quarter {
        0..=3 => (year, quarter + 1),
        4.. => (year + 1, 1),
    }
}

/// The tax year and quarter (1 to 4) of the last quarter that ended before `today`.
#[must_use]
pub fn last_quarter(today: Date) -> (i32, u8) {
    quarter_before(running_quarter(today))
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

fn place<T: PartialEq>(all: &[T], item: &T) -> usize {
    all.iter().position(|x| x == item).unwrap_or(0)
}

fn tds_role(role: &TdsLedgerRole) -> (&'static str, String, RolePick) {
    let mut pick = RolePick::none();
    match role {
        TdsLedgerRole::Deductee {
            deductee,
            certificates,
            age,
            non_filer_years,
            non_resident,
        } => {
            pick.kind = RoleKind::Party;
            pick.age = *age;
            pick.non_resident = *non_resident;
            pick.non_filer = non_filer_years.get(&NON_FILER_YEAR).copied();
            pick.non_filer_2023_24 = non_filer_years.get(&NON_FILER_YEAR_2023_24).copied();
            pick.party = *deductee;
            pick.certificates = certificates.len();
            ("tds.role.deductee", deductee.label().into(), pick)
        }
        TdsLedgerRole::Expense { nature } => {
            pick.kind = RoleKind::Nature;
            pick.nature = place(&TdsNature::ALL, nature);
            ("tds.role.expense", crate::i18n::lit(nature.label()), pick)
        }
        TdsLedgerRole::Duty { nature } => {
            pick.kind = RoleKind::Duty;
            pick.duty = nature.map_or(0, |n| place(&TdsNature::ALL, &n).saturating_add(1));
            (
                "tds.role.duty",
                nature.map_or_else(
                    || crate::i18n::current().t("tds.any_nature"),
                    |n| crate::i18n::lit(n.label()),
                ),
                pick,
            )
        }
    }
}

fn tcs_role(role: &TcsLedgerRole) -> (&'static str, String, RolePick) {
    let mut pick = RolePick::none();
    match role {
        TcsLedgerRole::Buyer {
            buyer,
            certificates,
            sale_of_goods,
            non_filer_years,
            ..
        } => {
            pick.kind = RoleKind::Party;
            pick.sale_of_goods = *sale_of_goods;
            pick.non_filer = non_filer_years.get(&NON_FILER_YEAR).copied();
            pick.non_filer_2023_24 = non_filer_years.get(&NON_FILER_YEAR_2023_24).copied();
            pick.party = *buyer;
            pick.certificates = certificates.len();
            ("tds.role.buyer", buyer.label().into(), pick)
        }
        TcsLedgerRole::Goods { nature } => {
            pick.kind = RoleKind::Nature;
            pick.nature = place(&TcsNature::ALL, nature);
            ("tds.role.goods", nature.label().into(), pick)
        }
        TcsLedgerRole::Duty { nature } => {
            pick.kind = RoleKind::Duty;
            pick.duty = nature.map_or(0, |n| place(&TcsNature::ALL, &n).saturating_add(1));
            (
                "tds.role.tcs_duty",
                nature.map_or_else(
                    || crate::i18n::current().t("tds.any_nature"),
                    |n| n.label().into(),
                ),
                pick,
            )
        }
    }
}

/// The role of each ledger that has one: its name, its words and what the form shows.
type FoundRoles = BTreeMap<LedgerId, (&'static str, String, RolePick)>;

/// Every role of `tax`, with the answers for the financial year starting in `year`.
fn found_roles(api: &Api, tax: TaxKind, year: i32) -> Result<FoundRoles, ApiError> {
    Ok(match tax {
        TaxKind::Tds => {
            let transporters = api.tds_transporters()?;
            api.tds_ledger_roles()?
                .iter()
                .map(|(id, r)| {
                    let (role, kind, mut pick) = tds_role(r);
                    pick.transporter = transporters
                        .get(id)
                        .is_some_and(|years| years.contains(&year));
                    (*id, (role, kind, pick))
                })
                .collect()
        }
        TaxKind::Tcs => {
            let surcharge = api.tcs_surcharge_answers()?;
            let establishments = api.tcs_permanent_establishments()?;
            api.tcs_ledger_roles()?
                .iter()
                .map(|(id, r)| {
                    let (role, kind, mut pick) = tcs_role(r);
                    pick.tcs_surcharge = surcharge
                        .get(id)
                        .and_then(|years| years.get(&year))
                        .copied();
                    pick.permanent_establishment = establishments.get(id).copied();
                    (*id, (role, kind, pick))
                })
                .collect()
        }
    })
}

/// What the role form shows for `ledger` now. The certificates are not the form's to change, so
/// they are left out.
fn pick_now(api: &Api, tax: TaxKind, ledger: LedgerId, year: i32) -> Result<RolePick, ApiError> {
    Ok(found_roles(api, tax, year)?
        .remove(&ledger)
        .map_or_else(RolePick::none, |(_, _, pick)| pick.without_certificates()))
}

/// Every ledger by name, with its role for `tax`.
fn roles(
    api: &Api,
    tax: TaxKind,
    names: &BTreeMap<LedgerId, String>,
    year: i32,
) -> Result<Vec<RoleRow>, String> {
    let mut found = found_roles(api, tax, year).map_err(|e| e.to_string())?;
    let mut rows: Vec<RoleRow> = names
        .iter()
        .map(|(id, name)| match found.remove(id) {
            Some((role, kind, pick)) => RoleRow {
                id: *id,
                ledger: name.clone(),
                role: Some(role),
                kind,
                pick,
            },
            None => RoleRow {
                id: *id,
                ledger: name.clone(),
                role: None,
                kind: String::new(),
                pick: RolePick::none(),
            },
        })
        .collect();
    // A role on a ledger that is no longer in the masters is still listed, by its id.
    rows.extend(found.into_iter().map(|(id, (role, kind, pick))| RoleRow {
        id,
        ledger: id.0.to_string(),
        role: Some(role),
        kind,
        pick,
    }));
    rows.sort_by(|a, b| a.ledger.cmp(&b.ledger).then(a.id.cmp(&b.id)));
    Ok(rows)
}

/// Reads everything the screen shows for `tax` on `today`, with the stat payment drafted for
/// `request` when one is given.
pub(super) fn fetch(
    api: &Api,
    tax: TaxKind,
    today: Date,
    quarter: (i32, u8),
    request: Option<PayRequest>,
) -> TdsFeed {
    match gather(api, tax, today, quarter, request) {
        Ok(feed) => feed,
        Err(text) => TdsFeed::Failed(text),
    }
}

/// What the draft and each stat payment come to in interest, where they are late.
#[allow(
    clippy::type_complexity,
    reason = "the two fields of TdsData it fills, side by side"
)]
fn late_payments(
    api: &Api,
    draft: Option<&Outcome<Voucher>>,
    payments: &Outcome<Vec<StatPayment>>,
) -> Result<(Option<LateDeposit>, BTreeMap<VoucherId, LateDeposit>), String> {
    let draft_late = match draft {
        Some(Outcome::Value(v)) => api.late_deposit_of_draft(v).map_err(|e| e.to_string())?,
        Some(Outcome::Unsupported(_)) | None => None,
    };
    let mut late = BTreeMap::new();
    if let Outcome::Value(list) = payments {
        for p in list {
            if let Outcome::Value(Some(l)) =
                api.late_deposit(p.payment).map_err(|e| e.to_string())?
            {
                late.insert(p.payment, l);
            }
        }
    }
    Ok((draft_late, late))
}

#[allow(
    clippy::too_many_lines,
    reason = "one call for each part of the screen"
)]
fn gather(
    api: &Api,
    tax: TaxKind,
    today: Date,
    (year, quarter): (i32, u8),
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
        .filter_map(|v| v.number.as_deref().map(|n| (v.id, n.to_owned())))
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
    let draft = match &request {
        Some(r) => Some(
            api.stat_payment_draft_with(
                tax,
                (r.from, r.to),
                &r.paid_from(),
                r.date,
                VoucherId(0),
                r.deposit.clone(),
            )
            .map_err(|e| e.to_string())?,
        ),
        None => None,
    };
    let payments = api.stat_payments(tax).map_err(|e| e.to_string())?;
    let (draft_late, late) = late_payments(api, draft.as_ref(), &payments)?;
    Ok(TdsFeed::Ready(Box::new(TdsData {
        tax,
        company,
        details,
        regime: regime_for(today),
        as_of: today,
        outstandings: api
            .tds_outstandings(tax, today)
            .map_err(|e| e.to_string())?,
        quarter: (year, quarter),
        ret: api
            .quarterly_return(tax, year, quarter)
            .map_err(|e| e.to_string())?,
        abroad_ret: match tax {
            TaxKind::Tds => Some(
                api.non_resident_return(year, quarter)
                    .map_err(|e| e.to_string())?,
            ),
            TaxKind::Tcs => None,
        },
        roles: roles(api, tax, &names, year_of(today))?,
        payments,
        banks,
        pending: api.pending_deductions(tax).map_err(|e| e.to_string())?,
        draft,
        draft_late,
        late,
        request,
        names,
        numbers,
        other_enabled,
    })))
}

/// The stat payment for `request`. Its id is 0, so the engine numbers it when it is posted: only
/// the engine knows which deleted voucher's id is still taken (round s110).
fn drafted(api: &Api, tax: TaxKind, request: &PayRequest) -> Result<Voucher, String> {
    match api
        .stat_payment_draft_with(
            tax,
            (request.from, request.to),
            &request.paid_from(),
            request.date,
            VoucherId(0),
            request.deposit.clone(),
        )
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
    }
}

/// Posts the stat payment for `request`, drafted again on the newest books, and, when given, fills
/// its challan; nothing is posted when it is not the payment `shown` any more (round s110).
/// Returns the posted voucher's number and the amount credited to the bank, or why nothing was
/// posted.
pub(super) fn post_payment(
    api: &mut Api,
    tax: TaxKind,
    request: &PayRequest,
    challan: Option<&ChallanInput>,
    shown: Option<&Voucher>,
) -> Result<(String, Paise), String> {
    let draft = draft_on_newest(api, shown, |api| drafted(api, tax, request))?;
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
        .as_deref()
        .map_or_else(crate::ui::format::no_number, str::to_owned);
    let paid = posted
        .ledger_lines
        .iter()
        .find(|l| l.ledger == request.bank)
        .map(|l| l.amount.amount)
        .ok_or_else(|| format!("{number} was posted without a line on the bank"))?;
    Ok((number, paid))
}

/// Saves the deductor details; `Err` holds why they were refused.
/// The statement file of quarter `quarter` of the year starting in April of `year` (with
/// `abroad`, the Form 27Q or Form 144 file of sums to non-residents), or why the engine wrote
/// none: its reason, as it gave it.
pub(super) fn statement(
    api: &Api,
    tax: TaxKind,
    year: i32,
    quarter: u8,
    abroad: bool,
    options: &StatementOptions,
) -> Result<StatementFile, String> {
    let file = if abroad {
        api.non_resident_statement_file(year, quarter, options)
    } else {
        api.statement_file(tax, year, quarter, options)
    };
    match file.map_err(|e| e.to_string())? {
        Outcome::Value(file) => Ok(file),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// Stores the workings of the vouchers dated in `from..=to` that were saved without one, and says
/// how many, naming those whose tax is not as worked out.
pub(super) fn record_unworked(
    api: &mut Api,
    tr: &crate::i18n::Tr,
    from: ledgerly_core::Date,
    to: ledgerly_core::Date,
) -> Result<String, String> {
    match api
        .record_unworked_tax(from, to)
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(found) => {
            if !found.recorded.is_empty() {
                crate::shell::submit::note_changed();
            }
            let count = found.recorded.len().to_string();
            let mut text = tr.tf("tds.imported.stored", &[("count", &count)]);
            for v in &found.differing {
                let date = crate::ui::format::date(v.date);
                let line = tr.tf(
                    "tds.imported.differs",
                    &[
                        ("number", v.number.as_str()),
                        ("date", date.as_str()),
                        ("reason", v.reason.trim_end_matches('.')),
                    ],
                );
                text.push(' ');
                text.push_str(&line);
            }
            Ok(text)
        }
        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
    }
}

pub(super) fn save_details(
    api: &mut Api,
    tax: TaxKind,
    opened: Option<&DeductorDetails>,
    details: &DeductorDetails,
) -> Result<(), String> {
    match save_opened(
        api,
        "tds.tab.details",
        &opened.cloned(),
        |api| api.deductor_details(tax),
        |api| api.set_deductor_details(tax, Some(details)),
    )? {
        Outcome::Value(()) => {
            crate::shell::submit::note_changed();
            Ok(())
        }
        Outcome::Unsupported(u) => Err(unsupported_text(&u)),
    }
}

/// The role `pick` stands for, or `None` when a list's choice is out of its list.
fn tds_choice(pick: RolePick) -> Option<TdsRoleChoice> {
    Some(match pick.kind {
        RoleKind::None => TdsRoleChoice::NotApplicable,
        RoleKind::Party => TdsRoleChoice::Deductee(pick.party),
        RoleKind::Nature => TdsRoleChoice::Expense(*TdsNature::ALL.get(pick.nature)?),
        RoleKind::Duty => TdsRoleChoice::Duty(match pick.duty {
            0 => None,
            n => Some(*TdsNature::ALL.get(n.checked_sub(1)?)?),
        }),
    })
}

/// As [`tds_choice`], for TCS.
fn tcs_choice(pick: RolePick) -> Option<TcsRoleChoice> {
    Some(match pick.kind {
        RoleKind::None => TcsRoleChoice::NotApplicable,
        RoleKind::Party => TcsRoleChoice::Buyer(pick.party),
        RoleKind::Nature => TcsRoleChoice::Goods(*TcsNature::ALL.get(pick.nature)?),
        RoleKind::Duty => TcsRoleChoice::Duty(match pick.duty {
            0 => None,
            n => Some(*TcsNature::ALL.get(n.checked_sub(1)?)?),
        }),
    })
}

/// Why a role was not wholly saved, and whether part of it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SaveFailure {
    /// The engine's reason, as it gave it.
    pub reason: String,
    /// The role as it is stored when it is already changed and only the answers after it were
    /// refused: the next save from the form is over this one.
    pub kept: Option<RolePick>,
}

/// The ledger the role form is on and the financial year of its yearly answers, by its first
/// calendar year.
#[derive(Debug, Clone, Copy)]
pub(super) struct RoleOf {
    pub tax: TaxKind,
    pub ledger: LedgerId,
    pub year: i32,
}

/// Saves a ledger's role as the role form chose it, only while it is still the one the form
/// `opened`; the engine keeps its certificates. `age`,
/// for a TDS deductee, is recorded after the role. `year` is the financial year a TCS buyer's
/// surcharge answer is for.
///
/// Each call commits on its own. The role goes first: when it is refused nothing is saved. Once
/// it is saved the books have changed, so the shell is told at once, and a later refusal reports
/// `kept` so the screen can say the role is saved and the answer is not.
pub(super) fn save_role(
    api: &mut Api,
    of: RoleOf,
    name: &str,
    opened: RolePick,
    pick: RolePick,
    age: Option<PayeeAge>,
) -> Result<(), SaveFailure> {
    let RoleOf { tax, ledger, year } = of;
    let nothing = |reason: String| SaveFailure { reason, kept: None };
    let no_nature = || nothing("no such nature".to_owned());
    let tds = tds_choice(pick);
    let tcs = tcs_choice(pick);
    let first = save_opened_as(
        api,
        name,
        &opened.without_certificates(),
        |api| pick_now(api, tax, ledger, year),
        |api| {
            Ok(match tax {
                TaxKind::Tds => match tds {
                    Some(choice) => Some(api.alter_tds_ledger_role(ledger, choice)?),
                    None => None,
                },
                TaxKind::Tcs => match tcs {
                    Some(choice) => Some(api.alter_tcs_ledger_role(ledger, choice)?),
                    None => None,
                },
            })
        },
    )
    .map_err(nothing)?
    .ok_or_else(no_nature)?;
    if let Outcome::Unsupported(u) = first {
        return Err(nothing(unsupported_text(&u)));
    }
    crate::shell::submit::note_changed();
    let reason = match save_answers(api, tax, ledger, pick, age, year) {
        Ok(Outcome::Value(())) => return Ok(()),
        Ok(Outcome::Unsupported(u)) => unsupported_text(&u),
        Err(e) => e.to_string(),
    };
    Err(SaveFailure {
        reason,
        kept: Some(pick_now(api, tax, ledger, year).unwrap_or(pick)),
    })
}

/// The answers the role form keeps beside the role, saved one after another; the first refusal
/// ends the run and is returned.
fn save_answers(
    api: &mut Api,
    tax: TaxKind,
    ledger: LedgerId,
    pick: RolePick,
    age: Option<PayeeAge>,
    year: i32,
) -> Result<Outcome<()>, ApiError> {
    let out = match age {
        Some(age) => api.set_tds_payee_age(ledger, age)?,
        None => Outcome::Value(()),
    };
    // A TCS buyer's answer for receipts on the sale of goods.
    let out = match (out, tax, pick.kind) {
        (Outcome::Value(()), TaxKind::Tcs, RoleKind::Party) => {
            api.set_tcs_receipt_collection(ledger, pick.sale_of_goods)?
        }
        (out, _, _) => out,
    };
    // A deductee's or buyer's specified-person answer for 2024-25.
    let out = match (out, tax, pick.kind) {
        (Outcome::Value(()), TaxKind::Tds, RoleKind::Party) => {
            api.set_tds_non_filer(ledger, NON_FILER_YEAR, pick.non_filer)?
        }
        (Outcome::Value(()), TaxKind::Tcs, RoleKind::Party) => {
            api.set_tcs_non_filer(ledger, NON_FILER_YEAR, pick.non_filer)?
        }
        (out, _, _) => out,
    };
    // A deductee's or buyer's specified-person answer for 2023-24.
    let out = match (out, tax, pick.kind) {
        (Outcome::Value(()), TaxKind::Tds, RoleKind::Party) => {
            api.set_tds_non_filer(ledger, NON_FILER_YEAR_2023_24, pick.non_filer_2023_24)?
        }
        (Outcome::Value(()), TaxKind::Tcs, RoleKind::Party) => {
            api.set_tcs_non_filer(ledger, NON_FILER_YEAR_2023_24, pick.non_filer_2023_24)?
        }
        (out, _, _) => out,
    };
    // A deductee's answers for a sum to a party outside India.
    let out = match (out, tax, pick.kind) {
        (Outcome::Value(()), TaxKind::Tds, RoleKind::Party) => {
            api.set_tds_non_resident(ledger, pick.non_resident)?
        }
        (out, _, _) => out,
    };
    // A deductee's transporter's declaration for the year.
    let out = match (out, tax, pick.kind) {
        (Outcome::Value(()), TaxKind::Tds, RoleKind::Party) => {
            api.set_tds_transporter(ledger, year, pick.transporter)?
        }
        (out, _, _) => out,
    };
    // A buyer's surcharge answer for the year and permanent-establishment answer, read only for
    // a buyer whose address is outside India; `None` clears an answer, other years are kept.
    match (out, tax, pick.kind) {
        (Outcome::Value(()), TaxKind::Tcs, RoleKind::Party) => {
            save_tcs_abroad(api, ledger, pick, year)
        }
        (out, _, _) => Ok(out),
    }
}

/// A TCS buyer's surcharge answer for the financial year starting in `year`, then its
/// permanent-establishment answer; the second is not tried when the first is refused.
fn save_tcs_abroad(
    api: &mut Api,
    ledger: LedgerId,
    pick: RolePick,
    year: i32,
) -> Result<Outcome<()>, ApiError> {
    match api.set_tcs_surcharge_answer(ledger, year, pick.tcs_surcharge)? {
        Outcome::Value(()) => {
            api.set_tcs_permanent_establishment(ledger, pick.permanent_establishment)
        }
        refused @ Outcome::Unsupported(_) => Ok(refused),
    }
}

/// Enters the challan details on a stat payment and, when given, what the challan deposits beside
/// the tax; `Err` holds why they were refused.
pub(super) fn reconcile(
    api: &mut Api,
    payment: VoucherId,
    details: &ChallanDetails,
    deposit: Option<&DepositDetails>,
) -> Result<(), String> {
    if let Outcome::Unsupported(u) = api
        .reconcile_challan(payment, details)
        .map_err(|e| e.to_string())?
    {
        return Err(unsupported_text(&u));
    }
    crate::shell::submit::note_changed();
    if let Some(deposit) = deposit
        && let Outcome::Unsupported(u) = api
            .set_deposit(payment, deposit)
            .map_err(|e| e.to_string())?
    {
        return Err(unsupported_text(&u));
    }
    Ok(())
}
