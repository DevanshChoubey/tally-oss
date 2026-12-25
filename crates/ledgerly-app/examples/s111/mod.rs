//! The states of round s111: the reports, forms and choice lists it added, on companies that have
//! what each needs, with a party name as long as names get and amounts in crores.

use egui::{Key, Modifiers};
use ledgerly_api::schedule3_form::{Head, Target};
use ledgerly_api::{
    AnalysisKind, Api, Books, Command, CostClass, CostClassPart, CurrencyStatement, ReportKind,
};
use ledgerly_app::screens::report_view::{ReportSource, ReportViewScreen};
use ledgerly_app::shell::navigate;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{
    Date, Decimal, LedgerId, Outcome, Paise, Period, Rate, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BankRate, BankRates, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig,
    EnterpriseClass, InterestBalances, InterestBasis, InterestRate, InterestRounding,
    InterestRoundingMethod, InterestStyle, InterestTerms, LedgerLine, MsmeFact, MsmeHistory,
    RateStart, ReservedGroup,
};
use time::macros::date;

use super::{
    ESC, Fixture, NONE, Path, SELECT_ALL, Shot, billed, buyer, cr, dr, godavari_company_file,
    ledger, line, run, sale, sample_clock, shot, voucher,
};

/// The company files of these states.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Books111 {
    /// The forex sample with a customer of a long name who owes crores, charges on a sale and a
    /// journal over many ledgers, interest settings, MSME entries, bank rates, a scenario with a
    /// memorandum voucher, and a Schedule III head for everything.
    Full,
    /// The cost centre sample with two cost centre classes.
    CostClasses,
    /// The sample whose suppliers were paid in the next financial year, after the last day to pay.
    PaidNextYear,
}

const LONG_PARTY: &str =
    "Shri Chhatrapati Sambhajinagar Zilla Krishi Upkaran Vitaran Sahakari Sanstha Maryadit";

impl Books111 {
    pub(super) fn open(self, dir: &Path) -> Api {
        match self {
            Books111::Full => full(dir),
            Books111::CostClasses => cost_classes(dir),
            Books111::PaidNextYear => paid_next_year(dir),
        }
    }
}

fn books(api: &Api) -> Books {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are not readable");
    };
    books.clone()
}

fn named(books: &Books, name: &str) -> LedgerId {
    let mut all = books.masters.ledgers.values();
    all.find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no ledger {name}"))
        .id
}

fn accepted<T>(outcome: Outcome<T>) -> T {
    match outcome {
        Outcome::Value(value) => value,
        Outcome::Unsupported(u) => panic!("setup refused: {}", u.reason),
    }
}

/// `line` with paise added to its whole rupees.
fn paise(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    line(ledger, amount)
}

fn full(dir: &Path) -> Api {
    let path = dir.join("snapshot-s111.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::forex::create_with_forex(&path, sample_clock()).unwrap();
    let start = books(&api);
    let free = start.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let long = LedgerId(free);
    let mut party = buyer(long, LONG_PARTY, "27ABCPS1234F1Z", 27);
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: Some(45),
    });
    run(&mut api, Command::CreateLedger(party));
    let charges = [
        "Packing and forwarding recovered",
        "Freight outward recovered from customers",
        "Transit insurance recovered",
        "Installation and commissioning income",
        "Annual maintenance contract income",
        "Testing and certification charges recovered",
    ];
    for (at, name) in (1..).zip(charges) {
        let income = ledger(LedgerId(free + at), name, ReservedGroup::IndirectIncomes);
        run(&mut api, Command::CreateLedger(income));
    }
    let id = |name: &str| named(&start, name);
    let next = start.vouchers.keys().map(|v| v.0).max().unwrap() + 1;
    // 12,34,56,789.50 in all: 10,46,24,398.73 of sales with 9% and 9% of tax is
    // 12,34,56,790.51 (94,16,195.89 twice), less 1.01 rounded off.
    let owed = SignedAmount::dr(Paise::new(12_345_678_950));
    let crore = sale(
        next,
        date!(2026 - 11 - 16),
        long,
        27,
        vec![
            billed(paise(long, owed), "SI/0416", 45),
            paise(id("Sales"), SignedAmount::cr(Paise::new(10_462_439_873))),
            paise(id("CGST"), SignedAmount::cr(Paise::new(941_619_589))),
            paise(id("SGST"), SignedAmount::cr(Paise::new(941_619_589))),
            paise(id("Round off"), SignedAmount::dr(Paise::new(101))),
        ],
    );
    run(&mut api, Command::PostVoucher(crore));
    let mut lines = vec![
        billed(dr(id("Mehta Agro Industries"), 1_18_000), "SI/0419", 30),
        cr(id("Sales"), 1_00_000),
    ];
    for at in 1..=6 {
        lines.push(cr(LedgerId(free + at), 3_000));
    }
    let many = sale(
        next + 1,
        date!(2026 - 11 - 19),
        id("Mehta Agro Industries"),
        27,
        lines,
    );
    run(&mut api, Command::PostVoucher(many));
    let memo = voucher(
        next + 2,
        BaseVoucherKind::Memorandum,
        date!(2026 - 11 - 21),
        vec![dr(id("Rent"), 45_000), cr(id("Cash"), 45_000)],
    );
    run(&mut api, Command::PostVoucher(memo));
    interest(&mut api, &start, long);
    msme(&mut api, &start);
    let types = start.masters.voucher_types.values();
    let types: Vec<_> = types
        .filter(|t| {
            matches!(
                t.base,
                BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal
            )
        })
        .map(|t| t.id)
        .collect();
    accepted(
        api.add_scenario("If the Diwali rent and orders go through", &types)
            .unwrap(),
    );
    map_heads(&mut api);
    api
}

fn rate(start: RateStart, percent: i64, style: InterestStyle) -> InterestRate {
    InterestRate {
        start,
        percent: Rate(Decimal::from(percent)),
        style,
    }
}

fn interest(api: &mut Api, books: &Books, long: LedgerId) {
    let rupee = Some(InterestRounding {
        method: InterestRoundingMethod::Normal,
        limit: Paise::new(100),
    });
    let terms = |basis, balances, rates, rounding| InterestTerms {
        basis,
        count_day_added: false,
        count_day_deducted: false,
        balances,
        rates,
        rounding,
        free_bills: Vec::new(),
    };
    let always = |percent, style| rate(RateStart::Always, percent, style);
    let year = InterestStyle::Year365;
    let mut set = |ledger, terms: InterestTerms| {
        accepted(api.set_interest_terms(ledger, Some(&terms)).unwrap());
    };
    set(
        named(books, "Shree Ganesh Traders"),
        terms(
            InterestBasis::Bills,
            InterestBalances::Debit,
            vec![
                rate(RateStart::PastDue(1), 18, year),
                rate(RateStart::PastDue(31), 24, year),
            ],
            rupee,
        ),
    );
    set(
        long,
        terms(
            InterestBasis::Balance,
            InterestBalances::All,
            vec![always(18, year)],
            rupee,
        ),
    );
    set(
        named(books, "Mula Valley Co-op Bank, term loan"),
        terms(
            InterestBasis::Balance,
            InterestBalances::Credit,
            vec![
                always(11, InterestStyle::CalendarYear),
                rate(
                    RateStart::On(date!(2026 - 10 - 01)),
                    12,
                    InterestStyle::CalendarYear,
                ),
            ],
            rupee,
        ),
    );
    // With no rounding, a part of a paisa is refused.
    set(
        named(books, "Kaveri Packaging Pvt Ltd"),
        terms(
            InterestBasis::Balance,
            InterestBalances::Credit,
            vec![always(18, year)],
            None,
        ),
    );
}

fn msme(api: &mut Api, books: &Books) {
    for (name, class, udyam) in [
        (
            "Kaveri Packaging Pvt Ltd",
            EnterpriseClass::Micro,
            Some("UDYAM-KR-20-0000001"),
        ),
        (
            "Nilgiri Steel Traders",
            EnterpriseClass::Small,
            Some("UDYAM-KR-03-0000002"),
        ),
        ("Vardhaman Logistics", EnterpriseClass::None, None),
        ("Rupa Polymers", EnterpriseClass::None, None),
    ] {
        let history = MsmeHistory::new(vec![MsmeFact {
            from: date!(2026 - 04 - 01),
            class,
            udyam: udyam.map(str::to_owned),
            trader: udyam.map(|_| false),
            agreed_days: None,
        }]);
        accepted(
            api.set_msme_supplier(named(books, name), &history.unwrap())
                .unwrap(),
        );
    }
    let rates = BankRates::new(vec![
        BankRate {
            from: date!(2025 - 04 - 01),
            percent: Decimal::new(625, 2),
        },
        BankRate {
            from: date!(2026 - 06 - 05),
            percent: Decimal::new(6, 0),
        },
    ]);
    api.set_msme_bank_rates(&rates.unwrap()).unwrap();
}

/// A head for every group with ledgers and for the stock.
fn map_heads(api: &mut Api) {
    let all = books(api);
    let heads = [
        (ReservedGroup::CapitalAccount, Head::ShareCapital),
        (ReservedGroup::SecuredLoans, Head::LongTermBorrowings),
        (ReservedGroup::SundryCreditors, Head::TradePayablesByClass),
        (ReservedGroup::DutiesAndTaxes, Head::OtherCurrentLiabilities),
        (ReservedGroup::Provisions, Head::ShortTermProvisions),
        (ReservedGroup::FixedAssets, Head::PropertyPlantEquipment),
        (ReservedGroup::SundryDebtors, Head::TradeReceivables),
        (ReservedGroup::CashInHand, Head::CashAndCashEquivalents),
        (ReservedGroup::BankAccounts, Head::CashAndCashEquivalents),
        (
            ReservedGroup::LoansAndAdvancesAsset,
            Head::ShortTermLoansAndAdvances,
        ),
        (ReservedGroup::SalesAccounts, Head::RevenueFromOperations),
        (
            ReservedGroup::PurchaseAccounts,
            Head::PurchasesOfStockInTrade,
        ),
        (ReservedGroup::DirectExpenses, Head::OtherExpenses),
        (ReservedGroup::IndirectExpenses, Head::OtherExpenses),
        (ReservedGroup::IndirectIncomes, Head::OtherIncome),
    ];
    for (group, head) in heads {
        let target = Target::Group(super::group(group));
        accepted(api.set_schedule3_head(target, Some(head)).unwrap());
    }
    for (name, head) in [
        ("Salaries", Head::EmployeeBenefits),
        ("Staff welfare", Head::EmployeeBenefits),
        ("Interest on term loan", Head::FinanceCosts),
        ("Depreciation", Head::DepreciationAndAmortisation),
    ] {
        let target = Target::Ledger(named(&all, name));
        accepted(api.set_schedule3_head(target, Some(head)).unwrap());
    }
    accepted(
        api.set_schedule3_head(Target::AllStock, Some(Head::ChangesInInventories))
            .unwrap(),
    );
}

fn cost_classes(dir: &Path) -> Api {
    let path = dir.join("snapshot-s111-cost.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api =
        ledgerly_sample::cost_centres::create_with_cost_centres(&path, sample_clock()).unwrap();
    let all = books(&api);
    let class = |name: &str, parts: &[(&str, i64)]| CostClass {
        name: name.to_owned(),
        parts: parts
            .iter()
            .map(|&(centre, percent)| {
                let mut centres = all.masters.cost_centres.values();
                CostClassPart {
                    centre: centres.find(|c| c.name == centre).unwrap().id,
                    name: centre.to_owned(),
                    percent: Decimal::new(percent, 1),
                }
            })
            .collect(),
    };
    for class in [
        class(
            "Branch offices, half each",
            &[("Pune", 500), ("Nashik", 500)],
        ),
        class(
            "Shared services by floor area",
            &[("Pune", 625), ("Nashik", 250), ("Head office", 125)],
        ),
    ] {
        accepted(api.set_cost_class(None, class).unwrap());
    }
    api
}

fn paid_next_year(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let all = books(&api);
    let next = all.vouchers.keys().map(|v| v.0).max().unwrap() + 1;
    msme(&mut api, &all);
    let cash = named(&all, "Cash");
    for (at, name, bill, rupees) in [
        (0, "Kaveri Packaging Pvt Ltd", "KP/2198", 1_64_300),
        (1, "Nilgiri Steel Traders", "NST/1102", 2_00_150),
    ] {
        let mut party = dr(named(&all, name), rupees);
        party.bills = vec![BillAllocation {
            kind: BillRefKind::Against,
            name: bill.to_owned(),
            due_date: None,
            credit_days: None,
            amount: party.amount,
        }]
        .into();
        let mut paid = voucher(
            next + at,
            BaseVoucherKind::Payment,
            date!(2027 - 06 - 25),
            vec![party, cr(cash, rupees)],
        );
        paid.id = VoucherId(next + at);
        run(&mut api, Command::PostVoucher(paid));
    }
    api
}

fn books_of(ctx: &AppCtx) -> &Books {
    ctx.books.as_ref().expect("the company is open")
}

fn report(ctx: &AppCtx, kind: ReportKind) -> Box<dyn Screen> {
    navigate::open_report(kind, ctx).unwrap()
}

fn analysis(ctx: &AppCtx, kind: AnalysisKind) -> Box<dyn Screen> {
    report(ctx, ReportKind::Analysis(kind))
}

/// The screen of the palette's row `key`.
macro_rules! row {
    ($key:expr) => {
        |ctx| {
            let target = ledgerly_app::palette::PaletteTarget::Report($key.to_owned());
            navigate::open_target(&target, ctx).unwrap()
        }
    };
}

/// The vouchers of a register between two days.
fn register(ctx: &AppCtx, kind: BaseVoucherKind, from: Date, to: Date) -> Box<dyn Screen> {
    let mut params =
        ledgerly_api::default_report_params(ReportKind::Register(kind), books_of(ctx)).unwrap();
    params.period = Period::new(from, to).unwrap();
    Box::new(ReportViewScreen::worker(ReportSource::worker(params)).unwrap())
}

fn november(ctx: &AppCtx) -> Box<dyn Screen> {
    register(
        ctx,
        BaseVoucherKind::Sales,
        date!(2026 - 11 - 01),
        date!(2026 - 11 - 30),
    )
}

/// `kind` for the financial year 2027-28.
fn next_year(ctx: &AppCtx, kind: AnalysisKind) -> Box<dyn Screen> {
    let mut params =
        ledgerly_api::default_report_params(ReportKind::Analysis(kind), books_of(ctx)).unwrap();
    params.period = Period::new(date!(2027 - 04 - 01), date!(2028 - 03 - 31)).unwrap();
    params.as_of = params.period.to();
    Box::new(ReportViewScreen::worker(ReportSource::worker(params)).unwrap())
}

fn in_dollars(ctx: &AppCtx, statement: CurrencyStatement) -> Box<dyn Screen> {
    let usd = *books_of(ctx).masters.currencies.keys().next().unwrap();
    analysis(
        ctx,
        AnalysisKind::InCurrency(statement, usd, Rate(Decimal::new(8450, 2))),
    )
}

fn altering(ctx: &AppCtx, name: &str) -> Box<dyn Screen> {
    let id = named(books_of(ctx), name);
    Box::new(ledgerly_app::screens::masters::MastersScreen::altering_ledger(id))
}

const FULL: Fixture = Fixture::S111(Books111::Full);
const COST: Fixture = Fixture::S111(Books111::CostClasses);
const NEXT_YEAR: Fixture = Fixture::S111(Books111::PaidNextYear);
const ENTER: (Key, Modifiers) = (Key::Enter, NONE);
const ALT_C: (Key, Modifiers) = (Key::C, Modifiers::ALT);
const SAVE: (Key, Modifiers) = (Key::A, Modifiers::COMMAND);

type Open = fn(&AppCtx) -> Box<dyn Screen>;

/// A state that starts on the screen `open` gives.
fn on(state: &'static str, company: Fixture, open: Open) -> Shot {
    shot(state, &[]).on(company).open_with(open).wait(40)
}

pub(super) fn shots() -> Vec<Shot> {
    let mut all = Vec::new();
    all.extend(parties());
    all.extend(outstanding_and_cash());
    all.extend(registers());
    all.extend(scenarios());
    all.extend(schedule3());
    all.extend(costs());
    all.extend(interest_states());
    all.extend(currency());
    all
}

fn parties() -> Vec<Shot> {
    let ledger = |state, company| {
        on(state, company, |ctx| {
            altering(ctx, "Kaveri Packaging Pvt Ltd")
        })
        .wait(30)
    };
    vec![
        ledger("masters.ledger-party-terms", FULL).scroll_until_shown(
            "Udyam number",
            1,
            "More details",
        ),
        ledger("masters.ledger-party-terms-error", FULL)
            .scroll_until_shown("Udyam number", 1, "More details")
            .click_named("MSME details from")
            .press(&[SELECT_ALL])
            .type_text("31-31-2026")
            .press(&[SAVE])
            .wait(20),
        on(
            "msme.bank-rates-empty",
            Fixture::Godavari,
            row!(navigate::MSME_BANK_RATES_KEY),
        ),
        on("msme.bank-rates", FULL, row!(navigate::MSME_BANK_RATES_KEY)),
        on(
            "msme.bank-rates-error",
            Fixture::Godavari,
            row!(navigate::MSME_BANK_RATES_KEY),
        )
        .type_text("1 April 2025 at 6.25 per cent")
        .press(&[SAVE])
        .wait(20),
        on("msme.interest", FULL, row!("msme-interest")),
        on("msme.interest-late", NEXT_YEAR, |ctx| {
            next_year(ctx, AnalysisKind::MsmeInterest)
        }),
        on(
            "msme.interest-empty",
            Fixture::Godavari,
            row!("msme-interest"),
        ),
        on(
            "msme.interest-no-entry",
            Fixture::Blank,
            row!("msme-interest"),
        ),
        on("msme.deductions-paid", NEXT_YEAR, |ctx| {
            next_year(ctx, AnalysisKind::MsmePaidLater)
        }),
        on(
            "msme.deductions-paid-empty",
            Fixture::Godavari,
            row!("msme-paid-later"),
        ),
    ]
}

fn outstanding_and_cash() -> Vec<Shot> {
    let receivable: Open = |ctx| report(ctx, ReportKind::Outstanding { receivable: true });
    let payable: Open = |ctx| report(ctx, ReportKind::Outstanding { receivable: false });
    let f6 = (Key::F6, NONE);
    let by_bill = [f6, (Key::ArrowDown, NONE), ENTER];
    vec![
        on("outstandings.ageing-method", FULL, receivable).press(&[f6]),
        on("outstandings.by-bill-date", FULL, receivable)
            .press(&by_bill)
            .wait(30),
        on("outstandings.payables-by-bill-date", FULL, payable)
            .press(&by_bill)
            .wait(30),
        on("cash-bank-book.default", FULL, row!("cash-bank-book")),
        on(
            "cash-bank-book.empty",
            Fixture::Blank,
            row!("cash-bank-book"),
        ),
        on(
            "cash-flow-projection.default",
            FULL,
            row!(navigate::CASH_PROJECTION_KEY),
        ),
        on(
            "cash-flow-projection.all",
            FULL,
            row!(navigate::CASH_PROJECTION_ALL_KEY),
        ),
        on(
            "cash-flow-projection.empty",
            Fixture::Blank,
            row!(navigate::CASH_PROJECTION_KEY),
        ),
    ]
}

fn registers() -> Vec<Shot> {
    let f8 = (Key::F8, NONE);
    let extract = (Key::F8, Modifiers::ALT);
    vec![
        on("registers.sales-vouchers", FULL, november),
        on("registers.columnar-form", FULL, november).press(&[f8]),
        on("registers.columnar-form-list", FULL, november)
            .press(&[f8, (Key::ArrowDown, NONE)])
            .wait(10),
        on("registers.columnar", FULL, november)
            .press(&[f8, SAVE])
            .wait(30),
        on("registers.columnar-details", FULL, november)
            .press(&[f8])
            .click_named("Address")
            .click_named("Narration")
            .press(&[SAVE])
            .wait(30),
        on("registers.columnar-narrow", FULL, |ctx| {
            register(
                ctx,
                BaseVoucherKind::Contra,
                date!(2026 - 11 - 01),
                date!(2026 - 11 - 30),
            )
        })
        .press(&[f8, SAVE])
        .wait(30),
        on("registers.columnar-journals", FULL, |ctx| {
            register(
                ctx,
                BaseVoucherKind::Journal,
                date!(2026 - 04 - 01),
                date!(2026 - 11 - 30),
            )
        })
        .press(&[f8, SAVE])
        .wait(30),
        on("registers.extract", FULL, november)
            .press(&[extract])
            .wait(30),
        on("registers.extract-ledgers", FULL, november)
            .press(&[extract])
            .wait(30)
            .press(&[(Key::F1, Modifiers::ALT)])
            .wait(30),
        on("registers.columnar-empty", FULL, |ctx| {
            register(
                ctx,
                BaseVoucherKind::DebitNote,
                date!(2026 - 11 - 01),
                date!(2026 - 11 - 30),
            )
        })
        .press(&[f8, SAVE])
        .wait(30),
        on("registers.columnar-print", FULL, november)
            .press(&[f8, SAVE])
            .wait(30)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(60),
        on("registers.extract-print", FULL, november)
            .press(&[extract])
            .wait(30)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(60),
        on("registers.columnar-one-print", FULL, |ctx| {
            register(
                ctx,
                BaseVoucherKind::Contra,
                date!(2026 - 11 - 01),
                date!(2026 - 11 - 30),
            )
        })
        .press(&[f8, SAVE])
        .wait(30)
        .press(&[(Key::P, Modifiers::COMMAND)])
        .wait(60),
        on("trial-balance.auto-column-years", FULL, |ctx| {
            report(ctx, ReportKind::TrialBalance)
        })
        .press(&[(Key::N, Modifiers::ALT)])
        .wait(10),
        on("trial-balance.half-yearly", FULL, |ctx| {
            report(ctx, ReportKind::TrialBalance)
        })
        .press(&[
            (Key::N, Modifiers::ALT),
            (Key::ArrowDown, NONE),
            (Key::ArrowDown, NONE),
            (Key::ArrowDown, NONE),
            (Key::ArrowDown, NONE),
            ENTER,
        ])
        .wait(40),
    ]
}

fn scenarios() -> Vec<Shot> {
    let screen: Open = row!(navigate::SCENARIOS_KEY);
    let trial: Open = |ctx| report(ctx, ReportKind::TrialBalance);
    let alt_s = (Key::S, Modifiers::ALT);
    vec![
        on("scenarios.empty", Fixture::Godavari, screen),
        on("scenarios.default", FULL, screen),
        on("scenarios.form", Fixture::Godavari, screen).press(&[ALT_C]),
        on("scenarios.form-error", Fixture::Godavari, screen)
            .press(&[ALT_C])
            .type_text("If the orders go through")
            .press(&[SAVE])
            .wait(20),
        on("scenarios.report-list", FULL, trial)
            .press(&[alt_s])
            .wait(20),
        on("scenarios.report", FULL, trial)
            .press(&[alt_s])
            .wait(20)
            .press(&[(Key::ArrowDown, NONE), ENTER])
            .wait(40),
        on("scenarios.report-none", Fixture::Godavari, trial)
            .press(&[alt_s])
            .wait(30),
    ]
}

fn schedule3() -> Vec<Shot> {
    let heads: Open = row!(navigate::SCHEDULE3_HEADS_KEY);
    let sheet: Open = row!(navigate::SCHEDULE3_SHEET_KEY);
    let profit: Open = row!(navigate::SCHEDULE3_PROFIT_KEY);
    vec![
        on("schedule3.heads", FULL, heads),
        on("schedule3.heads-unmapped", Fixture::Godavari, heads),
        on("schedule3.heads-form", Fixture::Godavari, heads)
            .press(&[ENTER, (Key::ArrowDown, NONE)]),
        on("schedule3.heads-form-error", Fixture::Godavari, heads)
            .press(&[ALT_C, SAVE])
            .wait(10),
        on("schedule3.part-form", FULL, heads).press(&[(Key::P, Modifiers::ALT)]),
        on("schedule3.balance-sheet-unmapped", Fixture::Godavari, sheet),
        on("schedule3.balance-sheet", FULL, sheet),
        on("schedule3.balance-sheet-end", FULL, sheet).press(&[(Key::End, NONE)]),
        on(
            "schedule3.profit-and-loss-unmapped",
            Fixture::Godavari,
            profit,
        ),
        on("schedule3.profit-and-loss", FULL, profit),
        on("schedule3.balance-sheet-empty", Fixture::Blank, sheet),
    ]
}

fn costs() -> Vec<Shot> {
    let classes: Open = row!(navigate::COST_CLASSES_KEY);
    let line = |state| {
        shot(state, &[(Key::F5, NONE)])
            .on(COST)
            .wait(10)
            .type_text("Saptagiri")
            .press(&[ENTER])
            .type_text("NEFT")
            .press(&[ENTER, ENTER, ENTER])
            .type_text("Freight")
            .press(&[ENTER])
    };
    vec![
        on("cost-classes.empty", Fixture::GodavariCost, classes),
        on("cost-classes.no-centres", Fixture::Godavari, classes).press(&[ALT_C]),
        on("cost-classes.default", COST, classes),
        on("cost-classes.form", COST, classes).press(&[(Key::ArrowDown, NONE), ENTER]),
        on("cost-classes.form-error", COST, classes)
            .press(&[ALT_C])
            .type_text("Ninety")
            .press(&[ENTER, (Key::ArrowDown, NONE), ENTER])
            .type_text("90")
            .press(&[SAVE])
            .wait(20),
        line("payment.cost-class").type_text("6500").press(&[ENTER]),
        line("payment.cost-class-split")
            .type_text("6500")
            .press(&[ENTER])
            .type_text("Shared services by floor area")
            .press(&[ENTER]),
        line("payment.cost-class-refused")
            .type_text("100.01")
            .press(&[ENTER])
            .type_text("Shared services by floor area")
            .press(&[ENTER]),
    ]
}

fn interest_states() -> Vec<Shot> {
    let settings: Open = row!(navigate::INTEREST_KEY);
    vec![
        on("interest.settings-empty", Fixture::Godavari, settings),
        on("interest.settings", FULL, settings),
        on("interest.settings-form", Fixture::Godavari, settings).press(&[ALT_C]),
        on("interest.settings-form-bills", FULL, settings).press(&[
            (Key::ArrowDown, NONE),
            (Key::ArrowDown, NONE),
            ENTER,
        ]),
        on("interest.settings-form-error", Fixture::Godavari, settings)
            .press(&[ALT_C, SAVE])
            .wait(10),
        on("interest.report", FULL, row!(navigate::INTEREST_REPORT_KEY)),
        on(
            "interest.report-empty",
            Fixture::Godavari,
            row!(navigate::INTEREST_REPORT_KEY),
        ),
        on("interest.ledger", FULL, |ctx| {
            let id = named(books_of(ctx), "Shree Ganesh Traders");
            analysis(ctx, AnalysisKind::LedgerInterest(id))
        }),
        on("interest.ledger-crores", FULL, |ctx| {
            let id = named(books_of(ctx), LONG_PARTY);
            analysis(ctx, AnalysisKind::LedgerInterest(id))
        }),
        on("interest.ledger-refused", FULL, |ctx| {
            let id = named(books_of(ctx), "Kaveri Packaging Pvt Ltd");
            analysis(ctx, AnalysisKind::LedgerInterest(id))
        }),
        on("interest.ledger-no-terms", Fixture::Godavari, |ctx| {
            let id = named(books_of(ctx), "Kaveri Packaging Pvt Ltd");
            analysis(ctx, AnalysisKind::LedgerInterest(id))
        }),
    ]
}

fn currency() -> Vec<Shot> {
    let form: Open = row!(navigate::IN_CURRENCY_KEY);
    vec![
        on("in-currency.none", Fixture::Godavari, form),
        on("in-currency.form", FULL, form),
        on("in-currency.form-error", FULL, form)
            .press(&[SAVE])
            .wait(10),
        on("in-currency.trial-balance", FULL, |ctx| {
            in_dollars(ctx, CurrencyStatement::TrialBalance)
        }),
        on("in-currency.balance-sheet", FULL, |ctx| {
            in_dollars(ctx, CurrencyStatement::BalanceSheet)
        }),
        on("in-currency.profit-and-loss", FULL, |ctx| {
            in_dollars(ctx, CurrencyStatement::ProfitAndLoss)
        }),
        on("in-currency.back", FULL, form).press(&[ESC]),
    ]
}
