//! The sample company with a foreign currency: Godavari Drip & Pump Works as [`crate::create`]
//! builds it, with US dollars, a dollar bank account and one export bill. It is the company of the
//! mock's `forex.*` states (`design/mock-v2/index.html`, `FX_ROWS`).
//!
//! On top of the sample, posted through the API so every figure on screen is the engine's:
//!
//! - the currency `$` (USD, 2 decimal places) with a Standard Rate of 84 on 20 Nov 2026,
//!   the sample's last voucher date and so the day its reports open as at;
//! - the ledgers Dollar Account (Bank Accounts, kept in USD), Gulf Agro Imports (Sundry Debtors,
//!   bill by bill), Export sales (Sales Accounts) and Forex Gain/Loss (Indirect Expenses);
//! - 12 Nov 2026, a contra: Dollar Account Dr 41,000.00 ($500 at 82) from Saptagiri Commercial
//!   Bank A/c;
//! - 14 Nov 2026, a journal: Gulf Agro Imports Dr 83,000.00 ($1,000 at 83, new bill GAI/01) to
//!   Export sales.
//!
//! Hand check at 84 on 20 Nov 2026: the Dollar Account's $500 is worth 42,000.00, 1,000.00 more
//! than its 41,000.00, so the forex ledger takes 1,000.00 Cr (a gain); GAI/01's $1,000 is worth
//! 84,000.00 against 83,000.00, 1,000.00 Cr; the total is 2,000.00 Cr.
//!
//! A contra and a journal, so the sample's next sales, payment and receipt numbers stay as they
//! are.

use std::collections::BTreeMap;
use std::path::Path;

use ledgerly_api::{Api, Command, CreatedId, CurrencyCommand, DatedRates};
use ledgerly_core::{
    Clock, CurrencyId, Date, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books, Currency, ForexAmount,
    ForexTarget, Ledger, LedgerCurrency, LedgerLine, LineForex, ReservedGroup, Voucher,
    VoucherMode, VoucherStatus,
};
use time::macros::date;

use crate::SampleError;

/// The dollar bank account.
pub const DOLLAR_ACCOUNT: &str = "Dollar Account";
/// The party with the export bill.
pub const PARTY: &str = "Gulf Agro Imports";
/// The forex gain/loss ledger.
pub const FOREX_LEDGER: &str = "Forex Gain/Loss";

fn step(what: &str) -> impl FnOnce(ledgerly_api::ApiError) -> SampleError + '_ {
    move |e| SampleError::Api {
        what: what.to_owned(),
        source: Box::new(e),
    }
}

fn accept<T>(what: &str, outcome: Outcome<T>) -> Result<T, SampleError> {
    match outcome {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => Err(SampleError::Unsupported {
            what: format!("{what}: {}", u.what),
            reason: u.reason,
        }),
    }
}

fn run(
    api: &mut Api,
    what: &str,
    cmd: Command,
) -> Result<ledgerly_api::CommandResult, SampleError> {
    accept(what, api.execute(cmd).map_err(step(what))?)
}

fn bad(reason: String) -> SampleError {
    SampleError::Value {
        field: "forex sample".to_owned(),
        reason,
    }
}

fn books(api: &Api) -> Result<Books, SampleError> {
    accept(
        "reading the books",
        api.books().map_err(step("reading the books"))?,
    )
}

fn ledger_named(books: &Books, name: &str) -> Result<LedgerId, SampleError> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
        .ok_or_else(|| bad(format!("the sample has no ledger named {name}")))
}

fn new_ledger(name: &str, group: ReservedGroup, bill_wise: bool) -> Result<Ledger, SampleError> {
    let group = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .map(|g| g.id)
        .ok_or_else(|| bad(format!("no reserved group {group:?}")))?;
    Ok(Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: bill_wise.then_some(BillWiseConfig {
            default_credit_days: None,
        }),
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
    })
}

fn created_ledger(api: &mut Api, ledger: Ledger) -> Result<LedgerId, SampleError> {
    let name = ledger.name.clone();
    match run(api, &name, Command::CreateLedger(ledger))?.created {
        Some(CreatedId::Ledger(id)) => Ok(id),
        other => Err(bad(format!("creating {name} gave {other:?}"))),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        ineligible_itc: None,
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
        bank: None,
    }
}

fn dollars(currency: CurrencyId, amount: i64, rate: i64) -> ForexAmount {
    ForexAmount {
        currency,
        amount: Decimal::from(amount),
        rate: Rate(Decimal::from(rate)),
    }
}

fn voucher(
    books: &Books,
    base: BaseVoucherKind,
    on: Date,
    lines: Vec<LedgerLine>,
    forex: Vec<LineForex>,
) -> Result<Voucher, SampleError> {
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base && t.active)
        .map(|t| t.id)
        .ok_or_else(|| bad(format!("the sample has no {base:?} voucher type")))?;
    Ok(Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        series: None,
        date: on,
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines,
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        forex: forex.into(),
        additional_costs: Vec::new().into(),
    })
}

/// Builds the sample company with US dollars in a new file at `path`. The file must not exist.
///
/// # Errors
/// [`SampleError`] when the seed is bad, or the API or the engine refuses a step.
pub fn create_with_forex(path: &Path, clock: Clock) -> Result<Api, SampleError> {
    let mut api = crate::create(path, clock)?;
    let usd = Currency {
        id: CurrencyId(0),
        symbol: "$".to_owned(),
        formal_name: "USD".to_owned(),
        iso_code: "USD".to_owned(),
        decimal_places: 2,
        show_in_millions: true,
        suffix_symbol: false,
        space_between: true,
        word_after_decimal: "Cent".to_owned(),
        words_decimal_places: 2,
        rates: Vec::new(),
        tally: None,
    };
    let usd = match run(
        &mut api,
        "currency",
        Command::Currency(CurrencyCommand::Create(usd)),
    )?
    .created
    {
        Some(CreatedId::Currency(id)) => id,
        other => return Err(bad(format!("creating the currency gave {other:?}"))),
    };
    run(
        &mut api,
        "rates of exchange",
        Command::Currency(CurrencyCommand::SetRates {
            date: date!(2026 - 11 - 20),
            rates: vec![DatedRates {
                currency: usd,
                standard: Some(Rate(Decimal::from(84))),
                selling: None,
                buying: None,
                tt_buying: None,
            }],
        }),
    )?;
    let account = new_ledger(DOLLAR_ACCOUNT, ReservedGroup::BankAccounts, false)?;
    let account_id = created_ledger(&mut api, account.clone())?;
    run(
        &mut api,
        DOLLAR_ACCOUNT,
        Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(Ledger {
                id: account_id,
                ..account
            }),
            currency: Some(LedgerCurrency {
                ledger: account_id,
                currency: usd,
                opening: None,
            }),
        }),
    )?;
    let party = created_ledger(
        &mut api,
        new_ledger(PARTY, ReservedGroup::SundryDebtors, true)?,
    )?;
    let sales = created_ledger(
        &mut api,
        new_ledger("Export sales", ReservedGroup::SalesAccounts, false)?,
    )?;
    created_ledger(
        &mut api,
        new_ledger(FOREX_LEDGER, ReservedGroup::IndirectExpenses, false)?,
    )?;
    post_vouchers(&mut api, usd, account_id, party, sales)?;
    Ok(api)
}

/// Posts the sample's two vouchers in dollars: the contra into the Dollar Account and the export
/// journal on Gulf Agro Imports.
fn post_vouchers(
    api: &mut Api,
    usd: CurrencyId,
    account_id: LedgerId,
    party: LedgerId,
    sales: LedgerId,
) -> Result<(), SampleError> {
    let b = books(api)?;
    let bank = ledger_named(&b, "Saptagiri Commercial Bank A/c")?;
    // $500 at 82 = 41,000.00.
    let contra = voucher(
        &b,
        BaseVoucherKind::Contra,
        date!(2026 - 11 - 12),
        vec![
            by_transfer(line(
                account_id,
                SignedAmount::dr(Paise::new(4_100_000)),
                Vec::new(),
            )),
            by_transfer(line(
                bank,
                SignedAmount::cr(Paise::new(4_100_000)),
                Vec::new(),
            )),
        ],
        vec![LineForex {
            target: ForexTarget::Line(0),
            amount: dollars(usd, 500, 82),
        }],
    )?;
    run(api, "dollar contra", Command::PostVoucher(contra))?;
    // $1,000 at 83 = 83,000.00.
    let amount = SignedAmount::dr(Paise::new(8_300_000));
    let bill = BillAllocation {
        kind: BillRefKind::New,
        name: "GAI/01".to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    };
    let journal = voucher(
        &b,
        BaseVoucherKind::Journal,
        date!(2026 - 11 - 14),
        vec![
            line(party, amount, vec![bill]),
            line(sales, SignedAmount::cr(Paise::new(8_300_000)), Vec::new()),
        ],
        vec![
            LineForex {
                target: ForexTarget::Line(0),
                amount: dollars(usd, 1000, 83),
            },
            LineForex {
                target: ForexTarget::Bill(0, 0),
                amount: dollars(usd, 1000, 83),
            },
        ],
    )?;
    run(api, "export journal", Command::PostVoucher(journal))?;
    Ok(())
}

/// `l` on a bank ledger with its bank details: an electronic transfer the sample names no kind
/// for, not yet cleared (round s32: the engine matches a voucher to the bank only through them).
fn by_transfer(mut l: LedgerLine) -> LedgerLine {
    use ledgerly_model::{BankAllocation, InstrumentKind};
    l.bank = Some(Box::new(BankAllocation {
        instrument: InstrumentKind::Other,
        instrument_number: None,
        instrument_date: None,
        bank_date: None,
        favouring: None,
    }));
    l
}
