//! The reverse-charge tax in the books: the liability journal and its payment (round s76).
//!
//! A purchase under reverse charge posts no tax (the supplier charges none), so the books never
//! held the tax the company owes or the credit it gets. The product the app follows raises both
//! with a Journal voucher's Stat Adjustment and pays the liability with a Payment voucher.
//!
//! # Sources (read 2026-12-20)
//!
//! * "GST: Inward supply from unregistered dealers (RCM)",
//!   <https://help.tallysolutions.com/india-gst-inward-supply-from-unregistered-dealers-rcm-tally/>
//!   (the page for Release 2.1 and earlier, which links on to the page below): the journal is
//!   opened with Alt+J (Stat Adjustment), and the same tax ledgers are debited and credited, each
//!   with the rate and taxable value; then a Payment voucher of the kind "Stat Payment", payment
//!   type "Recipient Liability", from a bank ledger to the central and State tax ledgers.
//! * "GST: Inward supply (RCM)" (the 3.0 and later page the one above links to),
//!   <https://help.tallysolutions.com/india-gst-inward-supply-rcm-tally/>: Stat Adjustment with
//!   type of duty or tax "GST", nature of adjustment "Increase in Tax Liability & Input Tax
//!   Credit" and an additional nature "Purchase Under Reverse Charge from Registered Dealer" or
//!   "... from Unregistered Dealer"; "Under By (Debit), select the tax ledgers"; "Under To
//!   (Credit), select the tax ledgers"; the taxable value is "the total RCM purchase value for
//!   which you raise liability in that month". After saving, GSTR-3B shows the liability from
//!   inward RCM supplies. The page does not say what to do with blocked or ineligible credit and
//!   describes no payment voucher beyond the pointer to the GST payment entry.
//! * CGST Act s.49(4): the credit ledger pays only output tax, and reverse-charge tax is not
//!   output tax (s.2(82)), so the liability is paid in cash; Rule 85(4) of the CGST Rules makes
//!   the electronic cash ledger the account the tax payable on reverse charge is debited to. (Both
//!   are cited by `ledgerly_gst::setoff` and the GSTR-3B working; not read again this round.)
//!
//! # What is built
//!
//! * [`Api::rcm_journal`]: for a return month, the reverse-charge tax of GSTR-3B table 3.1(d) per
//!   head, what was already raised for that month, the difference, and a draft Journal voucher of
//!   the difference. Each head with tax is debited and credited on its own tax ledger for the
//!   same amount (debit lines first, then credit lines, as the page lists By and To). The
//!   voucher carries the mark [`RCM_ADJUSTMENT_KEY`] with the month (`2026-10`), in its extra
//!   fields: an old file without it opens as before, and altering the voucher keeps the mark.
//! * [`Api::rcm_payment_draft`]: for the liability raised for the month and not yet paid, a draft
//!   Payment voucher that debits the tax ledgers and credits the chosen bank ledger, marked with
//!   [`RCM_PAYMENT_KEY`] and the month.
//!
//! The date of the journal is the last day of the month; the screen shows it and the user may
//! change it. The page names no date.
//!
//! # What the journal does not change
//!
//! GSTR-3B reads the purchases (3.1(d) and 4(A)(3)), not journal lines or tax-ledger balances, and
//! the other readers (GSTR-1, GSTR-9, the 2B match, the 180-day working, Rule 37, Home) read the
//! kind of voucher and its stored GST block, which a journal and a payment never carry. So the
//! figures of the returns are as they were; a test pins GSTR-3B before and after.
//!
//! # Refused
//!
//! * A month whose 3.1(d) is `Unsupported`: no draft, and the working's own reason.
//! * A month whose 4(A)(3) is `Unsupported`, or has credit that is not claimable (blocked under
//!   s.17(5) or marked ineligible): the debit side of the adjustment is input credit and the
//!   pages give no ledger or side for the part that is not claimable, so nothing is drafted
//!   rather than guessed.
//! * More already raised for the month than the books now owe (a purchase was altered after): the
//!   journal raised cannot be reduced here.
//! * A head with no tax ledger to post to, and a ledger given for a head that is not a ledger of
//!   that head.
//!
//! # Several ledgers for a head (round s77)
//!
//! Many companies keep an input and an output ledger for each head. The page says "Under By
//! (Debit), select the tax ledgers" and "Under To (Credit), select the tax ledgers", so the user
//! selects the ledgers; the books never guess input or output from a name. With one ledger of a
//! head (or one without a rate among several) both sides use it as before. With several, the
//! answer carries [`RcmJournal::ask`], the question for each side of each head with the
//! candidates, and no draft; [`Api::rcm_journal_with`] takes the ledger of the debit side (input
//! credit) and of the credit side (the liability) of each head. The payment debits the liability
//! ledgers: those the marked journals of the month credited, or the ones given to
//! [`Api::rcm_payment_draft_with`]. The month's figures ([`RcmPosition`], "already raised") add
//! the credit lines of the marked journals and the debit lines of the marked payments over every
//! tax ledger of a head, so they are the same whichever ledgers the two sides use.
//!
//! Raising the month again offers only the difference of the month's liability over what the
//! marked journals already credit (the page raises the tax of "that month"; it does not say what
//! a second journal does, so only the new part is drafted). Amounts are exact to the paisa; the
//! cash payment of 6.1 rounds each head to the rupee (s.170), which this draft does not do, so
//! the liability raised is cleared exactly.

use std::collections::BTreeMap;

use ledgerly_core::{Date, DrCr, Gstin, LedgerId, Month, Outcome, Paise, Period, SignedAmount};
use ledgerly_gst::GstError;
use ledgerly_gst::gstr3b::Gstr3bTaxAmounts;
use ledgerly_gst::registration::several_gstins;
use ledgerly_model::{
    BaseVoucherKind, Books, LedgerLine, LineRare, RareFields, TaxLedgerKind, Voucher, VoucherMode,
    VoucherStatus,
};

use crate::error::ApiError;
use crate::facade::Api;
use crate::tax_pick::TaxLedgerCandidate;

/// The extra field a stat-adjustment journal carries: the return month it raises tax for, as
/// `YYYY-MM`.
pub const RCM_ADJUSTMENT_KEY: &str = "gst.rcm_adjustment";

/// The extra field a payment of the raised liability carries: the return month it pays, as
/// `YYYY-MM`.
pub const RCM_PAYMENT_KEY: &str = "gst.rcm_payment";

/// The reverse-charge liability of a return month in the books.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmJournal {
    /// The month, first to last day.
    pub period: Period,
    /// The tax of table 3.1(d) per head (the liability).
    pub liability: Gstr3bTaxAmounts,
    /// What the marked journals of the month already raise.
    pub raised: Gstr3bTaxAmounts,
    /// The difference, `liability - raised`.
    pub to_raise: Gstr3bTaxAmounts,
    /// What the marked payments of the month already paid.
    pub paid: Gstr3bTaxAmounts,
    /// The journal that raises `to_raise`, `None` when that is nothing, or when a ledger must be
    /// chosen first ([`RcmJournal::ask`]).
    pub draft: Option<Voucher>,
    /// The sides of heads that several tax ledgers fit and no ledger was given for; empty when
    /// every one is decided. The journal is drafted when it is.
    pub ask: Vec<RcmLedgerQuestion>,
}

/// The tax ledger chosen for each head on one side of the journal or payment; `None` leaves the
/// head to the books' rule (the only ledger of the head, or the only one without a rate).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeadLedgers {
    /// The IGST ledger.
    pub integrated: Option<LedgerId>,
    /// The CGST ledger.
    pub central: Option<LedgerId>,
    /// The SGST or UTGST ledger.
    pub state_ut: Option<LedgerId>,
    /// The cess ledger.
    pub cess: Option<LedgerId>,
}

/// The ledgers of the two sides of the liability journal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RcmLedgers {
    /// The debit side, "Under By": the input tax credit.
    pub debit: HeadLedgers,
    /// The credit side, "Under To": the liability.
    pub credit: HeadLedgers,
}

/// Which side of the journal a question is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RcmSide {
    /// The debit side: the input tax credit.
    Debit,
    /// The credit side: the liability.
    Credit,
}

/// One side of one head with several tax ledgers to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmLedgerQuestion {
    /// The head the question is about.
    pub slot: Head,
    /// The head as the screen words it: `IGST`, `CGST`, `SGST or UTGST` or `cess`.
    pub head: String,
    /// The side the ledger is for.
    pub side: RcmSide,
    /// The ledgers of the head, in the order of their ids.
    pub candidates: Vec<TaxLedgerCandidate>,
}

/// What the books hold of the reverse-charge tax of a return month, from the marked journals and
/// payments only: no GSTR-3B working is run, so it is there even for a month whose working
/// refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RcmPosition {
    /// What the marked journals of the month raise (their credit lines on the tax ledgers).
    pub raised: Gstr3bTaxAmounts,
    /// What the marked payments of the month paid (their debit lines on the tax ledgers).
    pub paid: Gstr3bTaxAmounts,
    /// `raised - paid`, the liability still to pay.
    pub due: Gstr3bTaxAmounts,
}

/// The four heads of a return's tax columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// IGST.
    Integrated,
    /// CGST.
    Central,
    /// SGST or UTGST.
    StateUt,
    /// Cess.
    Cess,
}

pub(crate) const HEADS: [Head; 4] = [Head::Integrated, Head::Central, Head::StateUt, Head::Cess];

impl Head {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Head::Integrated => "IGST",
            Head::Central => "CGST",
            Head::StateUt => "SGST or UTGST",
            Head::Cess => "cess",
        }
    }

    fn kinds(self) -> &'static [TaxLedgerKind] {
        match self {
            Head::Integrated => &[TaxLedgerKind::Igst],
            Head::Central => &[TaxLedgerKind::Cgst],
            Head::StateUt => &[TaxLedgerKind::Sgst, TaxLedgerKind::Utgst],
            Head::Cess => &[TaxLedgerKind::Cess],
        }
    }

    fn of_kind(kind: TaxLedgerKind) -> Option<Head> {
        match kind {
            TaxLedgerKind::Igst => Some(Head::Integrated),
            TaxLedgerKind::Cgst => Some(Head::Central),
            TaxLedgerKind::Sgst | TaxLedgerKind::Utgst => Some(Head::StateUt),
            TaxLedgerKind::Cess => Some(Head::Cess),
            TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => None,
        }
    }
}

pub(crate) fn get(a: &Gstr3bTaxAmounts, head: Head) -> Paise {
    match head {
        Head::Integrated => a.integrated,
        Head::Central => a.central,
        Head::StateUt => a.state_ut,
        Head::Cess => a.cess,
    }
}

fn set(a: &mut Gstr3bTaxAmounts, head: Head, value: Paise) {
    match head {
        Head::Integrated => a.integrated = value,
        Head::Central => a.central = value,
        Head::StateUt => a.state_ut = value,
        Head::Cess => a.cess = value,
    }
}

fn is_zero(a: &Gstr3bTaxAmounts) -> bool {
    HEADS.iter().all(|h| get(a, *h).is_zero())
}

/// `a - b` per head, or the first head where `b` is more than `a`.
fn minus(
    a: &Gstr3bTaxAmounts,
    b: &Gstr3bTaxAmounts,
) -> Result<Result<Gstr3bTaxAmounts, Head>, GstError> {
    let mut out = Gstr3bTaxAmounts::default();
    for head in HEADS {
        let (x, y) = (get(a, head), get(b, head));
        if y > x {
            return Ok(Err(head));
        }
        set(&mut out, head, x.checked_sub(y)?);
    }
    Ok(Ok(out))
}

/// `YYYY-MM` of a month.
fn month_key(year: i32, month: Month) -> String {
    format!("{year:04}-{:02}", u8::from(month))
}

/// The month from its first to its last day.
fn month_period(year: i32, month: Month) -> Result<Period, GstError> {
    let invalid = |reason: String| GstError::Invalid {
        field: "return month".to_owned(),
        reason,
    };
    let first = Date::from_calendar_date(year, month, 1)
        .map_err(|e| invalid(format!("{year}-{month}: {e}")))?;
    let last = Date::from_calendar_date(year, month, time::util::days_in_month(month, year))
        .map_err(|e| invalid(format!("{year}-{month}: {e}")))?;
    Period::new(first, last).map_err(|e| invalid(e.to_string()))
}

/// Whether a voucher of this status is in the books for the sums below (as GSTR-3B counts).
fn counted(status: VoucherStatus) -> bool {
    match status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    }
}

/// The amounts on `side` of the tax ledgers of the vouchers carrying `key` = `month`.
fn marked_sum(
    books: &Books,
    key: &str,
    month: &str,
    side: DrCr,
) -> Result<Gstr3bTaxAmounts, GstError> {
    let mut sum = Gstr3bTaxAmounts::default();
    for v in books.vouchers.values() {
        let marked = v.rare.extra.as_map().get(key).is_some_and(|m| m == month);
        if !marked || !counted(v.status) {
            continue;
        }
        for line in v.ledger_lines.iter().filter(|l| l.amount.side == side) {
            let head = books
                .masters
                .ledgers
                .get(&line.ledger)
                .and_then(|l| l.tax)
                .and_then(|t| Head::of_kind(t.kind));
            if let Some(head) = head {
                let total = get(&sum, head).checked_add(line.amount.amount)?;
                set(&mut sum, head, total);
            }
        }
    }
    Ok(sum)
}

/// The ledger a side of a head posts to.
pub(crate) enum Chosen {
    One(LedgerId),
    Ask(Vec<LedgerId>),
}

impl HeadLedgers {
    /// These ledgers with `ledger` chosen for `head` (`None` clears it).
    #[must_use]
    pub fn with(mut self, head: Head, ledger: Option<LedgerId>) -> Self {
        match head {
            Head::Integrated => self.integrated = ledger,
            Head::Central => self.central = ledger,
            Head::StateUt => self.state_ut = ledger,
            Head::Cess => self.cess = ledger,
        }
        self
    }

    /// The ledger chosen for `head`.
    #[must_use]
    pub fn of(&self, head: Head) -> Option<LedgerId> {
        match head {
            Head::Integrated => self.integrated,
            Head::Central => self.central,
            Head::StateUt => self.state_ut,
            Head::Cess => self.cess,
        }
    }
}

/// The ledger of `head` for one side: the one `given` when it is a ledger of the head, else the
/// only ledger of the head, else the only one without a rate, else the candidates to choose from.
pub(crate) fn ledger_of(
    books: &Books,
    head: Head,
    given: Option<LedgerId>,
) -> Result<Chosen, String> {
    let of_head: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter_map(|l| l.tax.map(|t| (l.id, t)))
        .filter(|(_, t)| head.kinds().contains(&t.kind))
        .collect();
    if let Some(id) = given {
        return if of_head.iter().any(|(l, _)| *l == id) {
            Ok(Chosen::One(id))
        } else {
            let name = books
                .masters
                .ledgers
                .get(&id)
                .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone());
            Err(format!(
                "'{name}' is not a {} tax ledger, so it cannot take the {} of the reverse-charge tax",
                head.label(),
                head.label()
            ))
        };
    }
    let unrated: Vec<_> = of_head
        .iter()
        .copied()
        .filter(|(_, t)| t.rate_percent.is_none())
        .collect();
    match (of_head.as_slice(), unrated.as_slice()) {
        ([(id, _)], _) | (_, [(id, _)]) => Ok(Chosen::One(*id)),
        ([], _) => Err(format!(
            "the company has no {} tax ledger to post the tax to",
            head.label()
        )),
        ([_, ..], _) => Ok(Chosen::Ask(of_head.iter().map(|(id, _)| *id).collect())),
    }
}

/// Where each head's tax goes: a debit and a credit ledger and the amount, or the questions.
enum Plan {
    Ready(Vec<(LedgerId, LedgerId, Paise)>),
    Ask(Vec<RcmLedgerQuestion>),
}

/// The ledgers of each head with an amount on both sides, or the questions, or the refusal for
/// the first head that has no ledger.
fn plan(books: &Books, amounts: &Gstr3bTaxAmounts, given: &RcmLedgers) -> Result<Plan, String> {
    let mut ready = Vec::new();
    let mut ask = Vec::new();
    for head in HEADS {
        let amount = get(amounts, head);
        if amount.is_zero() {
            continue;
        }
        let debit = ledger_of(books, head, given.debit.of(head))?;
        let credit = ledger_of(books, head, given.credit.of(head))?;
        for (side, chosen) in [(RcmSide::Debit, &debit), (RcmSide::Credit, &credit)] {
            if let Chosen::Ask(ids) = chosen {
                ask.push(RcmLedgerQuestion {
                    slot: head,
                    head: head.label().to_owned(),
                    side,
                    candidates: candidates(books, ids),
                });
            }
        }
        if let (Chosen::One(d), Chosen::One(c)) = (debit, credit) {
            ready.push((d, c, amount));
        }
    }
    Ok(if ask.is_empty() {
        Plan::Ready(ready)
    } else {
        Plan::Ask(ask)
    })
}

fn candidates(books: &Books, ids: &[LedgerId]) -> Vec<TaxLedgerCandidate> {
    ids.iter()
        .filter_map(|id| {
            let l = books.masters.ledgers.get(id)?;
            Some(TaxLedgerCandidate {
                id: *id,
                name: l.name.clone(),
                rate_percent: l.tax.and_then(|t| t.rate_percent),
            })
        })
        .collect()
}

/// The ledgers the marked journals of `month` credit for `head`, in the order of their ids.
fn raised_ledgers(books: &Books, month: &str, head: Head) -> Vec<LedgerId> {
    let mut out: Vec<LedgerId> = Vec::new();
    for v in books.vouchers.values() {
        let marked = v
            .rare
            .extra
            .as_map()
            .get(RCM_ADJUSTMENT_KEY)
            .is_some_and(|m| m == month);
        if !marked || !counted(v.status) {
            continue;
        }
        for line in v.ledger_lines.iter().filter(|l| l.amount.side == DrCr::Cr) {
            let of_head = books
                .masters
                .ledgers
                .get(&line.ledger)
                .and_then(|l| l.tax)
                .and_then(|t| Head::of_kind(t.kind))
                .is_some_and(|h| h == head);
            if of_head && !out.contains(&line.ledger) {
                out.push(line.ledger);
            }
        }
    }
    out.sort();
    out
}

pub(crate) fn line(ledger: LedgerId, side: DrCr, amount: Paise) -> LedgerLine {
    LedgerLine {
        rare: LineRare::new(),
        ledger,
        amount: SignedAmount { amount, side },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// An unnumbered draft of the first voucher type of `base`, with the mark.
pub(crate) fn draft_voucher(
    books: &Books,
    base: BaseVoucherKind,
    date: Date,
    lines: Vec<LedgerLine>,
    mark: (&str, String),
    narration: String,
) -> Outcome<Voucher> {
    let Some(vt) = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
    else {
        return Outcome::unsupported(
            "reverse-charge tax in the books",
            "the company has no voucher type of the kind the entry needs",
        );
    };
    let mut extra = BTreeMap::new();
    extra.insert(mark.0.to_owned(), mark.1);
    Outcome::Value(Voucher {
        id: ledgerly_core::VoucherId(0),
        type_id: vt.id,
        number: None,
        rare: RareFields {
            extra: extra.into(),
            ..RareFields::EMPTY
        }
        .into(),
        date,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: narration.into(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    })
}

/// Why the journal and the payment are refused for a company with several GSTINs (round s110):
/// both are marked with the month only.
const NOT_APART: &str =
    "the reverse-charge journals and payments are marked for a month, not for a GSTIN";

impl Api {
    /// The reverse-charge liability of the return month `month` of `year` in the books: the tax of
    /// GSTR-3B table 3.1(d), what marked journals already raise, and the draft journal for the
    /// difference (module docs).
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the working or the arithmetic fails; [`ApiError::Stale`] after a
    /// saved change whose reload failed.
    pub fn rcm_journal(
        &self,
        gstin: &Gstin,
        year: i32,
        month: Month,
    ) -> Result<Outcome<RcmJournal>, ApiError> {
        self.rcm_journal_with(gstin, year, month, &RcmLedgers::default())
    }

    /// [`Api::rcm_journal`] with the tax ledger of each head given for the debit side (input
    /// credit) and the credit side (the liability) (round s77). A head with no ledger given and
    /// several to choose from comes back in [`RcmJournal::ask`] with no draft. A ledger given
    /// must be a tax ledger of the head; the books cannot check a rate, since the month's tax may
    /// span several.
    ///
    /// # Errors
    /// As [`Api::rcm_journal`].
    pub fn rcm_journal_with(
        &self,
        gstin: &Gstin,
        year: i32,
        month: Month,
        ledgers: &RcmLedgers,
    ) -> Result<Outcome<RcmJournal>, ApiError> {
        if let Outcome::Value(books) = self.cached_books()?
            && let Some(reason) = several_gstins(&books.company, NOT_APART)
        {
            return Ok(Outcome::unsupported("reverse-charge tax journal", reason));
        }
        let period = month_period(year, month)?;
        let working = match self.gstr3b_worked(gstin, period, &crate::gst::bundled_pack()?)? {
            Outcome::Value(w) => w,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let liability = match &working.inward_reverse_charge {
            Outcome::Value(d) => d.tax,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u.clone())),
        };
        let credit = match &working.itc_reverse_charge {
            Outcome::Value(c) => c.clone(),
            Outcome::Unsupported(u) => {
                return Ok(Outcome::unsupported(
                    "reverse-charge tax journal",
                    format!(
                        "the credit of table 4(A)(3) is not worked out ({}), and the adjustment debits input credit",
                        u.reason
                    ),
                ));
            }
        };
        if !is_zero(&credit.not_claimable) || credit.itc != liability {
            return Ok(Outcome::unsupported(
                "reverse-charge tax journal",
                "part of the reverse-charge tax of the month is blocked or not claimable as input credit, and the product's pages give no ledger or side for that part, so no journal is drafted",
            ));
        }
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        position(books, (period, year, month), liability, ledgers)
    }

    /// The tax raised, paid and still due for the return month, read from the marked journals and
    /// payments (module docs). `Unsupported` when more is paid than raised.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the arithmetic fails; [`ApiError::Stale`] after a saved change whose
    /// reload failed.
    pub fn rcm_position(&self, year: i32, month: Month) -> Result<Outcome<RcmPosition>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = several_gstins(&books.company, NOT_APART) {
            return Ok(Outcome::unsupported(
                "payment of reverse-charge tax",
                reason,
            ));
        }
        let key = month_key(year, month);
        let raised = marked_sum(books, RCM_ADJUSTMENT_KEY, &key, DrCr::Cr)?;
        let paid = marked_sum(books, RCM_PAYMENT_KEY, &key, DrCr::Dr)?;
        Ok(match minus(&raised, &paid)? {
            Ok(due) => Outcome::Value(RcmPosition { raised, paid, due }),
            Err(head) => Outcome::unsupported(
                "payment of reverse-charge tax",
                format!(
                    "more {} tax is paid for {key} than the journals raise",
                    head.label()
                ),
            ),
        })
    }

    /// The heads of the month's liability still to pay that the marked journals credited to
    /// several ledgers and `liability` gives no ledger for: the ledgers the payment may debit, as
    /// questions on the credit side (round s77). Empty when the payment can be drafted.
    ///
    /// # Errors
    /// As [`Api::rcm_payment_draft`].
    pub fn rcm_payment_questions(
        &self,
        year: i32,
        month: Month,
        liability: &HeadLedgers,
    ) -> Result<Outcome<Vec<RcmLedgerQuestion>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = several_gstins(&books.company, NOT_APART) {
            return Ok(Outcome::unsupported(
                "payment of reverse-charge tax",
                reason,
            ));
        }
        let key = month_key(year, month);
        let raised = marked_sum(books, RCM_ADJUSTMENT_KEY, &key, DrCr::Cr)?;
        let paid = marked_sum(books, RCM_PAYMENT_KEY, &key, DrCr::Dr)?;
        let Ok(due) = minus(&raised, &paid)? else {
            return Ok(Outcome::Value(Vec::new()));
        };
        let mut ask = Vec::new();
        for head in HEADS {
            if get(&due, head).is_zero() || liability.of(head).is_some() {
                continue;
            }
            let ids = raised_ledgers(books, &key, head);
            if ids.len() > 1 {
                ask.push(RcmLedgerQuestion {
                    slot: head,
                    head: head.label().to_owned(),
                    side: RcmSide::Credit,
                    candidates: candidates(books, &ids),
                });
            }
        }
        Ok(Outcome::Value(ask))
    }

    /// The payment of the liability raised for the return month: a draft Payment voucher dated
    /// `on` that debits the tax ledgers and credits `bank`, for the tax the marked journals of the
    /// month raise less what marked payments paid. `None` when nothing is due.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when the arithmetic fails; [`ApiError::Stale`] after a saved change whose
    /// reload failed.
    pub fn rcm_payment_draft(
        &self,
        year: i32,
        month: Month,
        bank: LedgerId,
        on: Date,
    ) -> Result<Outcome<Option<Voucher>>, ApiError> {
        self.rcm_payment_draft_with(year, month, bank, on, &HeadLedgers::default())
    }

    /// [`Api::rcm_payment_draft`] with the liability ledger of each head given (round s77). A
    /// head with none given is debited on the ledger the marked journals of the month credited;
    /// when they credited several for a head the answer is `Unsupported` and asks for a choice.
    ///
    /// # Errors
    /// As [`Api::rcm_payment_draft`].
    pub fn rcm_payment_draft_with(
        &self,
        year: i32,
        month: Month,
        bank: LedgerId,
        on: Date,
        liability: &HeadLedgers,
    ) -> Result<Outcome<Option<Voucher>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(reason) = several_gstins(&books.company, NOT_APART) {
            return Ok(Outcome::unsupported(
                "payment of reverse-charge tax",
                reason,
            ));
        }
        if !books.masters.ledgers.contains_key(&bank) {
            return Ok(Outcome::unsupported(
                "payment of reverse-charge tax",
                "the bank ledger is not in the books",
            ));
        }
        let key = month_key(year, month);
        let raised = marked_sum(books, RCM_ADJUSTMENT_KEY, &key, DrCr::Cr)?;
        let paid = marked_sum(books, RCM_PAYMENT_KEY, &key, DrCr::Dr)?;
        let due = match minus(&raised, &paid)? {
            Ok(d) => d,
            Err(head) => {
                return Ok(Outcome::unsupported(
                    "payment of reverse-charge tax",
                    format!(
                        "more {} tax is paid for {key} than the journals raise",
                        head.label()
                    ),
                ));
            }
        };
        if is_zero(&due) {
            return Ok(Outcome::Value(None));
        }
        let heads = match liability_ledgers(books, &key, &due, liability) {
            Ok(h) => h,
            Err(reason) => {
                return Ok(Outcome::unsupported(
                    "payment of reverse-charge tax",
                    reason,
                ));
            }
        };
        let mut lines = Vec::new();
        let mut total = Paise::ZERO;
        for (ledger, amount) in heads {
            lines.push(line(ledger, DrCr::Dr, amount));
            total = total.checked_add(amount).map_err(GstError::from)?;
        }
        lines.push(line(bank, DrCr::Cr, total));
        let narration = format!("Reverse-charge tax of {key} paid in cash");
        Ok(draft_voucher(
            books,
            BaseVoucherKind::Payment,
            on,
            lines,
            (RCM_PAYMENT_KEY, key),
            narration,
        )
        .map(Some))
    }
}

/// The ledger each head of a payment is debited on, with its amount: the one given, else the one
/// ledger the month's marked journals credited, else the refusal asking for a choice.
fn liability_ledgers(
    books: &Books,
    month: &str,
    due: &Gstr3bTaxAmounts,
    given: &HeadLedgers,
) -> Result<Vec<(LedgerId, Paise)>, String> {
    let mut out = Vec::new();
    for head in HEADS {
        let amount = get(due, head);
        if amount.is_zero() {
            continue;
        }
        if given.of(head).is_some() {
            match ledger_of(books, head, given.of(head))? {
                Chosen::One(id) => out.push((id, amount)),
                Chosen::Ask(_) => {
                    return Err(format!(
                        "choose the {} ledger the payment debits",
                        head.label()
                    ));
                }
            }
            continue;
        }
        match raised_ledgers(books, month, head).as_slice() {
            [only] => out.push((*only, amount)),
            [] => {
                return Err(format!(
                    "no marked journal of {month} credits a {} ledger; choose the ledger the payment debits",
                    head.label()
                ));
            }
            [_, _, ..] => {
                return Err(format!(
                    "the journals of {month} credit several {} ledgers; choose the ledger the payment debits",
                    head.label()
                ));
            }
        }
    }
    Ok(out)
}

/// The month's position and, when something is left to raise, its journal.
fn position(
    books: &Books,
    (period, year, month): (Period, i32, Month),
    liability: Gstr3bTaxAmounts,
    given: &RcmLedgers,
) -> Result<Outcome<RcmJournal>, ApiError> {
    let key = month_key(year, month);
    let raised = marked_sum(books, RCM_ADJUSTMENT_KEY, &key, DrCr::Cr)?;
    let paid = marked_sum(books, RCM_PAYMENT_KEY, &key, DrCr::Dr)?;
    let to_raise = match minus(&liability, &raised)? {
        Ok(d) => d,
        Err(head) => {
            return Ok(Outcome::unsupported(
                "reverse-charge tax journal",
                format!(
                    "the journals marked for {key} already raise more {} tax than the purchases of the month owe; alter the journal or the purchase",
                    head.label()
                ),
            ));
        }
    };
    let mut out = RcmJournal {
        period,
        liability,
        raised,
        to_raise,
        paid,
        draft: None,
        ask: Vec::new(),
    };
    if is_zero(&to_raise) {
        return Ok(Outcome::Value(out));
    }
    let heads = match plan(books, &to_raise, given) {
        Ok(Plan::Ready(h)) => h,
        Ok(Plan::Ask(ask)) => {
            out.ask = ask;
            return Ok(Outcome::Value(out));
        }
        Err(reason) => return Ok(Outcome::unsupported("reverse-charge tax journal", reason)),
    };
    let mut lines = Vec::new();
    for (debit, _, amount) in &heads {
        lines.push(line(*debit, DrCr::Dr, *amount));
    }
    for (_, credit, amount) in &heads {
        lines.push(line(*credit, DrCr::Cr, *amount));
    }
    let narration =
        format!("Reverse-charge tax of {key}: increase in tax liability and input tax credit");
    Ok(
        match draft_voucher(
            books,
            BaseVoucherKind::Journal,
            period.to(),
            lines,
            (RCM_ADJUSTMENT_KEY, key),
            narration,
        ) {
            Outcome::Value(v) => {
                out.draft = Some(v);
                Outcome::Value(out)
            }
            Outcome::Unsupported(u) => Outcome::Unsupported(u),
        },
    )
}
