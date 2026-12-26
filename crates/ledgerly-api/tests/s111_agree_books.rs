//! Round s111, review: every new report against the ledger, over one company built by hand.
//!
//! Provenance: `derived`. The figures checked against are added up here from the vouchers and
//! opening balances typed below, never read from a report: a ledger's balance is its opening
//! balance and its lines on the vouchers that are in the books (regular and post-dated ones up to
//! the day; no optional, cancelled, memorandum or reversing one: spec section 5, invariant 3).
//!
//! The books begin on 1 October 2027, in the middle of a financial year, and run into a second one;
//! 2028 is a leap year. There are two GSTINs, item invoices and returns, opening bills, an amount on
//! account, a party not kept bill by bill, one that became so later, a supplier billed in dollars
//! and paid at other rates, and a lock at the end of the first year.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_api::schedule3_form::{Head, Target};
use ledgerly_api::{
    AnalysisKind, Api, Cell, ColumnSpec, Columnar, Command, CreatedId, CurrencyCommand,
    CurrencyStatement, Detail, DrillKey, Report, ReportFilter, ReportKind, ReportLayout,
    ReportParams,
};
use ledgerly_core::{
    Clock, CurrencyId, Date, Decimal, DrCr, LedgerId, Outcome, Paise, Period, Qty, Rate,
    SignedAmount, VoucherId,
};
use ledgerly_engine::currency::DatedRates;
use ledgerly_model::{
    BankRate, BankRates, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books,
    Company, CreditTerms, Currency, EnterpriseClass, ForexAmount, ForexTarget, InterestBalances,
    InterestBasis, InterestRate, InterestStyle, InterestTerms, Ledger, LedgerLine, LineForex,
    LineRare, MsmeFact, MsmeHistory, OpeningBill, OpeningStock, RateStart, ReservedGroup, Scenario,
    StockItem, TaxLedgerKind, Unit, UnitKind, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::ForexReport;
use s23_fixture::{
    CGST, COMPANY, IGST, KA_BUYER, MAIN, PURCHASE, SALES, SGST, SUPPLIER, SUPPLIER_GSTIN, UNIT,
    classify_purchases, company, group, gstin_of, invoice, items, ok, party, plain, tax, vtype,
    widget,
};
use time::macros::{date, datetime};

const MAHARASHTRA: &str = "27ABCDE1234F1Z";

const CASH: LedgerId = LedgerId(40);
const BANK: LedgerId = LedgerId(41);
const OVERDRAFT: LedgerId = LedgerId(42);
const CAPITAL: LedgerId = LedgerId(43);
const RENT: LedgerId = LedgerId(44);
const LOAN: LedgerId = LedgerId(45);
/// Bill by bill, with opening bills.
const ASHA: LedgerId = LedgerId(50);
/// Not bill by bill.
const BINA: LedgerId = LedgerId(52);
/// Billed in dollars.
const FOREIGN: LedgerId = LedgerId(54);
const FOREX: LedgerId = LedgerId(55);
/// Made bill by bill after its entries.
const DEVI: LedgerId = LedgerId(56);

const BEGIN: Date = date!(2027 - 10 - 01);

/// First day of the books, a year's end, a leap day, the last day of the first year, the first day
/// of the second, and days in it.
const DAYS: [Date; 8] = [
    date!(2027 - 10 - 01),
    date!(2027 - 12 - 31),
    date!(2028 - 02 - 28),
    date!(2028 - 02 - 29),
    date!(2028 - 03 - 31),
    date!(2028 - 04 - 01),
    date!(2028 - 06 - 30),
    date!(2028 - 08 - 31),
];

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn dr(rupees: i64) -> SignedAmount {
    SignedAmount::dr(rs(rupees))
}

fn cr(rupees: i64) -> SignedAmount {
    SignedAmount::cr(rs(rupees))
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    }
}

fn reference(kind: BillRefKind, name: &str, due: Option<Date>) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: due,
        credit_days: None,
        amount: dr(0),
    }
}

/// `line` wholly on the bill `on`.
fn billed(ledger: LedgerId, amount: SignedAmount, on: Option<BillAllocation>) -> LedgerLine {
    let bills: Vec<BillAllocation> = on
        .into_iter()
        .map(|b| BillAllocation { amount, ..b })
        .collect();
    LedgerLine {
        bills: bills.into(),
        ..line(ledger, amount)
    }
}

fn voucher(id: u64, base: BaseVoucherKind, on: Date, lines: Vec<LedgerLine>) -> Voucher {
    let mut v = invoice(base, VoucherMode::AsVoucher, CASH, None, lines);
    v.id = VoucherId(id);
    v.date = on;
    v.party = None;
    v.number = Some(format!("N{id}").into());
    v
}

fn post(api: &mut Api, v: Voucher) {
    let id = v.id;
    match api.execute(Command::PostVoucher(v)) {
        Ok(Outcome::Value(_)) => {}
        other => panic!("voucher {}: {other:?}", id.0),
    }
}

/// An item invoice, or a return, of `qty` widgets for `rupees` before tax.
fn goods(
    api: &mut Api,
    (id, base, on): (u64, BaseVoucherKind, Date),
    (who, own, place): (LedgerId, &str, u8),
    (qty, rupees): (i64, i64),
    bill: Option<BillAllocation>,
) {
    let ledger = if who == SUPPLIER { PURCHASE } else { SALES };
    let mut v = Voucher {
        id: VoucherId(id),
        date: on,
        number: Some(format!("N{id}").into()),
        reference_date: Some(on),
        inventory_lines: items(qty, rupees * 100, ledger).into(),
        ..invoice(base, VoucherMode::ItemInvoice, who, Some(place), Vec::new())
    };
    v.rare.gst_registration = Some(gstin_of(own));
    let built = ok(api.invoice_gst(&v));
    let mut lines = built.ledger_lines;
    let owed = lines.iter_mut().find(|l| l.ledger == who).unwrap();
    *owed = billed(who, owed.amount, bill);
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(built.stored));
    post(api, v);
}

fn dollars(amount: i64, rate: i64) -> ForexAmount {
    ForexAmount {
        currency: CurrencyId(1),
        amount: Decimal::from(amount),
        rate: Rate(Decimal::from(rate)),
    }
}

/// `v` with `amount` on its line `at` and on the one bill of that line.
fn in_dollars(mut v: Voucher, at: u32, amount: ForexAmount) -> Voucher {
    v.rare.forex = [ForexTarget::Line(at), ForexTarget::Bill(at, 0)]
        .map(|target| LineForex { target, amount })
        .to_vec()
        .into();
    v
}

#[allow(clippy::too_many_lines, reason = "one list of what the company holds")]
fn masters(api: &mut Api) {
    let opened = |id, name, kind, opening| Ledger {
        opening,
        ..plain(id, name, kind)
    };
    let by_bill = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let customer = party(
        KA_BUYER,
        "Ka Buyer",
        ReservedGroup::SundryDebtors,
        "29FGHIJ5678K1Z",
        29,
    );
    let supplier = party(
        SUPPLIER,
        "Supplier",
        ReservedGroup::SundryCreditors,
        SUPPLIER_GSTIN,
        29,
    );
    let kept = |l: Ledger| Ledger {
        bill_wise: by_bill,
        ..l
    };
    let plain_debtor = |id, name| plain(id, name, ReservedGroup::SundryDebtors);
    for l in [
        opened(CASH, "Cash", ReservedGroup::CashInHand, dr(50_000)),
        opened(BANK, "Bank", ReservedGroup::BankAccounts, dr(100_000)),
        opened(OVERDRAFT, "Overdraft", ReservedGroup::BankOd, cr(20_000)),
        // 50,000 + 1,00,000 + 15,000 + 3,000 + stock 10,000 - 20,000 - 40,000 - 7,000.
        opened(
            CAPITAL,
            "Capital",
            ReservedGroup::CapitalAccount,
            cr(111_000),
        ),
        plain(RENT, "Rent", ReservedGroup::IndirectExpenses),
        opened(LOAN, "Term loan", ReservedGroup::Loans, cr(40_000)),
        kept(plain_debtor(ASHA, "Asha")),
        Ledger {
            opening: dr(3_000),
            ..plain_debtor(BINA, "Bina")
        },
        plain_debtor(DEVI, "Devi"),
        kept(plain(FOREIGN, "Foreign", ReservedGroup::SundryCreditors)),
        plain(FOREX, "Forex loss", ReservedGroup::IndirectExpenses),
        kept(customer),
        kept(supplier),
        plain(SALES, "Sales", ReservedGroup::SalesAccounts),
        plain(PURCHASE, "Purchases", ReservedGroup::PurchaseAccounts),
        tax(CGST, "CGST", TaxLedgerKind::Cgst),
        tax(SGST, "SGST", TaxLedgerKind::Sgst),
        tax(IGST, "IGST", TaxLedgerKind::Igst),
    ] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    let bill = |name: &str, date, due_date, amount| OpeningBill {
        name: name.to_owned(),
        date,
        due_date,
        amount,
        forex: None,
    };
    let due = Some(date!(2027 - 09 - 14));
    for (ledger, bills) in [
        (
            ASHA,
            vec![
                bill("O1", date!(2027 - 08 - 15), due, dr(10_000)),
                bill("O2", date!(2027 - 09 - 20), None, dr(5_000)),
            ],
        ),
        (
            SUPPLIER,
            vec![bill("O3", date!(2027 - 09 - 25), None, cr(7_000))],
        ),
    ] {
        ok(
            api.execute(Command::Currency(CurrencyCommand::SetOpeningBills {
                ledger,
                bills,
            })),
        );
    }
    ok(api.execute(Command::CreateUnit(Unit {
        id: UNIT,
        symbol: "pcs".to_owned(),
        formal_name: "Pieces".to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: Some("PCS".to_owned()),
        tally: None,
    })));
    // 100 at 100.00.
    ok(api.execute(Command::CreateStockItem(StockItem {
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(100)),
            rate: Rate(Decimal::from(100)),
        }],
        ..widget()
    })));
    classify_purchases(api);
    ok(api.add_gst_registration(&gstin_of(MAHARASHTRA), BEGIN, false));
}

/// The dollar purchase of $1,000, its two payments and the adjustment of what is left.
fn foreign(api: &mut Api) {
    use BaseVoucherKind::{Journal, Payment};
    let made = ok(
        api.execute(Command::Currency(CurrencyCommand::Create(Currency {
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
        }))),
    );
    assert_eq!(made.created, Some(CreatedId::Currency(CurrencyId(1))));
    // The balance sheet values what is still owed in dollars at the Standard Rate.
    for date in DAYS {
        let rates = vec![DatedRates {
            currency: CurrencyId(1),
            standard: Some(Rate(Decimal::from(78))),
            selling: None,
            buying: None,
            tt_buying: None,
        }];
        let command = CurrencyCommand::SetRates { date, rates };
        ok(api.execute(Command::Currency(command)));
    }
    let new = || Some(reference(BillRefKind::New, "F1", None));
    let against = || Some(reference(BillRefKind::Against, "F1", None));
    // 1,000 x 75 = 75,000.
    let bought = vec![
        line(PURCHASE, dr(75_000)),
        billed(FOREIGN, cr(75_000), new()),
    ];
    let bought = voucher(8, Journal, date!(2028 - 01 - 10), bought);
    post(api, in_dollars(bought, 1, dollars(1_000, 75)));
    // 600 x 76 = 45,600.
    let paid = vec![
        billed(FOREIGN, dr(45_600), against()),
        line(OVERDRAFT, cr(45_600)),
    ];
    let paid = voucher(14, Payment, date!(2028 - 03 - 31), paid);
    post(api, in_dollars(paid, 0, dollars(600, 76)));
    // 400 x 77 = 30,800: with 45,600 it is 76,400 paid for 75,000.
    let paid = vec![
        billed(FOREIGN, dr(30_800), against()),
        line(BANK, cr(30_800)),
    ];
    let paid = voucher(19, Payment, date!(2028 - 06 - 20), paid);
    post(api, in_dollars(paid, 0, dollars(400, 77)));
    // The loss of 1,400.
    let loss = vec![
        line(FOREX, dr(1_400)),
        billed(FOREIGN, cr(1_400), against()),
    ];
    let loss = voucher(20, Journal, date!(2028 - 08 - 20), loss);
    post(api, in_dollars(loss, 1, dollars(0, 0)));
}

/// The books of the module's comment, with the dollar supplier or without.
#[allow(clippy::too_many_lines, reason = "one list of what the company holds")]
fn books(with_foreign: bool) -> (tempfile::TempDir, Api) {
    use BaseVoucherKind::{
        Contra, CreditNote, DebitNote, Journal, Memorandum, Payment, Purchase, Receipt,
        ReversingJournal, Sales,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut company: Company = company();
    company.fy_start = date!(2027 - 04 - 01);
    company.books_begin = BEGIN;
    company.registrations[0].effective_from = date!(2027 - 04 - 01);
    let clock = Clock::Fixed(datetime!(2028 - 12 - 25 12:00 UTC));
    let mut api = Api::create(&dir.path().join("company.ledgerly"), &company, clock).unwrap();
    masters(&mut api);
    let api_ = &mut api;
    let new = |name, due| Some(reference(BillRefKind::New, name, due));
    let against = |name| Some(reference(BillRefKind::Against, name, None));
    let on_account = || Some(reference(BillRefKind::OnAccount, "", None));

    let due = Some(date!(2027 - 12 - 31));
    let sold = vec![
        billed(ASHA, dr(36_500), new("A1", due)),
        line(SALES, cr(36_500)),
    ];
    post(api_, voucher(1, Journal, date!(2027 - 10 - 05), sold));
    let ka = (KA_BUYER, COMPANY, 29);
    let from = (SUPPLIER, COMPANY, 29);
    let due = Some(date!(2027 - 11 - 04));
    let on = |id, base, on| (id, base, on);
    goods(
        api_,
        on(2, Sales, date!(2027 - 10 - 05)),
        ka,
        (5, 1_000),
        new("K1", due),
    );
    goods(
        api_,
        on(3, Purchase, date!(2027 - 11 - 02)),
        from,
        (10, 1_000),
        new("P0", None),
    );
    goods(
        api_,
        on(4, Purchase, date!(2027 - 11 - 10)),
        from,
        (10, 1_000),
        new("P1", None),
    );
    let mut note = on(5, DebitNote, date!(2027 - 11 - 20));
    goods(api_, note, from, (1, 100), against("P1"));
    note = on(6, CreditNote, date!(2027 - 12 - 15));
    goods(api_, note, ka, (1, 200), against("K1"));

    let two = |to, by| vec![to, by];
    let cash_out = |n| line(CASH, cr(n));
    let bank_in = |n| line(BANK, dr(n));
    for v in [
        voucher(
            7,
            Receipt,
            date!(2027 - 11 - 20),
            two(bank_in(10_000), billed(ASHA, cr(10_000), against("O1"))),
        ),
        voucher(
            9,
            Payment,
            date!(2027 - 12 - 01),
            two(line(RENT, dr(2_000)), cash_out(2_000)),
        ),
        voucher(
            10,
            Receipt,
            date!(2028 - 01 - 31),
            two(bank_in(4_000), billed(ASHA, cr(4_000), on_account())),
        ),
        voucher(
            11,
            Contra,
            date!(2028 - 02 - 29),
            two(line(CASH, dr(5_000)), line(BANK, cr(5_000))),
        ),
        // Made while Devi was not kept bill by bill.
        voucher(
            12,
            Journal,
            date!(2027 - 12 - 05),
            two(line(DEVI, dr(1_500)), line(SALES, cr(1_500))),
        ),
        voucher(
            13,
            Receipt,
            date!(2028 - 01 - 05),
            two(bank_in(500), line(DEVI, cr(500))),
        ),
        voucher(
            15,
            Journal,
            date!(2028 - 03 - 31),
            two(line(BINA, dr(2_500)), line(SALES, cr(2_500))),
        ),
        voucher(
            16,
            Payment,
            date!(2028 - 04 - 01),
            two(
                billed(SUPPLIER, dr(7_000), against("O3")),
                line(OVERDRAFT, cr(7_000)),
            ),
        ),
        // 1,180 of P0, and 1,180 - 118 = 1,062 of P1.
        voucher(
            17,
            Payment,
            date!(2028 - 05 - 15),
            two(billed(SUPPLIER, dr(1_180), against("P0")), cash_out(1_180)),
        ),
        voucher(
            18,
            Payment,
            date!(2028 - 05 - 15),
            two(billed(SUPPLIER, dr(1_062), against("P1")), cash_out(1_062)),
        ),
        // Not in the books.
        voucher(
            30,
            Memorandum,
            date!(2028 - 03 - 01),
            two(line(RENT, dr(700)), cash_out(700)),
        ),
        voucher(
            31,
            ReversingJournal,
            date!(2028 - 03 - 31),
            two(line(RENT, dr(900)), line(LOAN, cr(900))),
        ),
        voucher(
            33,
            Receipt,
            date!(2028 - 02 - 10),
            two(bank_in(333), line(BINA, cr(333))),
        ),
    ] {
        post(api_, v);
    }
    ok(api_.execute(Command::CancelVoucher(VoucherId(33))));
    for (id, status, on, n) in [
        (32, VoucherStatus::Optional, date!(2028 - 02 - 29), 1_000),
        (34, VoucherStatus::PostDated, date!(2028 - 07 - 01), 3_000),
        (35, VoucherStatus::PostDated, date!(2029 - 01 - 15), 5_000),
    ] {
        let lines = two(bank_in(n), billed(ASHA, cr(n), against("A1")));
        post(
            api_,
            Voucher {
                status,
                ..voucher(id, Receipt, on, lines)
            },
        );
    }
    // The other GSTIN sells into Karnataka, and a purchase stays unpaid.
    let mh = (KA_BUYER, MAHARASHTRA, 29);
    let due = Some(date!(2028 - 09 - 30));
    goods(
        api_,
        on(21, Sales, date!(2028 - 08 - 01)),
        mh,
        (2, 400),
        new("K2", due),
    );
    goods(
        api_,
        on(22, Purchase, date!(2028 - 08 - 20)),
        from,
        (30, 3_300),
        new("P2", None),
    );
    if with_foreign {
        foreign(api_);
    }
    let mut devi = ok(api_.books()).masters.ledgers[&DEVI].clone();
    devi.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api_.execute(Command::AlterLedger(devi)));
    ok(api_.execute(Command::LockPeriod(date!(2028 - 03 - 31))));
    (dir, api)
}

/// What a scenario adds to the actual vouchers, for the sums here.
#[derive(Clone, Copy, PartialEq)]
enum Adds {
    Nothing,
    Memorandums,
    Optional,
}

fn kind_of(books: &Books, v: &Voucher) -> BaseVoucherKind {
    books.masters.voucher_types[&v.type_id].base
}

fn in_books(books: &Books, v: &Voucher, on: Date, adds: Adds) -> bool {
    let kind = kind_of(books, v);
    let provisional = matches!(
        kind,
        BaseVoucherKind::Memorandum | BaseVoucherKind::ReversingJournal
    );
    v.date <= on
        && match v.status {
            VoucherStatus::Regular | VoucherStatus::PostDated => {
                !provisional || (adds == Adds::Memorandums && kind == BaseVoucherKind::Memorandum)
            }
            VoucherStatus::Optional => adds == Adds::Optional,
            VoucherStatus::Cancelled => false,
        }
}

fn signed(a: SignedAmount) -> i64 {
    a.to_signed().unwrap().get()
}

/// Debits and credits of `ledger` from `from` to `to`, in paise.
fn moved(b: &Books, ledger: LedgerId, from: Date, to: Date, adds: Adds) -> (i64, i64) {
    let vouchers = b.vouchers.values();
    let lines = vouchers
        .filter(|v| v.date >= from && in_books(b, v, to, adds))
        .flat_map(|v| v.ledger_lines.iter())
        .filter(|l| l.ledger == ledger);
    lines.fold((0, 0), |(debit, credit), l| match l.amount.side {
        DrCr::Dr => (debit + l.amount.amount.get(), credit),
        DrCr::Cr => (debit, credit + l.amount.amount.get()),
    })
}

fn balance_with(b: &Books, ledger: LedgerId, on: Date, adds: Adds) -> i64 {
    let (debit, credit) = moved(b, ledger, BEGIN, on, adds);
    signed(b.masters.ledgers[&ledger].opening) + debit - credit
}

fn balance(b: &Books, ledger: LedgerId, on: Date) -> i64 {
    balance_with(b, ledger, on, Adds::Nothing)
}

/// The first day of the financial year of `day`.
fn year_start(day: Date) -> Date {
    if day < date!(2028 - 04 - 01) {
        date!(2027 - 04 - 01)
    } else {
        date!(2028 - 04 - 01)
    }
}

fn asked(kind: ReportKind, from: Date, to: Date) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn analysis(kind: AnalysisKind, from: Date, to: Date) -> ReportParams {
    asked(ReportKind::Analysis(kind), from, to)
}

/// Paise of a cell, debit (or a plain figure) positive; nothing for an empty one.
fn paise(cell: &Cell) -> i64 {
    match cell {
        Cell::Amount(a) => signed(*a),
        Cell::Signed(p) => p.get(),
        Cell::Empty => 0,
        other => panic!("not an amount: {other:?}"),
    }
}

fn at(report: &Report, label: &str) -> usize {
    let found = report.columns.iter().position(|c| c.label == label);
    found.unwrap_or_else(|| panic!("no column {label} in {:?}", report.columns))
}

/// The sum of the amounts of each ledger row, by ledger.
fn by_ledger(report: &Report) -> BTreeMap<LedgerId, i64> {
    let rows = report.rows.iter();
    rows.filter_map(|r| match r.key {
        Some(DrillKey::Ledger(id)) => Some((id, r.cells.iter().map(paise).sum())),
        _ => None,
    })
    .collect()
}

/// The ledgers with a balance from year to year.
const CARRIED: [LedgerId; 15] = [
    CASH, BANK, OVERDRAFT, CAPITAL, LOAN, ASHA, BINA, DEVI, FOREIGN, KA_BUYER, SUPPLIER, CGST,
    SGST, IGST, FOREIGN,
];

#[test]
fn the_books_are_what_was_typed() {
    // By hand, on 31 August 2028 (rupees). Asha: 15,000 + 36,500 - 10,000 - 4,000 - 3,000 = 34,500.
    // Bank: 1,00,000 + 10,000 + 4,000 - 5,000 + 500 + 3,000 - 30,800 = 81,700. Overdraft: -20,000 -
    // 45,600 - 7,000 = -72,600. Cash: 50,000 - 2,000 + 5,000 - 1,180 - 1,062 = 50,758. Foreign:
    // -75,000 + 45,600 + 30,800 - 1,400 = 0. Supplier: -7,000 - 1,180 - 1,180 + 118 + 7,000 + 1,180
    // + 1,062 - 3,894 = -3,894. Ka Buyer: 1,180 - 236 + 472 = 1,416. Devi: 1,000. Bina: 5,500.
    let (_dir, api) = books(true);
    let b = ok(api.books());
    for (ledger, rupees) in [
        (ASHA, 34_500),
        (BANK, 81_700),
        (OVERDRAFT, -72_600),
        (CASH, 50_758),
        (FOREIGN, 0),
        (SUPPLIER, -3_894),
        (KA_BUYER, 1_416),
        (DEVI, 1_000),
        (BINA, 5_500),
    ] {
        let found = balance(&b, ledger, date!(2028 - 08 - 31));
        assert_eq!(found, rupees * 100, "{}", b.masters.ledgers[&ledger].name);
    }
}

#[test]
fn trial_balance_and_cash_book_are_the_ledgers_under_each_scenario() {
    let (_dir, api) = books(true);
    let b = ok(api.books());
    let memo = Scenario::WithTypes(vec![vtype(BaseVoucherKind::Memorandum)]);
    let optional = Scenario::Including(
        BTreeSet::from([VoucherStatus::Optional])
            .into_iter()
            .collect(),
    );
    let trial = |day, scenario: &Scenario| {
        let mut p = asked(ReportKind::TrialBalance, year_start(day), day);
        p.scenario = scenario.clone();
        ok(api.report(&p))
    };
    for day in DAYS {
        for (scenario, adds) in [
            (Scenario::Actual, Adds::Nothing),
            (memo.clone(), Adds::Memorandums),
            (optional.clone(), Adds::Optional),
        ] {
            // A scenario naming statuses does not say whether memorandums are in it.
            if adds == Adds::Optional && day >= date!(2028 - 03 - 01) {
                continue;
            }
            let rows = by_ledger(&trial(day, &scenario));
            for id in CARRIED {
                let wanted = balance_with(&b, id, day, adds);
                assert_eq!(rows.get(&id).copied().unwrap_or(0), wanted, "{id:?} {day}");
            }
            for from in [BEGIN, year_start(day), date!(2027 - 12 - 01)] {
                if from > day {
                    continue;
                }
                let mut p = analysis(AnalysisKind::CashBankBook, from, day);
                p.scenario = scenario.clone();
                let book = ok(api.report(&p));
                let mut sum = [0; 4];
                for id in [CASH, BANK, OVERDRAFT] {
                    let key = Some(DrillKey::Ledger(id));
                    let row = book.rows.iter().find(|r| r.key == key).unwrap();
                    let cells: Vec<i64> = row.cells.iter().map(paise).collect();
                    let (debit, credit) = moved(&b, id, from, day, adds);
                    let closing = balance_with(&b, id, day, adds);
                    let wanted = [closing - debit + credit, debit, -credit, closing];
                    assert_eq!(cells, wanted, "{id:?} {from} to {day}");
                    for (total, n) in sum.iter_mut().zip(wanted) {
                        *total += n;
                    }
                }
                let totals: Vec<i64> = book.totals.iter().map(paise).collect();
                assert_eq!(totals, sum, "{from} to {day}");
            }
        }
    }
    // The reversing journal, 900 on the loan, on its own day.
    let reversing = Scenario::WithTypes(vec![vtype(BaseVoucherKind::ReversingJournal)]);
    let day = date!(2028 - 03 - 31);
    let rows = by_ledger(&trial(day, &reversing));
    assert_eq!(rows[&LOAN], balance(&b, LOAN, day) - 90_000);
}

/// `value` paise in dollars at 83.25, as the report writes it: value x 100 / 8,325 cents, a half up.
fn in_usd(cell: &Cell) -> Cell {
    let text = |value: i64, minus: bool, side: &str| {
        let cents = (2 * value * 100 + 8_325) / (2 * 8_325);
        let figure = format!("{}.{:02}", cents / 100, cents % 100);
        Cell::Text(match cents {
            0 => figure,
            _ if minus => format!("-{figure}"),
            _ => format!("{figure}{side}"),
        })
    };
    match cell {
        Cell::Amount(a) => {
            let side = match a.side {
                DrCr::Dr => " Dr",
                DrCr::Cr => " Cr",
            };
            text(a.amount.get(), false, side)
        }
        Cell::Signed(p) => text(p.get().abs(), p.get() < 0, ""),
        other => other.clone(),
    }
}

#[test]
fn a_statement_in_dollars_is_the_statement_cell_by_cell() {
    let (_dir, api) = books(true);
    let rate = Rate(Decimal::new(8_325, 2));
    let memo = Scenario::WithTypes(vec![vtype(BaseVoucherKind::Memorandum)]);
    for day in DAYS {
        for scenario in [Scenario::Actual, memo.clone()] {
            for statement in CurrencyStatement::ALL {
                let kind = AnalysisKind::InCurrency(statement, CurrencyId(1), rate);
                let mut p = analysis(kind, year_start(day).max(BEGIN), day);
                p.scenario = scenario.clone();
                let shown = api.report(&p).unwrap();
                p.kind = statement.kind();
                // What the statement itself refuses is refused in dollars, for the same reason.
                let (shown, base) = match (shown, api.report(&p).unwrap()) {
                    (Outcome::Value(shown), Outcome::Value(base)) => (shown, base),
                    (Outcome::Unsupported(a), Outcome::Unsupported(b)) => {
                        assert_eq!(a, b);
                        assert_ne!(scenario, Scenario::Actual, "{a:?}");
                        continue;
                    }
                    other => panic!("{other:?}"),
                };
                assert_eq!(shown.rows.len(), base.rows.len());
                assert_eq!(shown.columns, base.columns);
                for (a, b) in shown.rows.iter().zip(&base.rows) {
                    let wanted: Vec<Cell> = b.cells.iter().map(in_usd).collect();
                    assert_eq!(a.cells, wanted, "{statement:?} {day} {}", b.label);
                }
                let wanted: Vec<Cell> = base.totals.iter().map(in_usd).collect();
                assert_eq!(shown.totals, wanted, "{statement:?} {day}");
            }
        }
    }
}

#[test]
fn both_ageings_come_to_the_ledgers() {
    let (_dir, api) = books(true);
    let b = ok(api.books());
    let by_bill = ColumnSpec::Layout(ReportLayout::AgeByBillDate);
    for day in DAYS {
        for columns in [ColumnSpec::Single, by_bill.clone()] {
            for (receivable, parties) in
                [(true, vec![ASHA, DEVI, KA_BUYER]), (false, vec![SUPPLIER])]
            {
                let kind = ReportKind::Outstanding { receivable };
                let mut p = asked(kind, year_start(day), day);
                p.columns = columns.clone();
                if !receivable {
                    // The dollar supplier has a report of its own.
                    p.filter.ledgers = parties.clone();
                }
                let report = ok(api.report(&p));
                let net = at(&report, "Net outstanding");
                let mut sum = 0;
                for id in parties {
                    let key = Some(DrillKey::Ledger(id));
                    let row = report.rows.iter().find(|r| r.key == key);
                    let shown = row.map_or(0, |r| paise(&r.cells[net]));
                    assert_eq!(shown, balance(&b, id, day), "{id:?} {day} {columns:?}");
                    sum += shown;
                }
                assert_eq!(paise(&report.totals[net]), sum);
                // The buckets are the pending, and with the amounts on account the net.
                let first = at(&report, "Pending");
                let cells: Vec<i64> = report.totals[first..].iter().map(paise).collect();
                let [pending, buckets @ .., on_account, net] = &cells[..] else {
                    panic!("{cells:?}");
                };
                assert_eq!(buckets.iter().sum::<i64>(), *pending, "{day} {columns:?}");
                assert_eq!(pending + on_account, *net, "{day} {columns:?}");
                if receivable {
                    assert!(report.notes.iter().any(|n| n.ends_with("is off: Bina.")));
                }
            }
        }
        // The supplier billed in dollars.
        let kind = ReportKind::Forex(ForexReport::Outstanding { receivable: false });
        let report = ok(api.report(&asked(kind, year_start(day), day)));
        let pending = report.totals.last().map_or(0, paise);
        assert_eq!(pending, balance(&b, FOREIGN, day), "{day}");
    }
}

#[test]
fn the_projection_accounts_for_every_party_and_the_banks() {
    let (_dir, api) = books(false);
    let b = ok(api.books());
    for day in DAYS {
        for (cash, overdue) in [(false, false), (true, true)] {
            let kind = AnalysisKind::CashFlowProjection { cash, overdue };
            let report = ok(api.report(&analysis(kind, year_start(day), day)));
            let row = |label: &str| -> Vec<i64> {
                let row = report.rows.iter().find(|r| r.label == label).unwrap();
                row.cells.iter().map(paise).collect()
            };
            let mut held = balance(&b, BANK, day) + balance(&b, OVERDRAFT, day);
            if cash {
                held += balance(&b, CASH, day);
            }
            let (current, nett) = (row("Current Balance"), row("Nett Balance"));
            assert_eq!(current[0], held, "{day}");
            let (come, go) = (row("Receivables"), row("Payables"));
            for at in 0..nett.len() {
                assert_eq!(nett[at], current[at] + come[at] - go[at]);
                assert!(at == 0 || current[at] == nett[at - 1]);
            }
            // What the months and the notes hold is all the parties kept bill by bill owe.
            let mut owed = come.iter().sum::<i64>() - go.iter().sum::<i64>();
            for note in report.notes.iter().filter(|n| n.starts_with("Left out")) {
                let text = note.trim_end_matches('.').replace(',', "");
                let words: Vec<&str> = text.split(' ').collect();
                let after = |word: &str| -> i64 {
                    let at = words.iter().position(|w| *w == word).unwrap();
                    words[at + 1].replace('.', "").parse().unwrap()
                };
                owed += after("receivable") - after("payable");
            }
            let parties = [ASHA, DEVI, KA_BUYER, SUPPLIER];
            let wanted: i64 = parties.iter().map(|id| balance(&b, *id, day)).sum();
            assert_eq!(owed, wanted, "{day} {:?}", report.notes);
        }
    }
}

#[test]
fn the_registers_in_columns_and_the_extract_are_the_vouchers() {
    use BaseVoucherKind as K;
    let (_dir, api) = books(true);
    let b = ok(api.books());
    let last = date!(2028 - 12 - 25);
    let spans = [
        (BEGIN, last),
        (date!(2028 - 02 - 29), date!(2028 - 03 - 31)),
        (date!(2028 - 04 - 01), last),
    ];
    for (from, to) in spans {
        let day_book = ok(api.report(&asked(ReportKind::DayBook, from, to)));
        let amount = at(&day_book, "Amount");
        let in_day_book: BTreeMap<VoucherId, i64> = day_book
            .rows
            .iter()
            .filter_map(|r| match r.key {
                Some(DrillKey::Voucher(id)) => Some((id, paise(&r.cells[amount]))),
                _ => None,
            })
            .collect();
        let mut nets: BTreeMap<LedgerId, i64> = BTreeMap::new();
        for kind in [
            K::Contra,
            K::Payment,
            K::Receipt,
            K::Journal,
            K::Sales,
            K::Purchase,
            K::CreditNote,
            K::DebitNote,
        ] {
            let of = |columns, ledgers: Vec<LedgerId>| {
                let mut p = asked(ReportKind::Register(kind), from, to);
                p.columns = columns;
                p.filter.ledgers = ledgers;
                ok(api.report(&p))
            };
            let in_columns = || ColumnSpec::Layout(ReportLayout::Columnar(Columnar::default()));
            for only in [vec![], vec![CASH], vec![SUPPLIER, ASHA]] {
                let listed = of(ColumnSpec::Single, only.clone());
                let columnar = of(in_columns(), only);
                assert_eq!(listed.rows.len(), columnar.rows.len());
                let (a, c) = (at(&listed, "Amount"), at(&columnar, "Amount"));
                assert_eq!(listed.totals[a], columnar.totals[c]);
                let status = at(&columnar, "Status");
                let mut sums = vec![0; status - c - 1];
                for (one, other) in listed.rows.iter().zip(&columnar.rows) {
                    assert_eq!(one.key, other.key);
                    assert_eq!(one.cells[a], other.cells[c]);
                    let Some(DrillKey::Voucher(id)) = one.key else {
                        panic!("{one:?}");
                    };
                    assert_eq!(paise(&one.cells[a]), in_day_book[&id], "{id:?}");
                    // What the party's own lines come to balances the ledger columns.
                    let v = b.vouchers.get(&id).unwrap();
                    let own = v.ledger_lines.iter().filter(|l| Some(l.ledger) == v.party);
                    let own: i64 = own.map(|l| signed(l.amount)).sum();
                    let cells: Vec<i64> = other.cells[c + 1..status].iter().map(paise).collect();
                    assert_eq!(cells.iter().sum::<i64>() + own, 0, "{id:?}");
                    for (sum, n) in sums.iter_mut().zip(cells) {
                        *sum += n;
                    }
                }
                let totals: Vec<i64> = columnar.totals[c + 1..status].iter().map(paise).collect();
                assert_eq!(totals, sums, "{kind:?}");
            }
            let extract = of(ColumnSpec::Layout(ReportLayout::Extract), vec![]);
            assert_eq!(paise(&extract.totals[0]), -paise(&extract.totals[1]));
            for (id, net) in by_ledger(&extract) {
                *nets.entry(id).or_default() += net;
            }
        }
        // Every register's extract together is each ledger's movement.
        for id in b.masters.ledgers.keys() {
            let (debit, credit) = moved(&b, *id, from, to, Adds::Nothing);
            let shown = nets.get(id).copied().unwrap_or(0);
            assert_eq!(shown, debit - credit, "{id:?} {from} to {to}");
        }
    }
}

/// At 36.5 for a year of 365 days a day's interest is the balance over 1,000.
fn a_thousandth(basis: InterestBasis, balances: InterestBalances) -> InterestTerms {
    InterestTerms {
        basis,
        count_day_added: false,
        count_day_deducted: false,
        balances,
        rates: vec![InterestRate {
            start: RateStart::Always,
            percent: Rate(Decimal::new(365, 1)),
            style: InterestStyle::Year365,
        }],
        rounding: None,
        free_bills: Vec::new(),
    }
}

/// What is open on `ASHA`'s bill `name` at the end of `day`.
fn bill_open(b: &Books, name: &str, day: Date) -> i64 {
    let opening = b.masters.opening_bills[&ASHA].bills.iter();
    let opening: i64 = opening
        .filter(|o| o.name == name)
        .map(|o| signed(o.amount))
        .sum();
    let vouchers = b.vouchers.values();
    let moves = vouchers
        .filter(|v| in_books(b, v, day, Adds::Nothing))
        .flat_map(|v| v.ledger_lines.iter())
        .filter(|l| l.ledger == ASHA)
        .flat_map(|l| l.bills.iter())
        .filter(|r| r.kind != BillRefKind::OnAccount && r.name == name);
    opening + moves.map(|r| signed(r.amount)).sum::<i64>()
}

#[test]
fn interest_is_the_sum_of_its_days() {
    let (_dir, mut api) = books(true);
    let b = ok(api.books());
    let both = a_thousandth(InterestBasis::Balance, InterestBalances::All);
    for id in [BANK, OVERDRAFT, LOAN, BINA] {
        ok(api.set_interest_terms(id, Some(&both)));
    }
    let by_bill = a_thousandth(InterestBasis::Bills, InterestBalances::Debit);
    ok(api.set_interest_terms(ASHA, Some(&by_bill)));
    for (from, to) in [
        (date!(2027 - 04 - 01), date!(2028 - 02 - 29)),
        (date!(2028 - 02 - 29), date!(2028 - 03 - 01)),
        (date!(2028 - 01 - 15), date!(2028 - 08 - 31)),
    ] {
        let days = || {
            std::iter::successors(Some(from.max(BEGIN)), |d| d.next_day()).take_while(|d| *d <= to)
        };
        let report = ok(api.report(&analysis(AnalysisKind::Interest, from, to)));
        let mut sums = (0, 0);
        for id in [BANK, OVERDRAFT, LOAN, BINA, ASHA] {
            let (mut owed_to_us, mut owed_by_us) = (0, 0);
            for day in days() {
                // An amount counts from the day after its own.
                let before = day.previous_day().unwrap();
                let opens = if id == ASHA {
                    let bills = ["O1", "O2", "A1"];
                    bills.map(|name| bill_open(&b, name, before)).to_vec()
                } else {
                    vec![balance(&b, id, before)]
                };
                for open in opens {
                    assert_eq!(open % 1_000, 0);
                    if open > 0 {
                        owed_to_us += open / 1_000;
                    } else {
                        owed_by_us -= open / 1_000;
                    }
                }
            }
            let name = &b.masters.ledgers[&id].name;
            let row = report.rows.iter().find(|r| r.label == *name).unwrap();
            let cells: Vec<i64> = row.cells.iter().map(paise).collect();
            let wanted = [balance(&b, id, to), owed_to_us, -owed_by_us];
            assert_eq!(cells, wanted, "{name} {from} to {to}");
            // The workings add up to it.
            let kind = AnalysisKind::LedgerInterest(id);
            let workings = ok(api.report(&analysis(kind, from, to)));
            for (column, total) in [(6, owed_to_us), (7, -owed_by_us)] {
                let rows = workings.rows.iter().map(|r| paise(&r.cells[column]));
                assert_eq!(rows.sum::<i64>(), total, "{name} {from} to {to}");
                assert_eq!(paise(&workings.totals[column]), total);
            }
            sums = (sums.0 + owed_to_us, sums.1 + owed_by_us);
        }
        assert_eq!(paise(&report.totals[1]), sums.0);
        assert_eq!(paise(&report.totals[2]), -sums.1);
    }
}

#[test]
fn a_limit_of_nothing_lists_what_each_party_owes() {
    let (_dir, mut api) = books(true);
    let parties = [ASHA, BINA, DEVI, KA_BUYER, SUPPLIER];
    let none = |ledger| CreditTerms {
        ledger,
        limit: Some(Paise::ZERO),
        check_overdue: false,
    };
    ok(api.execute(Command::SetCreditTerms(parties.map(none).to_vec())));
    let b = ok(api.books());
    for day in DAYS {
        let kind = AnalysisKind::CreditLimits;
        let report = ok(api.report(&analysis(kind, year_start(day), day)));
        for id in parties {
            let owed = balance(&b, id, day);
            let name = &b.masters.ledgers[&id].name;
            let row = report.rows.iter().find(|r| r.label == *name);
            match row {
                Some(row) => {
                    assert_eq!(paise(&row.cells[0]), owed, "{name} {day}");
                    assert_eq!(paise(&row.cells[2]).abs(), owed, "{name} {day}");
                }
                None => assert!(owed <= 0, "{name} {day}"),
            }
        }
    }
}

/// The supplier is a micro enterprise from the start, with nothing agreed: 15 days.
fn micro(api: &mut Api) {
    let fact = MsmeFact {
        from: date!(2027 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: None,
    };
    let history = MsmeHistory::new(vec![fact]).unwrap();
    ok(api.set_msme_supplier(SUPPLIER, &history));
    let rates = BankRates::new(vec![BankRate {
        from: date!(2027 - 04 - 01),
        percent: Decimal::new(65, 1),
    }]);
    api.set_msme_bank_rates(&rates.unwrap()).unwrap();
}

// P0 of 2 November 2027, 1,000 and 180 of GST: last day 17 November, interest from the 18th; paid on
// 15 May 2028, five whole months (to 17 April) and 18 April to 15 May, 28 days. At 6.5 the month is
// 6.5 x 3 / 12 = 1.625 percent: 1,180 x 1.01625^5 - 1,180, the part of a paisa left out. The year to
// 31 March 2028 cannot deduct its 1,000 (the 180 is input credit), and the next one, which paid it,
// can.
#[test]
fn the_msme_reports_tell_one_story_of_a_bill() {
    let (_dir, mut api) = books(false);
    micro(&mut api);
    let year = |from: Date, to: Date, kind| ok(api.report(&analysis(kind, from, to)));
    let first = (date!(2027 - 04 - 01), date!(2028 - 03 - 31));
    let second = (date!(2028 - 04 - 01), date!(2029 - 03 - 31));
    let cell = |report: &Report, column: &str| -> Cell {
        let row = report.rows.iter().find(|r| r.label == "P0").unwrap();
        row.cells[at(report, column)].clone()
    };
    let end = year(first.0, first.1, AnalysisKind::MsmeYearEnd);
    assert_eq!(cell(&end, "Not Paid in Time"), Cell::Signed(rs(1_180)));
    assert_eq!(cell(&end, "Disallowed"), Cell::Signed(rs(1_000)));
    let later = year(second.0, second.1, AnalysisKind::MsmePaidLater);
    assert_eq!(cell(&later, "Not Deducted Then"), Cell::Signed(rs(1_000)));
    assert_eq!(cell(&later, "Paid This Year"), Cell::Signed(rs(1_180)));
    assert_eq!(cell(&later, "Deducted This Year"), Cell::Signed(rs(1_000)));

    let to = date!(2028 - 06 - 30);
    let dues = year(second.0, to, AnalysisKind::MsmeDues);
    let interest = year(second.0, to, AnalysisKind::MsmeInterest);
    assert_eq!(cell(&dues, "Paid Late"), Cell::Signed(rs(1_180)));
    assert_eq!(cell(&interest, "Late Amount"), Cell::Signed(rs(1_180)));
    assert_eq!(cell(&interest, "Whole Months"), Cell::Text("5".to_owned()));
    assert_eq!(
        cell(&interest, "Days After Them"),
        Cell::Text("28".to_owned())
    );
    let grown = 118_000_i128 * 101_625_i128.pow(5) / 100_000_i128.pow(5);
    let grown = i64::try_from(grown).unwrap();
    assert_eq!(
        cell(&interest, "Interest for Whole Months"),
        Cell::Signed(Paise::new(grown - 118_000))
    );
    // P1 was cut by a debit note of 118 in time: 1,062 was late.
    let p1 = interest.rows.iter().find(|r| r.label == "P1").unwrap();
    let late = at(&interest, "Late Amount");
    assert_eq!(p1.cells[late], Cell::Signed(rs(1_062)));
    // The books do not say when the goods of the opening bill O3 were accepted, so the supplier's
    // total is not a figure.
    assert!(matches!(interest.totals[late], Cell::Unsupported(_)));
}

#[test]
fn schedule_three_is_our_balance_sheet_and_profit() {
    use ReservedGroup as G;
    let (_dir, mut api) = books(false);
    micro(&mut api);
    let of = |kind| Target::Group(group(kind));
    for (target, head) in [
        (of(G::CapitalAccount), Head::ShareCapital),
        (of(G::Loans), Head::LongTermBorrowings),
        (of(G::BankOd), Head::ShortTermBorrowings),
        (of(G::CurrentLiabilities), Head::OtherCurrentLiabilities),
        (of(G::SundryCreditors), Head::TradePayablesByClass),
        (of(G::CurrentAssets), Head::OtherCurrentAssets),
        (of(G::SundryDebtors), Head::TradeReceivables),
        (of(G::CashInHand), Head::CashAndCashEquivalents),
        (of(G::BankAccounts), Head::CashAndCashEquivalents),
        (of(G::SalesAccounts), Head::RevenueFromOperations),
        (of(G::PurchaseAccounts), Head::PurchasesOfStockInTrade),
        (of(G::IndirectExpenses), Head::OtherExpenses),
        (Target::AllStock, Head::ChangesInInventories),
    ] {
        ok(api.set_schedule3_head(target, Some(head)));
    }
    let b = ok(api.books());
    let total = |ids: &[LedgerId], day| -> i64 { ids.iter().map(|id| balance(&b, *id, day)).sum() };
    let mut surplus_before = 0;
    for day in DAYS {
        let from = year_start(day);
        let get = |kind| ok(api.report(&analysis(kind, from, day)));
        let sheet = get(AnalysisKind::Schedule3BalanceSheet);
        let row = |label: &str| -> i64 {
            let row = sheet.rows.iter().find(|r| r.label == label);
            paise(
                &row.unwrap_or_else(|| panic!("{day} {label}: {:#?}", sheet.rows))
                    .cells[0],
            )
        };
        let ours = ok(api.report(&asked(ReportKind::BalanceSheet, from, day)));
        let sides: Vec<i64> = ours.totals.iter().map(|c| paise(c).abs()).collect();
        assert_eq!([row("TOTAL"); 2], sides[..], "{day}");
        let cash = [CASH, BANK];
        assert_eq!(row("(d) Cash and cash equivalents"), total(&cash, day));
        let debtors = [ASHA, BINA, DEVI, KA_BUYER];
        assert_eq!(row("(c) Trade receivables"), total(&debtors, day));
        assert_eq!(row("(a) Short-term borrowings"), -total(&[OVERDRAFT], day));
        assert_eq!(row("(a) Long-term borrowings"), -total(&[LOAN], day));
        assert_eq!(
            row("(A) total outstanding dues of micro enterprises and small enterprises; and"),
            -total(&[SUPPLIER], day)
        );
        let taxes = [CGST, SGST, IGST];
        assert_eq!(row("(c) Other current liabilities"), -total(&taxes, day));

        let profit = get(AnalysisKind::Schedule3ProfitAndLoss);
        let xv = profit.rows.iter().find(|r| r.label.starts_with("XV."));
        let xv = paise(&xv.unwrap().cells[0]);
        let account = ok(api.report(&asked(ReportKind::ProfitAndLoss, from, day)));
        assert_eq!([xv], [paise(&account.totals[0])], "{day}");
        // The Surplus has moved by it since the year began.
        assert_eq!(
            row("(b) Reserves and surplus"),
            surplus_before + xv,
            "{day}"
        );
        if day == date!(2028 - 03 - 31) {
            surplus_before = xv;
        }
    }
}
