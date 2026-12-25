//! Round s111: an old sales bill entered as a sales voucher with no tax. Its tax was charged and
//! returned before the books began, so what GSTR-1 and GSTR-3B say about it must not lead the user
//! to charge it again: beside saving a new sale with its tax, they name the party's opening bills.
//!
//! Provenance: `derived`. CGST Act s.12(2) and s.37 have a supply returned once, for the period
//! its time of supply falls in, so a bill of March 2026 is in no return of October 2026 (the
//! sources are the ones in `ledgerly_gst::untaxed_supply`). The buyer owes the same 1,18,000.00
//! either way: 1,00,000.00 with 18 per cent of the year before.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, CurrencyCommand};
use ledgerly_core::{LedgerId, Outcome, Paise, Period, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, OpeningBill, Voucher,
    VoucherMode,
};
use s23_fixture::{COMPANY, KA_BUYER, PURCHASE, SALES, company_file, gstin_of, invoice, items, ok};
use time::macros::date;

const OWED: Paise = Paise::new(11_800_000);

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// The company with bill OLD/7 of 1,18,000.00 entered as a sale of October with no tax line.
fn with_old_bill() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let mut buyer = ok(api.books()).masters.ledgers.remove(&KA_BUYER).unwrap();
    buyer.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api.execute(Command::AlterLedger(buyer)));
    let mut party = line(KA_BUYER, SignedAmount::dr(OWED));
    party.bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: "OLD/7".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(OWED),
    }]
    .into();
    let mut v = Voucher {
        inventory_lines: items(1, OWED.get(), SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            KA_BUYER,
            Some(29),
            vec![party, line(SALES, SignedAmount::cr(OWED))],
        )
    };
    v.number = Some("OLD/7".to_owned().into());
    ok(api.execute(Command::PostVoucher(v)));
    (dir, api)
}

#[test]
fn the_reason_names_the_opening_bills_and_warns_against_tax_on_tax() {
    let (_dir, api) = with_old_bill();
    let gstr1 = ok(api.gstr1(&gstin_of(COMPANY), october()));
    let held = gstr1.buckets.iter().find(|b| b.voucher == VoucherId(1));
    let in_gstr1 = held.unwrap().reason.clone().unwrap();
    let in_gstr3b = match api.gstr3b(&gstin_of(COMPANY), october()).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(w) => panic!("counted: {:?}", w.outward_tax),
    };
    for why in [in_gstr1, in_gstr3b] {
        // The sale of this period: its tax is added, and not on an amount that has it already.
        assert!(why.contains("save it with its tax"), "{why}");
        assert!(why.contains("already includes the tax"), "{why}");
        // The bill from before: no tax, the opening bills.
        assert!(why.contains("before the books begin"), "{why}");
        assert!(why.contains("add no tax"), "{why}");
        assert!(why.contains("Opening bills"), "{why}");
        assert!(why.contains("cancel this voucher"), "{why}");
    }
}

/// Bill OLD/7 of 10 March 2026 as the buyer's only opening bill.
fn enter_opening_bill(api: &mut Api) {
    let bill = OpeningBill {
        name: "OLD/7".to_owned(),
        date: date!(2026 - 03 - 10),
        due_date: None,
        amount: SignedAmount::dr(OWED),
        forex: None,
    };
    let set = CurrencyCommand::SetOpeningBills {
        ledger: KA_BUYER,
        bills: vec![bill],
    };
    ok(api.execute(Command::Currency(set)));
}

fn assert_cleared(api: &Api) {
    let books = ok(api.books());
    let opening = books.masters.ledgers.get(&KA_BUYER).unwrap().opening;
    assert_eq!(opening, SignedAmount::dr(OWED));
    let gstr1 = ok(api.gstr1(&gstin_of(COMPANY), october()));
    assert!(gstr1.is_complete(), "{:?}", gstr1.buckets);
    assert_eq!(gstr1.gstr1.b2b.len(), 0);
    let w = ok(api.gstr3b(&gstin_of(COMPANY), october()));
    assert_eq!(w.outward_taxable_value, Paise::ZERO);
    assert_eq!(w.outward_tax.central, Paise::ZERO);
}

#[test]
fn the_way_it_names_keeps_what_is_owed_and_clears_the_returns() {
    // In the order the reason gives: the voucher cancelled, then the opening bill entered.
    let (_dir, mut api) = with_old_bill();
    ok(api.execute(Command::CancelVoucher(VoucherId(1))));
    enter_opening_bill(&mut api);
    assert_cleared(&api);
}

#[test]
fn a_bill_already_part_paid_can_go_the_same_way() {
    // derived: 18,000.00 set against OLD/7 by a journal leaves 1,00,000.00 owed, before and after.
    let (_dir, mut api) = with_old_bill();
    let paid = SignedAmount::cr(Paise::new(1_800_000));
    let journal = |kind: BillRefKind, name: &str| {
        let mut party = line(KA_BUYER, paid);
        party.bills = vec![BillAllocation {
            kind,
            name: name.to_owned(),
            due_date: None,
            credit_days: None,
            amount: paid,
        }]
        .into();
        Voucher {
            id: VoucherId(2),
            party: None,
            date: date!(2026 - 10 - 08),
            ..invoice(
                BaseVoucherKind::Journal,
                VoucherMode::AsVoucher,
                KA_BUYER,
                None,
                vec![line(PURCHASE, SignedAmount::dr(paid.amount)), party],
            )
        }
    };
    ok(api.execute(Command::PostVoucher(journal(BillRefKind::Against, "OLD/7"))));
    // While it settles the bill, the voucher that opens the bill stays.
    assert!(api.execute(Command::CancelVoucher(VoucherId(1))).is_err());
    let mut on_account = journal(BillRefKind::OnAccount, "");
    let mut settled = journal(BillRefKind::Against, "OLD/7");
    let number = ok(api.books())
        .vouchers
        .get(&VoucherId(2))
        .unwrap()
        .number
        .clone();
    on_account.number.clone_from(&number);
    settled.number = number;
    ok(api.execute(Command::AlterVoucher(on_account)));
    ok(api.execute(Command::CancelVoucher(VoucherId(1))));
    enter_opening_bill(&mut api);
    ok(api.execute(Command::AlterVoucher(settled)));
    assert_cleared(&api);
}
