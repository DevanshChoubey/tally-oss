//! Synthetic books with bills, tax, party details, credit terms and vouchers outside the books,
//! for the reports of round s111. [`super::synth_books`] is left as it was, so its benchmarks keep
//! their input.
//!
//! The vouchers come in blocks of four: a sale, a purchase, a receipt and a payment. Block `k` of
//! `n` (`vouchers / 4`) is built like this:
//!
//! - date: the first tenth of the blocks is spread over 2024-25, the rest over 2025-26, in order;
//! - party: one of the first four fifths of the debtors or creditors, `k` modulo their number; the
//!   others have no voucher, as many ledgers of a real company;
//! - sale: `t = k % 9973 + 100` rupees and 9 percent of CGST and of SGST on one of 40 sales
//!   ledgers, a new bill `S/k` due in 30 days; the purchase likewise, a new bill `P/k` due in 45
//!   days, with the supplier's invoice of the same day;
//! - receipt and payment: settle the bill of the same party [`lag`] blocks before (about a month),
//!   one round in ten for half of it, and for one party in twenty on account in place of a bill.
//!   Before there is such a bill, they are cash sales and cash purchases;
//! - one receipt in 200 is optional and one payment in 200 a memorandum, both outside the books;
//!   one receipt in 20 dated from 1 March 2026 is post-dated.
//!
//! Every second creditor has MSME details, half of them with 45 days agreed in writing. Every
//! debtor has a credit limit and its overdue bills checked.

use ledgerly_core::{CurrencyId, Decimal, Gstin, Pan, Period, Rate};
use ledgerly_model::{
    BankRate, BankRates, BillAllocation, BillRefKind, BillWiseConfig, CreditTerms, Currency,
    EnterpriseClass, InterestBalances, InterestBasis, InterestRate, InterestRounding,
    InterestRoundingMethod, InterestStyle, InterestTerms, MsmeFact, MsmeHistory, PartyDetails,
    RateStart, RegistrationType,
};
use ledgerly_reports::interest::Terms;
use ledgerly_reports::msme::SupplierFacts;
use ledgerly_reports::schedule3::{Head, Mapping, Target};

use super::{
    AMOUNT_STEPS, Address, BTreeMap, BaseVoucherKind, Books, Company, DAYS, DEBTOR_BASE, Date,
    Duration, EntityKind, FinancialYear, KINDS, Kind, LEDGER_BANK, LEDGER_CASH, LedgerId,
    LedgerLine, Masters, NumberingMethod, Paise, ReservedGroup, Shape, SignedAmount, StateCode,
    SynthError, Voucher, VoucherId, VoucherStatus, VoucherTypeId, check_shape, company,
    creditor_id, debtor_id, fy_start, group_id, ledger, ledgers, postings_of, reserved_groups,
    voucher, voucher_type, voucher_types,
};

/// Memorandum voucher type id.
pub(crate) const TYPE_MEMO: VoucherTypeId = VoucherTypeId(6);
/// The foreign currency of the books.
pub(crate) const DOLLAR: CurrencyId = CurrencyId(1);

const LEDGER_CGST: LedgerId = LedgerId(6);
const LEDGER_SGST: LedgerId = LedgerId(7);
/// The first of the sales ledgers and of the purchase ledgers.
const SALES_BASE: u64 = 100;
const PURCHASE_BASE: u64 = 200;
/// How many of each there are.
const HEADS: u64 = 40;

/// The parties of a kind that have vouchers.
fn active(parties: u64) -> u64 {
    (parties.saturating_mul(4) / 5).max(1)
}

/// How many blocks after a bill it is settled: whole rounds of the parties, about a twelfth of
/// the books.
fn lag(shape: Shape, parties: u64) -> u64 {
    let blocks = shape.vouchers / KINDS;
    let round = active(parties);
    round.saturating_mul((blocks / 12 / round).max(1))
}

fn next_year_start() -> Result<Date, SynthError> {
    fy_start()
}

fn books_begin() -> Result<Date, SynthError> {
    Ok(FinancialYear::april(2024)?.start)
}

/// The date of block `k`.
fn block_date(shape: Shape, k: u64) -> Result<Date, SynthError> {
    let blocks = (shape.vouchers / KINDS).max(1);
    let before = blocks / 10;
    let (start, day) = if k < before {
        (books_begin()?, k.saturating_mul(DAYS) / before)
    } else {
        let rest = blocks.saturating_sub(before).max(1);
        let at = k.saturating_sub(before).saturating_mul(DAYS) / rest;
        (next_year_start()?, at.min(DAYS.saturating_sub(1)))
    };
    let day = i64::try_from(day).map_err(|_| SynthError::Count)?;
    start
        .checked_add(Duration::days(day))
        .ok_or(SynthError::Date)
}

/// The taxable value of the bills of block `k`, whole rupees.
fn taxable(k: u64) -> u64 {
    (k % AMOUNT_STEPS).saturating_add(100)
}

fn paise(count: u64) -> Result<Paise, SynthError> {
    i64::try_from(count)
        .map(Paise::new)
        .map_err(|_| SynthError::Count)
}

/// The whole of the bill of block `k`: 118 percent of its value.
fn billed(k: u64) -> Result<Paise, SynthError> {
    paise(taxable(k).saturating_mul(118))
}

/// Puts an amount on a side.
type Sided = fn(Paise) -> SignedAmount;

fn line(ledger: LedgerId, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
    }
}

fn reference(
    kind: BillRefKind,
    name: String,
    days: Option<u32>,
    amount: SignedAmount,
) -> BillAllocation {
    BillAllocation {
        kind,
        name,
        due_date: None,
        credit_days: days,
        amount,
    }
}

/// A sale (`receivable`) or purchase of block `k` on `party`.
fn bill_lines(k: u64, party: LedgerId, receivable: bool) -> Result<Vec<LedgerLine>, SynthError> {
    let whole = billed(k)?;
    let net = paise(taxable(k).saturating_mul(100))?;
    let tax = paise(taxable(k).saturating_mul(9))?;
    let (on, off): (Sided, Sided) = if receivable {
        (SignedAmount::dr, SignedAmount::cr)
    } else {
        (SignedAmount::cr, SignedAmount::dr)
    };
    let (prefix, days, base) = if receivable {
        ("S", 30, SALES_BASE)
    } else {
        ("P", 45, PURCHASE_BASE)
    };
    let bill = reference(
        BillRefKind::New,
        format!("{prefix}/{k}"),
        Some(days),
        on(whole),
    );
    Ok(vec![
        line(party, on(whole), vec![bill]),
        line(
            LedgerId(base.saturating_add(k % HEADS)),
            off(net),
            Vec::new(),
        ),
        line(LEDGER_CGST, off(tax), Vec::new()),
        line(LEDGER_SGST, off(tax), Vec::new()),
    ])
}

/// A receipt (`receivable`) or payment of block `k`, and its party.
fn money_lines(
    shape: Shape,
    k: u64,
    receivable: bool,
) -> Result<(Vec<LedgerLine>, Option<LedgerId>), SynthError> {
    let parties = if receivable {
        shape.debtors
    } else {
        shape.creditors
    };
    let (dr, cr): (Sided, Sided) = if receivable {
        (SignedAmount::dr, SignedAmount::cr)
    } else {
        (SignedAmount::cr, SignedAmount::dr)
    };
    let held = if k.is_multiple_of(5) {
        LEDGER_CASH
    } else {
        LEDGER_BANK
    };
    let Some(opened) = k.checked_sub(lag(shape, parties)) else {
        let amount = billed(k)?;
        let base = if receivable {
            SALES_BASE
        } else {
            PURCHASE_BASE
        };
        let lines = vec![
            line(held, dr(amount), Vec::new()),
            line(LedgerId(base), cr(amount), Vec::new()),
        ];
        return Ok((lines, None));
    };
    let (at, round) = (k % active(parties), k / active(parties));
    let party = if receivable {
        debtor_id(shape, at)
    } else {
        creditor_id(shape, at)
    };
    let mut amount = billed(opened)?;
    if round % 10 == 3 {
        // A bill is 118 paise for each rupee of its value: its half is whole paise.
        amount = paise(taxable(opened).saturating_mul(59))?;
    }
    let kind = if at % 20 == 7 {
        BillRefKind::OnAccount
    } else {
        BillRefKind::Against
    };
    let name = if kind == BillRefKind::OnAccount {
        String::new()
    } else {
        format!("{}/{opened}", if receivable { "S" } else { "P" })
    };
    let lines = vec![
        line(held, dr(amount), Vec::new()),
        line(
            party,
            cr(amount),
            vec![reference(kind, name, None, cr(amount))],
        ),
    ];
    Ok((lines, Some(party)))
}

/// Voucher number `index` of the rich books.
fn rich_voucher(shape: Shape, index: u64) -> Result<Voucher, SynthError> {
    let kind = Kind::of(index);
    let k = index / KINDS;
    let date = block_date(shape, k)?;
    let (lines, party) = match kind {
        Kind::Sales => {
            let party = debtor_id(shape, k % active(shape.debtors));
            (bill_lines(k, party, true)?, Some(party))
        }
        Kind::Purchase => {
            let party = creditor_id(shape, k % active(shape.creditors));
            (bill_lines(k, party, false)?, Some(party))
        }
        Kind::Receipt => money_lines(shape, k, true)?,
        Kind::Payment => money_lines(shape, k, false)?,
    };
    let mut v = voucher(
        index.saturating_add(1),
        kind.type_id(),
        date,
        party,
        (LEDGER_BANK, LEDGER_BANK, Paise::ZERO),
    );
    v.ledger_lines = lines.into();
    v.number = Some(format!("{}{:0>7}", kind.prefix(), k.saturating_add(1)).into());
    let march =
        Date::from_calendar_date(2026, time::Month::March, 1).map_err(|_| SynthError::Date)?;
    match kind {
        Kind::Sales => v.narration = "Supply against order".into(),
        Kind::Purchase => {
            v.reference = Some(format!("INV-{k}").into());
            v.reference_date = Some(date);
        }
        Kind::Receipt if k % 200 == 77 => v.status = VoucherStatus::Optional,
        Kind::Receipt if k % 20 == 2 && date >= march => v.status = VoucherStatus::PostDated,
        Kind::Receipt => {}
        Kind::Payment => {
            if k % 200 == 78 {
                v.type_id = TYPE_MEMO;
            }
        }
    }
    Ok(v)
}

/// The details of party `at`: a GSTIN with a right check character on a made-up PAN.
fn details(at: u64) -> Result<PartyDetails, SynthError> {
    let wrong = |e: &dyn std::fmt::Display| SynthError::Master(e.to_string());
    let letter = |n: u64| char::from(b'A'.saturating_add(u8::try_from(n % 26).unwrap_or_default()));
    let pan = format!(
        "ZZ{}P{}{:04}Z",
        letter(at / 10_000),
        letter(at / 260_000),
        at % 10_000
    );
    let first = format!("27{pan}1Z");
    let check = ledgerly_core::gstin_check_character(&first)
        .ok_or_else(|| SynthError::Master(format!("no check character for {first}")))?;
    Ok(PartyDetails {
        registration: RegistrationType::Regular,
        gstin: Some(Gstin::parse(&format!("{first}{check}")).map_err(|e| wrong(&e))?),
        uin: None,
        pan: Some(Pan::parse(&pan).map_err(|e| wrong(&e))?),
        state: Some(StateCode::new(27)?),
        address: Address {
            lines: vec![format!("Shop {at}"), "Market Road".to_owned()],
            pincode: Some("400001".to_owned()),
            state: Some(StateCode::new(27)?),
            country: String::new(),
        },
        price_level: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    })
}

fn rich_masters(shape: Shape) -> Result<Masters, SynthError> {
    let groups = reserved_groups();
    let mut all = ledgers(shape, &groups)?;
    let mut credit_terms = BTreeMap::new();
    for (at, l) in all
        .values_mut()
        .filter(|l| l.id.0 >= DEBTOR_BASE)
        .enumerate()
    {
        let at = u64::try_from(at).map_err(|_| SynthError::Count)?;
        l.bill_wise = Some(BillWiseConfig {
            default_credit_days: Some(30),
        });
        l.party = Some(details(at)?);
        if at < shape.debtors {
            credit_terms.insert(
                l.id,
                CreditTerms {
                    ledger: l.id,
                    limit: Some(Paise::new(5_000_000)),
                    check_overdue: true,
                },
            );
        }
    }
    let duties = group_id(&groups, ReservedGroup::DutiesAndTaxes)?;
    let sales = group_id(&groups, ReservedGroup::SalesAccounts)?;
    let purchases = group_id(&groups, ReservedGroup::PurchaseAccounts)?;
    let mut add = |id: LedgerId, name: String, group| {
        all.insert(id, ledger(id, name, group, None));
    };
    add(LEDGER_CGST, "CGST".to_owned(), duties);
    add(LEDGER_SGST, "SGST".to_owned(), duties);
    for h in 0..HEADS {
        add(
            LedgerId(SALES_BASE.saturating_add(h)),
            format!("Sales {h}"),
            sales,
        );
        add(
            LedgerId(PURCHASE_BASE.saturating_add(h)),
            format!("Purchases {h}"),
            purchases,
        );
    }
    let mut types = voucher_types();
    let memo = voucher_type(
        TYPE_MEMO,
        "Memorandum",
        BaseVoucherKind::Memorandum,
        NumberingMethod::Manual,
        "",
    );
    types.insert(TYPE_MEMO, memo);
    let dollar = Currency {
        id: DOLLAR,
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: false,
        suffix_symbol: false,
        space_between: true,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: Vec::new(),
        tally: None,
    };
    Ok(Masters {
        ledgers: all,
        voucher_types: types,
        groups: groups.into_iter().map(|g| (g.id, g)).collect(),
        credit_terms,
        currencies: BTreeMap::from([(DOLLAR, dollar)]),
        ..Masters::default()
    })
}

/// Builds the books described in the module doc.
pub(crate) fn rich_books(shape: Shape) -> Result<Books, SynthError> {
    check_shape(shape)?;
    let begin = books_begin()?;
    let mut vouchers = BTreeMap::new();
    let mut postings = Vec::new();
    for index in 0..shape.vouchers {
        let v = rich_voucher(shape, index)?;
        postings.extend(postings_of(&v));
        vouchers.insert(v.id, v);
    }
    postings.sort_by_key(|p| (p.date, p.voucher));
    Ok(Books {
        company: Company {
            entity_kind: EntityKind::Company,
            fy_start: begin,
            books_begin: begin,
            ..company()?
        },
        masters: rich_masters(shape)?,
        vouchers: vouchers.into(),
        postings: postings.into(),
        stock_moves: Vec::new().into(),
    })
}

/// Interest on every party ledger: bill by bill, or on the balance; 18 percent of a 365-day year,
/// rounded to a paisa.
pub(crate) fn interest_terms(books: &Books, basis: InterestBasis) -> Terms {
    let terms = InterestTerms {
        basis,
        count_day_added: false,
        count_day_deducted: false,
        balances: InterestBalances::All,
        rates: vec![InterestRate {
            start: match basis {
                InterestBasis::Balance => RateStart::Always,
                InterestBasis::Bills => RateStart::PastDue(1),
            },
            percent: Rate(Decimal::from(18)),
            style: InterestStyle::Year365,
        }],
        rounding: Some(InterestRounding {
            method: InterestRoundingMethod::Normal,
            limit: Paise::new(1),
        }),
        free_bills: Vec::new(),
    };
    let parties = books
        .masters
        .ledgers
        .keys()
        .filter(|id| id.0 >= DEBTOR_BASE);
    parties.map(|id| (*id, terms.clone())).collect()
}

/// The MSME details of every second creditor.
pub(crate) fn msme_facts(shape: Shape) -> Result<SupplierFacts, SynthError> {
    let mut out = SupplierFacts::new();
    for at in (0..shape.creditors).step_by(2) {
        let fact = MsmeFact {
            from: books_begin()?,
            class: EnterpriseClass::Small,
            udyam: Some(format!("UDYAM-MH-00-{at:07}")),
            trader: Some(false),
            agreed_days: (at % 4 == 0).then_some(45),
        };
        let history = MsmeHistory::new(vec![fact]).map_err(SynthError::Master)?;
        out.insert(creditor_id(shape, at), history);
    }
    Ok(out)
}

/// One bank rate for the whole of the books.
pub(crate) fn bank_rates() -> Result<BankRates, SynthError> {
    BankRates::new(vec![BankRate {
        from: books_begin()?,
        percent: Decimal::new(65, 1),
    }])
    .map_err(SynthError::Master)
}

/// A Schedule III head for each group with a ledger in it.
pub(crate) fn schedule3_mapping(books: &Books) -> Mapping {
    let heads = [
        (ReservedGroup::SalesAccounts, Head::RevenueFromOperations),
        (
            ReservedGroup::PurchaseAccounts,
            Head::PurchasesOfStockInTrade,
        ),
        (ReservedGroup::BankAccounts, Head::CashAndCashEquivalents),
        (ReservedGroup::CashInHand, Head::CashAndCashEquivalents),
        (ReservedGroup::DutiesAndTaxes, Head::OtherCurrentLiabilities),
        (ReservedGroup::SundryDebtors, Head::TradeReceivables),
        (ReservedGroup::SundryCreditors, Head::TradePayablesOthers),
    ];
    let mut mapping = Mapping::default();
    for (reserved, head) in heads {
        let mut groups = books.masters.groups.values();
        if let Some(group) = groups.find(|g| g.reserved == Some(reserved)) {
            mapping.heads.insert(Target::Group(group.id), head);
        }
    }
    mapping
}

/// December 2025, a month with its full share of vouchers.
pub(crate) fn december() -> Result<Period, SynthError> {
    let day =
        |d| Date::from_calendar_date(2025, time::Month::December, d).map_err(|_| SynthError::Date);
    Ok(Period::new(day(1)?, day(31)?)?)
}

/// A sale on credit to the first debtor on `date`, not in the books.
pub(crate) fn fresh_sale(shape: Shape, date: Date) -> Result<Voucher, SynthError> {
    let mut v = rich_voucher(shape, 0)?;
    v.id = VoucherId(shape.vouchers.saturating_add(1));
    v.date = date;
    v.number = None;
    v.ledger_lines = bill_lines(shape.vouchers, debtor_id(shape, 0), true)?.into();
    Ok(v)
}
