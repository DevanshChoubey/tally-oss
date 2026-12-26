//! A year and a quarter of invented vouchers posted at random, with every total kept a second time
//! by the test's own arithmetic, and the reports compared with it and with each other (round s111).
//!
//! Provenance: `derived`. The generator works each figure itself: a line is
//! quantity x rate x (100 - discount) / 100; the tax of a line is 2.5% + 2.5%, 9% + 9%, 5% or 18%
//! of it (CGST Act s.9, IGST Act s.5), each head rounded to the paisa over the lines of one rate;
//! an invoice is rounded to the rupee. Ledger balances are the sums of the posted lines, kept in
//! a map of the test's own.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::arithmetic_side_effects,
    clippy::integer_division,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::collections::BTreeMap;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Date, Decimal, DrCr, FinancialYear, GodownId, LedgerId, Month, Outcome, Paise, Period, Qty,
    Rate, SignedAmount, StockItemId, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Godown, GodownAllocation,
    GstClassification, GstHistory, InventoryLine, JournalSide, Ledger, LedgerLine, LineRefs,
    OpeningStock, RegistrationType, ReservedGroup, Scenario, StockItem, TaxLedgerKind, Taxability,
    ValuationMethod, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{
    Cell, ColumnSpec, Detail, DrillKey, Report, ReportFilter, ReportKind, ReportParams, RowKind,
};
use s23_fixture::*;

const MH_SUPPLIER: LedgerId = LedgerId(13);
const CONSUMER: LedgerId = LedgerId(14);
const CARRIER: LedgerId = LedgerId(15);
const FREIGHT: LedgerId = LedgerId(22);
const BANK: LedgerId = LedgerId(40);
const CASH: LedgerId = LedgerId(41);
const CAPITAL: LedgerId = LedgerId(42);
const RENT: LedgerId = LedgerId(43);
const FURNITURE: LedgerId = LedgerId(44);
const STORE: GodownId = GodownId(2);

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn upto(&mut self, n: u64) -> i64 {
        i64::try_from(self.next() % n).unwrap()
    }
    fn between(&mut self, a: i64, b: i64) -> i64 {
        a + self.upto(u64::try_from(b - a + 1).unwrap())
    }
}

/// Rounded half away from zero.
fn div_round(n: i128, d: i128) -> i128 {
    let (q, r) = (n / d, n % d);
    if 2 * r.abs() >= d { q + n.signum() } else { q }
}
fn small(n: i128) -> i64 {
    i64::try_from(n).unwrap()
}

fn day(month_index: i32, d: u8) -> Date {
    // Index 0 is April 2026.
    let m = 3 + month_index;
    let month = Month::try_from(u8::try_from(m % 12 + 1).unwrap()).unwrap();
    Date::from_calendar_date(2026 + m / 12, month, d).unwrap()
}
fn month_end(i: i32) -> Date {
    day(i + 1, 1).previous_day().unwrap()
}
fn year_start(i: i32) -> Date {
    day(i / 12 * 12, 1)
}

/// The test's own stock: moves in order, for the three methods.
#[derive(Clone, Copy, Debug)]
enum Move {
    In(i64, i64),
    Out(i64),
    CustomerReturn(i64),
    SupplierReturn(i64, i64),
}

#[derive(Default)]
struct Own {
    balances: BTreeMap<LedgerId, i64>,
    /// (month, ledger) -> movement, debit positive.
    moved: BTreeMap<(i32, LedgerId), i64>,
    stock: BTreeMap<(StockItemId, GodownId), i64>,
    moves: BTreeMap<StockItemId, Vec<(i32, Move)>>,
    /// Open bills: (party, name) -> balance, debit positive.
    bills: BTreeMap<(LedgerId, String), i64>,
    /// Output tax by month: taxable, cgst, sgst, igst.
    out: BTreeMap<i32, [i64; 4]>,
    /// Input credit by month: cgst, sgst, igst.
    itc: BTreeMap<i32, [i64; 3]>,
    exempt_out: BTreeMap<i32, i64>,
    exempt_in: BTreeMap<i32, i64>,
    rcm: BTreeMap<i32, i64>,
    sales: Vec<(VoucherId, i32)>,
}

struct Driver {
    api: Api,
    rng: Rng,
    own: Own,
    next: u64,
}

fn rate_of(item: StockItemId) -> i64 {
    match item.0 {
        2 | 4 => 5,
        5 => 0,
        _ => 18,
    }
}
fn methods(item: StockItemId) -> ValuationMethod {
    match item.0 {
        2 | 5 => ValuationMethod::Fifo,
        3 => ValuationMethod::LastPurchaseCost,
        _ => ValuationMethod::AverageCost,
    }
}

fn item(id: u32) -> StockItem {
    let sid = StockItemId(id);
    let rate = rate_of(sid);
    StockItem {
        id: sid,
        name: ["", "Widget", "Fifo thing", "Last thing", "Avg five", "Exempt thing"]
            [usize::try_from(id).unwrap()]
        .to_owned(),
        hsn: Some(
            ledgerly_core::Hsn::parse(["", "8501", "8502", "8503", "8504", "1006"]
                [usize::try_from(id).unwrap()])
            .unwrap(),
        ),
        gst_history: vec![GstHistory {
            effective_from: day(-6, 1),
            taxability: if rate == 0 { Taxability::Exempt } else { Taxability::Taxable },
            rate_percent: (rate != 0).then(|| Rate(Decimal::from(rate))),
        }],
        valuation: methods(sid),
        opening: vec![OpeningStock {
            godown: MAIN,
            batch: None,
            qty: Qty(Decimal::from(50)),
            rate: Rate(Decimal::from(80 + 10 * i64::from(id))),
        }],
        ..widget()
    }
}

fn billwise(l: Ledger) -> Ledger {
    Ledger {
        bill_wise: Some(BillWiseConfig { default_credit_days: Some(30) }),
        ..l
    }
}

fn dr(ledger: LedgerId, paise: i64) -> LedgerLine {
    raw(ledger, DrCr::Dr, paise)
}
fn cr(ledger: LedgerId, paise: i64) -> LedgerLine {
    raw(ledger, DrCr::Cr, paise)
}
fn raw(ledger: LedgerId, side: DrCr, paise: i64) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount { amount: Paise::new(paise), side },
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}
fn signed(a: SignedAmount) -> i64 {
    match a.side {
        DrCr::Dr => a.amount.get(),
        DrCr::Cr => -a.amount.get(),
    }
}

impl Driver {
    fn new(seed: u64) -> (tempfile::TempDir, Driver) {
        let (dir, mut api) = company_file();
        ok(api.execute(Command::CreateGodown(Godown {
            id: STORE,
            name: "Store".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        })));
        let mut own = Own::default();
        let mut opening = 0;
        for id in 1..=5 {
            let it = item(id);
            let value = 50 * (80 + 10 * i64::from(id)) * 100;
            opening += value;
            own.moves.insert(it.id, vec![(-1, Move::In(50, value))]);
            own.stock.insert((it.id, MAIN), 50);
            ok(api.execute(if id == 1 {
                Command::AlterStockItem(it)
            } else {
                Command::CreateStockItem(it)
            }));
        }
        for (id, name, kind, gstin, code) in [
            (KA_BUYER, "Ka Buyer", ReservedGroup::SundryDebtors, KA_BUYER_GSTIN, 29),
            (MH_BUYER, "Mh Buyer", ReservedGroup::SundryDebtors, BUYER_GSTIN, 27),
            (SUPPLIER, "Supplier", ReservedGroup::SundryCreditors, SUPPLIER_GSTIN, 29),
        ] {
            ok(api.execute(Command::AlterLedger(billwise(party(id, name, kind, gstin, code)))));
        }
        let unregistered = |mut l: Ledger| {
            let p = l.party.as_mut().unwrap();
            p.registration = RegistrationType::Unregistered;
            p.gstin = None;
            l
        };
        let mut ledgers = vec![
            billwise(party(MH_SUPPLIER, "Mh Supplier", ReservedGroup::SundryCreditors,
                "27LMNOP9012Q1Z", 27)),
            unregistered(party(CONSUMER, "Walk in", ReservedGroup::SundryDebtors, COMPANY, 29)),
            billwise(unregistered(party(CARRIER, "Carrier", ReservedGroup::SundryCreditors,
                COMPANY, 29))),
            plain(BANK, "Bank", ReservedGroup::BankAccounts),
            plain(CASH, "Petty Cash", ReservedGroup::CashInHand),
            plain(CAPITAL, "Capital", ReservedGroup::CapitalAccount),
            plain(RENT, "Office Rent", ReservedGroup::IndirectExpenses),
            plain(FURNITURE, "Furniture", ReservedGroup::FixedAssets),
            Ledger {
                gst: Some(GstClassification {
                    hsn: Some(ledgerly_core::Hsn::parse("996791").unwrap()),
                    taxability: Taxability::Taxable,
                    rate_percent: Some(Rate(Decimal::from(5))),
                    nature: None,
                    reverse_charge: true,
                }),
                ..plain(FREIGHT, "GTA freight", ReservedGroup::DirectExpenses)
            },
        ];
        for l in &mut ledgers {
            if l.id == BANK {
                l.opening = SignedAmount::dr(Paise::new(50_000_000));
                own.balances.insert(BANK, 50_000_000);
            }
            if l.id == CAPITAL {
                l.opening = SignedAmount::cr(Paise::new(50_000_000 + opening));
                own.balances.insert(CAPITAL, -50_000_000 - opening);
            }
        }
        for l in ledgers {
            ok(api.execute(Command::CreateLedger(l)));
        }
        (dir, Driver { api, rng: Rng(seed), own, next: 1 })
    }

    fn id(&mut self) -> VoucherId {
        self.next += 1;
        VoucherId(self.next - 1)
    }

    /// Posts `v` and adds the lines as saved to the test's own balances.
    fn post(&mut self, i: i32, v: Voucher) -> VoucherId {
        let id = v.id;
        let shown = format!("{v:?}");
        match self.api.execute(Command::PostVoucher(v)) {
            Ok(Outcome::Value(_)) => {}
            other => panic!("not posted: {other:?}\n{shown}"),
        }
        let books = ok(self.api.books());
        let saved = &books.vouchers[&id];
        let mut sum = 0;
        for l in &*saved.ledger_lines {
            let a = signed(l.amount);
            sum += a;
            *self.own.balances.entry(l.ledger).or_default() += a;
            *self.own.moved.entry((i, l.ledger)).or_default() += a;
            for b in &*l.bills {
                if !b.name.is_empty() {
                    *self.own.bills.entry((l.ledger, b.name.clone())).or_default() +=
                        signed(b.amount);
                }
            }
        }
        assert_eq!(sum, 0, "unbalanced {shown}");
        id
    }

    fn line(&mut self, it: StockItemId, qty: i64, paise: i64, disc: i64, godown: GodownId,
        ledger: LedgerId) -> InventoryLine {
        let amount = small(div_round(
            i128::from(qty) * i128::from(paise) * i128::from(100 - disc), 100));
        let quantity = Qty(Decimal::from(qty));
        InventoryLine {
            refs: LineRefs::default(),
            item: it,
            qty: quantity,
            unit: UNIT,
            rate: Rate(Decimal::new(paise, 2)),
            discount_percent: (disc != 0).then(|| Rate(Decimal::from(disc))),
            amount: Paise::new(amount),
            ledger: Some(ledger),
            godowns: vec![GodownAllocation {
                godown,
                batch: None,
                qty: quantity,
                amount: Paise::new(amount),
            }],
        }
    }

    /// An item invoice or note of `base`; its tax worked here and compared with what is saved.
    fn trade(&mut self, i: i32, d: u8, base: BaseVoucherKind, who: LedgerId, inter: bool,
        lines: Vec<InventoryLine>) -> VoucherId {
        let id = self.id();
        let mut v = Voucher {
            id,
            date: day(i, d),
            inventory_lines: lines.clone().into(),
            ..invoice(base, VoucherMode::ItemInvoice, who, Some(if inter { 27 } else { 29 }), Vec::new())
        };
        let outward = matches!(base, BaseVoucherKind::Sales | BaseVoucherKind::CreditNote);
        if !outward {
            v.place_of_supply = Some(state(29));
            v.reference = Some(format!("REF-{}", id.0).into());
            v.reference_date = Some(day(i, d));
        }
        let built = ok(self.api.invoice_gst(&v));
        v.ledger_lines = built.ledger_lines.into();
        v.gst = Some(Box::new(built.stored));
        let id = self.post(i, v);
        // Own tax: each head over the lines of a rate.
        let mut by_rate: BTreeMap<i64, i64> = BTreeMap::new();
        for l in &lines {
            *by_rate.entry(rate_of(l.item)).or_default() += l.amount.get();
        }
        let (mut taxable, mut c, mut ig, mut exempt) = (0, 0, 0, 0);
        for (rate, value) in &by_rate {
            if *rate == 0 {
                exempt += value;
                continue;
            }
            taxable += value;
            if inter {
                ig += small(div_round(i128::from(*value) * i128::from(*rate), 100));
            } else {
                c += small(div_round(i128::from(*value) * i128::from(*rate), 200));
            }
        }
        let sign = match base {
            BaseVoucherKind::Sales | BaseVoucherKind::Purchase => 1,
            _ => -1,
        };
        let books = ok(self.api.books());
        let on = |l: LedgerId| -> i64 {
            books.vouchers[&id].ledger_lines.iter().filter(|x| x.ledger == l)
                .map(|x| x.amount.amount.get()).sum()
        };
        for (name, got, want) in [("C", on(CGST), c), ("S", on(SGST), c), ("I", on(IGST), ig)] {
            assert_eq!(got, want, "{name} tax of voucher {id:?} {base:?} {lines:?}");
        }
        if outward {
            let e = self.own.out.entry(i).or_default();
            for (slot, x) in e.iter_mut().zip([taxable, c, c, ig]) {
                *slot += sign * x;
            }
            *self.own.exempt_out.entry(i).or_default() += sign * exempt;
        } else {
            let e = self.own.itc.entry(i).or_default();
            for (slot, x) in e.iter_mut().zip([c, c, ig]) {
                *slot += sign * x;
            }
            *self.own.exempt_in.entry(i).or_default() += sign * exempt;
        }
        for l in &lines {
            let q = l.qty.0.try_into().unwrap();
            let a = l.amount.get();
            let (m, s) = match base {
                BaseVoucherKind::Purchase => (Move::In(q, a), q),
                BaseVoucherKind::Sales => (Move::Out(q), -q),
                BaseVoucherKind::CreditNote => (Move::CustomerReturn(q), q),
                _ => (Move::SupplierReturn(q, a), -q),
            };
            self.own.moves.get_mut(&l.item).unwrap().push((i, m));
            *self.own.stock.entry((l.item, l.godowns[0].godown)).or_default() += s;
        }
        id
    }

    fn goods(&mut self, sale: bool) -> Vec<InventoryLine> {
        let mut out: Vec<InventoryLine> = Vec::new();
        for _ in 0..self.rng.between(1, 3) {
            let it = StockItemId(u32::try_from(self.rng.between(1, 5)).unwrap());
            if out.iter().any(|l| l.item == it) {
                continue;
            }
            let g = if self.rng.upto(3) == 0 { STORE } else { MAIN };
            let mut q = self.rng.between(1, 30);
            if sale {
                q = q.min(self.own.stock.get(&(it, g)).copied().unwrap_or(0));
                if q == 0 {
                    continue;
                }
            }
            let price = if sale { self.rng.between(12_000, 21_999) } else { self.rng.between(7_000, 12_999) };
            let disc = [0, 0, 3, 7][usize::try_from(self.rng.upto(4)).unwrap()];
            let l = self.line(it, q, price, disc, g, if sale { SALES } else { PURCHASE });
            out.push(l);
        }
        out
    }

    fn plain_voucher(&mut self, i: i32, d: u8, base: BaseVoucherKind, lines: Vec<LedgerLine>) -> VoucherId {
        let id = self.id();
        let v = Voucher {
            id,
            date: day(i, d),
            party: None,
            ..invoice(base, VoucherMode::AsVoucher, SUPPLIER, None, lines)
        };
        self.post(i, v)
    }

    /// Settles part of an open bill, or keeps some money on account.
    fn settle(&mut self, i: i32, d: u8) {
        let open: Vec<_> = self.own.bills.iter().filter(|(_, b)| **b != 0)
            .map(|((l, n), b)| (*l, n.clone(), *b)).collect();
        if open.is_empty() {
            return;
        }
        let (who, name, balance) = open[usize::try_from(self.rng.upto(open.len() as u64)).unwrap()].clone();
        let part = if self.rng.upto(3) == 0 { (balance.abs() / 3).max(1) } else { balance.abs() };
        let mut l = if balance > 0 { cr(who, part) } else { dr(who, part) };
        l.bills = vec![BillAllocation {
            kind: BillRefKind::Against,
            name,
            due_date: None,
            credit_days: None,
            amount: l.amount,
        }].into();
        let money = if self.rng.upto(4) == 0 { CASH } else { BANK };
        if balance > 0 {
            self.plain_voucher(i, d, BaseVoucherKind::Receipt, vec![dr(money, part), l]);
        } else {
            self.plain_voucher(i, d, BaseVoucherKind::Payment, vec![l, cr(BANK, part)]);
        }
    }

    fn freight(&mut self, i: i32, d: u8) {
        let paise = self.rng.between(100_000, 900_000);
        let id = self.id();
        let mut v = Voucher {
            id,
            date: day(i, d),
            reverse_charge: true,
            ..invoice(BaseVoucherKind::Purchase, VoucherMode::AccountingInvoice, CARRIER, Some(29),
                vec![dr(FREIGHT, paise)])
        };
        v.reference = Some(format!("LR-{}", id.0).into());
        v.reference_date = Some(day(i, d));
        v.rare.supply_date = Some(day(i, d));
        let built = ok(self.api.invoice_gst(&v));
        v.ledger_lines = built.ledger_lines.into();
        v.gst = Some(Box::new(built.stored));
        self.post(i, v);
        *self.own.rcm.entry(i).or_default() += paise;
    }

    fn month(&mut self, i: i32) {
        for d in 1..=27_u8 {
            match self.rng.upto(12) {
                0..=2 => {
                    let lines = self.goods(false);
                    let (who, inter) = if self.rng.upto(3) == 0 { (MH_SUPPLIER, true) } else { (SUPPLIER, false) };
                    if !lines.is_empty() {
                        self.trade(i, d, BaseVoucherKind::Purchase, who, inter, lines);
                    }
                }
                3..=6 => {
                    let lines = self.goods(true);
                    let who = [KA_BUYER, MH_BUYER, CONSUMER][usize::try_from(self.rng.upto(3)).unwrap()];
                    if !lines.is_empty() {
                        let id = self.trade(i, d, BaseVoucherKind::Sales, who, who == MH_BUYER, lines);
                        self.own.sales.push((id, i));
                    }
                }
                7 => self.settle(i, d),
                8 => {
                    self.settle(i, d);
                    let a = self.rng.between(1_000, 99_999);
                    self.plain_voucher(i, d, BaseVoucherKind::Payment, vec![dr(RENT, a), cr(BANK, a)]);
                }
                9 => self.freight(i, d),
                10 => {
                    if self.rng.upto(2) == 0 { self.sales_return(i, d) } else { self.purchase_return(i, d) }
                }
                _ => self.transfer(i, d),
            }
        }
    }

    fn sales_return(&mut self, i: i32, d: u8) {
        if self.own.sales.is_empty() { return; }
        let n = usize::try_from(self.rng.upto(self.own.sales.len() as u64)).unwrap();
        let (sale, _) = self.own.sales.swap_remove(n);
        let books = ok(self.api.books());
        let s = books.vouchers[&sale].clone();
        let mut l = s.inventory_lines[0].clone();
        let q: i64 = l.qty.0.try_into().unwrap();
        let back = (q / 2).max(1);
        let amount = small(div_round(i128::from(l.amount.get()) * i128::from(back), i128::from(q)));
        l.qty = Qty(Decimal::from(back));
        l.amount = Paise::new(amount);
        l.discount_percent = None;
        l.rate = Rate(Decimal::new(amount, 2) / Decimal::from(back));
        l.godowns[0].qty = l.qty;
        l.godowns[0].amount = l.amount;
        let who = s.party.unwrap();
        self.note(i, d, BaseVoucherKind::CreditNote, who, who == MH_BUYER, l, &s);
    }

    fn purchase_return(&mut self, i: i32, d: u8) {
        let books = ok(self.api.books());
        let found = books.vouchers.values().filter(|v| v.type_id == vtype(BaseVoucherKind::Purchase)
            && !v.inventory_lines.is_empty()
            && i32::from(u8::from(v.date.month())) == i32::from(u8::from(day(i, 1).month()))
            && v.date.year() == day(i, 1).year()).next_back().cloned();
        let Some(p) = found else { return };
        let mut l = p.inventory_lines[0].clone();
        let g = l.godowns[0].godown;
        if self.own.stock.get(&(l.item, g)).copied().unwrap_or(0) < 1 || l.qty.0 < Decimal::from(2) { return; }
        let q: i64 = l.qty.0.try_into().unwrap();
        let amount = small(div_round(i128::from(l.amount.get()), i128::from(q)));
        l.qty = Qty(Decimal::ONE);
        l.amount = Paise::new(amount);
        l.discount_percent = None;
        l.rate = Rate(Decimal::new(amount, 2));
        l.godowns[0].qty = l.qty;
        l.godowns[0].amount = l.amount;
        let who = p.party.unwrap();
        self.note(i, d, BaseVoucherKind::DebitNote, who, who == MH_SUPPLIER, l, &p);
    }

    fn note(&mut self, i: i32, d: u8, base: BaseVoucherKind, who: LedgerId, inter: bool,
        l: InventoryLine, _against: &Voucher) {
        self.trade(i, d, base, who, inter, vec![l]);
    }

    fn transfer(&mut self, i: i32, d: u8) {
        let it = StockItemId(u32::try_from(self.rng.between(1, 5)).unwrap());
        let have = self.own.stock.get(&(it, MAIN)).copied().unwrap_or(0);
        if have < 2 { return; }
        let q = have / 2;
        let mut a = self.line(it, q, 10_000, 0, MAIN, SALES);
        a.ledger = None;
        a.refs.side = Some(JournalSide::Source);
        let mut b = a.clone();
        b.refs.side = Some(JournalSide::Destination);
        b.godowns[0].godown = STORE;
        let id = self.id();
        let v = Voucher {
            id,
            date: day(i, d),
            party: None,
            inventory_lines: vec![a, b].into(),
            ..invoice(BaseVoucherKind::StockJournal, VoucherMode::AsVoucher, SUPPLIER, None, Vec::new())
        };
        self.post(i, v);
        *self.own.stock.get_mut(&(it, MAIN)).unwrap() -= q;
        *self.own.stock.entry((it, STORE)).or_default() += q;
    }

    /// The closing quantity and value of `it` at the end of month `i`, by its own method.
    fn value(&self, it: StockItemId, i: i32) -> (i64, i64) {
        let moves: Vec<_> = self.own.moves[&it].iter().filter(|(m, _)| *m <= i).copied().collect();
        match methods(it) {
            ValuationMethod::AverageCost => average(&moves, i),
            ValuationMethod::Fifo => fifo(&moves, i),
            _ => {
                let mut q = 0;
                let mut last = (1, 0);
                for (_, m) in moves {
                    match m {
                        Move::In(n, v) => { q += n; last = (n, v); }
                        Move::Out(n) | Move::SupplierReturn(n, _) => q -= n,
                        Move::CustomerReturn(n) => q += n,
                    }
                }
                (q, small(div_round(i128::from(q) * i128::from(last.1), i128::from(last.0))))
            }
        }
    }

    fn report(&self, kind: ReportKind, from: Date, to: Date, columns: ColumnSpec) -> Report {
        ok(self.api.report(&params(kind, from, to, columns)))
    }
}

fn params(kind: ReportKind, from: Date, to: Date, columns: ColumnSpec) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(from, to).unwrap(),
        as_of: to,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn average(moves: &[(i32, Move)], end: i32) -> (i64, i64) {
    let (mut pq, mut pv, mut out) = (0_i128, 0_i128, 0_i128);
    let mut year = 0;
    let close = |pq: i128, pv: i128, out: i128| {
        let q = pq - out;
        (q, if pq == 0 { 0 } else { div_round(q * pv, pq) })
    };
    for (m, mv) in moves {
        while (*m).max(0) / 12 > year {
            (pq, pv) = close(pq, pv, out);
            out = 0;
            year += 1;
        }
        match *mv {
            Move::In(q, v) => { pq += i128::from(q); pv += i128::from(v); }
            Move::Out(q) => out += i128::from(q),
            Move::CustomerReturn(q) => out -= i128::from(q),
            Move::SupplierReturn(q, v) => { pq -= i128::from(q); pv -= i128::from(v); }
        }
    }
    while end / 12 > year {
        (pq, pv) = close(pq, pv, out);
        out = 0;
        year += 1;
    }
    let (q, v) = close(pq, pv, out);
    (small(q), small(v))
}

/// First in first out, a customer's return as fewer issues and a supplier's as an issue.
fn fifo(moves: &[(i32, Move)], end: i32) -> (i64, i64) {
    let mut layers: Vec<(i64, i64)> = Vec::new();
    let mut issued: Vec<(i64, i64)> = Vec::new();
    let mut year = 0;
    for (m, mv) in moves.iter().copied().chain([(end, Move::Out(0))]) {
        while m.max(0) / 12 > year {
            let q = layers.iter().map(|l| l.0).sum();
            let v = layers.iter().map(|l| l.1).sum();
            layers = vec![(q, v)];
            year += 1;
        }
        match mv {
            Move::In(q, v) => layers.push((q, v)),
            Move::Out(q) | Move::SupplierReturn(q, _) => {
                let mut left = q;
                while left > 0 {
                    let (lq, lv) = layers[0];
                    let take = left.min(lq);
                    let cost = if take == lq { lv } else {
                        small(div_round(i128::from(lv) * i128::from(take), i128::from(lq)))
                    };
                    if take == lq { layers.remove(0); } else { layers[0] = (lq - take, lv - cost); }
                    issued.push((take, cost));
                    left -= take;
                }
            }
            Move::CustomerReturn(q) => {
                let mut left = q;
                while left > 0 {
                    let (iq, iv) = issued.pop().unwrap();
                    let take = left.min(iq);
                    let cost = small(div_round(i128::from(iv) * i128::from(take), i128::from(iq)));
                    if take < iq { issued.push((iq - take, iv - cost)); }
                    layers.insert(0, (take, cost));
                    left -= take;
                }
            }
        }
    }
    (layers.iter().map(|l| l.0).sum(), layers.iter().map(|l| l.1).sum())
}

fn show(r: &Report) -> String {
    use std::fmt::Write as _;
    let mut s = format!("== {} {} {}\n", r.title, r.params.period.from(), r.params.period.to());
    writeln!(s, "{:?}", r.columns.iter().map(|c| c.label.clone()).collect::<Vec<_>>()).unwrap();
    for row in &r.rows {
        writeln!(s, "{}{} [{:?}] {}", " ".repeat(usize::from(row.depth) * 2), row.label, row.kind,
            row.cells.iter().map(text).collect::<Vec<_>>().join(" | ")).unwrap();
    }
    writeln!(s, "TOTAL {}", r.totals.iter().map(text).collect::<Vec<_>>().join(" | ")).unwrap();
    for n in &r.notes { writeln!(s, "note: {n}").unwrap(); }
    s
}
fn text(c: &Cell) -> String {
    match c {
        Cell::Amount(a) => format!("{}", signed(*a)),
        Cell::Signed(p) => p.get().to_string(),
        Cell::Qty(q) => format!("q{}", q.0.normalize()),
        Cell::Text(t) => t.clone(),
        Cell::Date(d) => d.to_string(),
        Cell::Empty => String::new(),
        Cell::Provisional { amount, .. } => format!("~{}", signed(*amount)),
        Cell::Unsupported(u) => format!("UNSUPPORTED {}: {}", u.what, u.reason),
    }
}

#[test]
fn look() {
    let (_dir, mut d) = Driver::new(0x9E37_79B9_7F4A_7C15);
    for i in 0..2 { d.month(i); }
    let (from, to) = (day(0, 1), month_end(1));
    for kind in [ReportKind::TrialBalance, ReportKind::ProfitAndLoss, ReportKind::BalanceSheet,
        ReportKind::StockSummary, ReportKind::GodownSummary, ReportKind::Outstanding { receivable: true },
        ReportKind::Outstanding { receivable: false }, ReportKind::Register(BaseVoucherKind::Sales),
        ReportKind::Analysis(ledgerly_reports::analysis::AnalysisKind::CashFlow),
        ReportKind::Analysis(ledgerly_reports::analysis::AnalysisKind::CashBankBook),
        ReportKind::Analysis(ledgerly_reports::analysis::AnalysisKind::FundsFlow),
        ReportKind::Analysis(ledgerly_reports::analysis::AnalysisKind::RatioAnalysis),
    ] {
        let r = d.report(kind, from, to, ColumnSpec::Single);
        println!("{}", show(&r));
    }
    println!("{:?}", d.own.balances);
    for it in 1..=5 { println!("{it} {:?}", d.value(StockItemId(it), 1)); }
    println!("out {:?} itc {:?} rcm {:?}", d.own.out, d.own.itc, d.own.rcm);
    println!("{:#?}", ok(d.api.gstr3b(&gstin_of(COMPANY), Period::new(day(1,1), to).unwrap())));
    let _ = (RowKind::Group, DrillKey::Ledger(BANK), FinancialYear::containing(from), TaxLedgerKind::Cgst, VoucherStatus::Regular);
}
