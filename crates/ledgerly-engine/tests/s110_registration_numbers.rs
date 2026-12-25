//! Round s110: the numbers of a company with several GSTINs.
//!
//! provenance: derived. CGST Rules, Rule 46(b): the invoice's serial number is "unique for a
//! financial year"; CGST Act s.25(4): each registration of one person is a distinct person (both
//! read 2026-12-21). So each registration's invoices run 1, 2, 3 on their own. A voucher that
//! records no GSTIN may belong to any, so its number is used up in all of them. The expected
//! numbers are counted by hand in each test. The index must give what reading every voucher gives.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "tests may unwrap and index (engineering rule B2)"
)]

use ledgerly_core::{
    CompanyId, Date, GroupId, Gstin, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
    VoucherTypeId,
};
use ledgerly_engine::EngineError;
use ledgerly_engine::numbering::{NumberIndex, next_number_of};
use ledgerly_engine::registration::record_registration;
use ledgerly_engine::vouchers::{
    alter_voucher, cancel_voucher, cancelled_form, delete_voucher, insert_voucher_with_lock,
    post_voucher, post_voucher_indexed,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Books, Company, EntityKind, Features, GstRegistration, Ledger,
    LedgerLine, Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod, Renumbering,
    RestartPeriod, Voucher, VoucherMode, VoucherStatus, VoucherType,
};
use ledgerly_store::Event;
use time::macros::date;

const MH: &str = "27ABCDE1234F1Z0";
const KA: &str = "29ABCDE1234F1ZW";
const TN: &str = "33ABCDE1234F1Z7";

const DEBTOR: LedgerId = LedgerId(1);
const SALES: LedgerId = LedgerId(2);
const T_SALES: VoucherTypeId = VoucherTypeId(1);
const T_JOURNAL: VoucherTypeId = VoucherTypeId(2);
const T_CHALLAN: VoucherTypeId = VoucherTypeId(3);

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn ledger(id: LedgerId, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GroupId(1)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

/// Automatic numbers from 1, bare, restarting each financial year.
fn vtype(id: VoucherTypeId, base: BaseVoucherKind, renumber: Renumbering) -> VoucherType {
    VoucherType {
        id,
        name: format!("{base:?}"),
        base,
        abbreviation: String::new(),
        numbering: NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: false,
            prefix: String::new(),
            suffix: String::new(),
            width: 0,
            restart: RestartPeriod::Yearly,
            series: Vec::new(),
            start: 1,
            prefill_zero: false,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber,
    }
}

fn books(gstins: &[&str]) -> Books {
    let mut masters = Masters::default();
    for l in [ledger(DEBTOR, "Debtor"), ledger(SALES, "Sales")] {
        masters.ledgers.insert(l.id, l);
    }
    for t in [
        vtype(T_SALES, BaseVoucherKind::Sales, Renumbering::Retain),
        vtype(T_JOURNAL, BaseVoucherKind::Journal, Renumbering::Retain),
        vtype(
            T_CHALLAN,
            BaseVoucherKind::DeliveryNote,
            Renumbering::Renumber,
        ),
    ] {
        masters.voucher_types.insert(t.id, t);
    }
    Books {
        company: Company {
            id: CompanyId(1),
            name: "Two States Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(27).unwrap(),
            pan: None,
            registrations: gstins
                .iter()
                .map(|g| GstRegistration {
                    gstin: gstin(g),
                    state: gstin(g).state().unwrap(),
                    effective_from: date!(2026 - 04 - 01),
                    composition: false,
                    type_changes: Vec::new(),
                    address: None,
                })
                .collect(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features {
                gst: true,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Allow,
            ineligible_itc_default: None,
            keyboard_preset: None,
        },
        masters,
        vouchers: std::collections::BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn voucher(id: u64, type_id: VoucherTypeId, date: Date, reg: Option<&str>) -> Voucher {
    let mut rare = ledgerly_model::VoucherRare::new();
    if let Some(text) = reg {
        rare.gst_registration = Some(gstin(text));
    }
    let line = |ledger, amount| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let hundred = Paise::new(10_000);
    Voucher {
        id: VoucherId(id),
        type_id,
        number: None,
        rare,
        date,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AccountingInvoice,
        party: Some(DEBTOR),
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(DEBTOR, SignedAmount::dr(hundred)),
            line(SALES, SignedAmount::cr(hundred)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn events(outcome: Outcome<Vec<Event>>) -> Vec<Event> {
    match outcome {
        Outcome::Value(events) => events,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

/// Posts through the scan and through the index, which must agree, and keeps the result.
fn post(books: &mut Books, v: Voucher) -> String {
    let index = NumberIndex::build(books);
    let scanned = events(post_voucher(v.clone(), books).unwrap());
    let indexed = events(post_voucher_indexed(v, books, None, &index).unwrap());
    assert_eq!(scanned, indexed);
    let Some(Event::VoucherPosted(v)) = scanned.into_iter().next() else {
        panic!("one posting");
    };
    let mut kept = index;
    books.vouchers.insert(v.id, v.clone());
    kept.note(&v, books);
    assert_eq!(kept, NumberIndex::build(books), "kept current");
    v.number.as_deref().unwrap().to_owned()
}

fn altered(books: &Books, events: Vec<Event>) -> Books {
    let mut books = books.clone();
    for e in events {
        if let Event::VoucherAltered { after, .. } | Event::VoucherPosted(after) = e {
            books.vouchers.insert(after.id, after);
        } else if let Event::VoucherDeleted { before } = e {
            books.vouchers.remove(&before.id);
        } else {
            panic!("{e:?}");
        }
    }
    books
}

fn numbers(books: &Books) -> Vec<(u64, String)> {
    books
        .vouchers
        .values()
        .map(|v| (v.id.0, v.number.as_deref().unwrap().to_owned()))
        .collect()
}

#[test]
fn each_registration_has_its_own_invoice_1_in_a_year() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    assert_eq!(post(&mut b, voucher(1, T_SALES, d, Some(MH))), "1");
    assert_eq!(post(&mut b, voucher(2, T_SALES, d, Some(MH))), "2");
    assert_eq!(post(&mut b, voucher(3, T_SALES, d, Some(KA))), "1");
    assert_eq!(post(&mut b, voucher(4, T_SALES, d, Some(MH))), "3");
    assert_eq!(post(&mut b, voucher(5, T_SALES, d, Some(KA))), "2");
    // A new financial year starts each of them again.
    let next = date!(2027 - 04 - 01);
    assert_eq!(post(&mut b, voucher(6, T_SALES, next, Some(KA))), "1");
}

#[test]
fn a_number_with_no_registration_recorded_is_used_up_in_each() {
    let mut b = books(&[MH]);
    let d = date!(2026 - 06 - 01);
    // One GSTIN: nothing is recorded, 1 and 2.
    assert_eq!(post(&mut b, voucher(1, T_SALES, d, None)), "1");
    assert_eq!(post(&mut b, voucher(2, T_SALES, d, None)), "2");
    // A second GSTIN is added; the old two say nothing, so both sequences go on from 3.
    b.company.registrations = books(&[MH, KA]).company.registrations;
    assert_eq!(post(&mut b, voucher(3, T_SALES, d, Some(KA))), "3");
    assert_eq!(post(&mut b, voucher(4, T_SALES, d, Some(MH))), "3");
    // One that says nothing takes a number nobody has: after the highest of all, 3.
    assert_eq!(post(&mut b, voucher(5, T_SALES, d, None)), "4");
}

#[test]
fn a_typed_number_is_refused_within_its_registration_only() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_SALES, d, Some(MH)));
    let typed = |id, reg| {
        let mut v = voucher(id, T_SALES, d, reg);
        v.number = Some("1".to_owned().into());
        v
    };
    assert!(post_voucher(typed(2, Some(KA)), &b).is_ok());
    for reg in [Some(MH), None] {
        assert!(matches!(
            post_voucher(typed(2, reg), &b),
            Err(EngineError::Duplicate { .. })
        ));
    }
}

#[test]
fn a_journal_is_numbered_for_the_company_whatever_it_records() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    assert_eq!(post(&mut b, voucher(1, T_JOURNAL, d, Some(MH))), "1");
    assert_eq!(post(&mut b, voucher(2, T_JOURNAL, d, Some(KA))), "2");
    assert_eq!(post(&mut b, voucher(3, T_JOURNAL, d, None)), "3");
}

#[test]
fn the_next_number_is_asked_for_a_registration() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_SALES, d, Some(MH)));
    post(&mut b, voucher(2, T_SALES, d, Some(MH)));
    let vt = b.masters.voucher_types[&T_SALES].clone();
    let index = NumberIndex::build(&b);
    for (reg, expected) in [(Some(MH), "3"), (Some(KA), "1"), (None, "3")] {
        let reg = reg.map(gstin);
        for numbers in [None, Some(&index)] {
            assert_eq!(
                next_number_of(&vt, None, reg.as_ref(), d, &b, numbers).unwrap(),
                expected
            );
        }
    }
}

#[test]
fn a_gstin_the_company_does_not_hold_is_not_recorded() {
    let b = books(&[MH, KA]);
    let e = post_voucher(voucher(1, T_SALES, date!(2026 - 10 - 01), Some(TN)), &b).unwrap_err();
    assert!(e.to_string().contains(TN), "{e}");
}

#[test]
fn an_alteration_records_a_registration_but_never_loses_or_moves_an_invoice() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_SALES, d, None));
    let stored = b.vouchers.get(&VoucherId(1)).unwrap().clone();
    let mut recorded = stored.clone();
    recorded.rare.gst_registration = Some(gstin(KA));
    let b = altered(&b, events(alter_voucher(recorded.clone(), &b).unwrap()));
    assert!(alter_voucher(stored, &b).is_err(), "not lost");
    let mut moved = recorded;
    moved.rare.gst_registration = Some(gstin(MH));
    let e = alter_voucher(moved, &b).unwrap_err();
    assert!(e.to_string().contains("numbered for GSTIN"), "{e}");
}

#[test]
fn a_delivery_note_moves_to_another_registration_only_with_a_free_number() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_CHALLAN, d, Some(MH)));
    post(&mut b, voucher(2, T_CHALLAN, d, Some(KA)));
    post(&mut b, voucher(3, T_CHALLAN, d, Some(KA)));
    // Challan 1 of MH: KA has a 1 already. Challan 2 of KA: MH has no 2.
    let moved = |id, to| {
        let mut v = b.vouchers.get(&VoucherId(id)).unwrap().clone();
        v.rare.gst_registration = Some(gstin(to));
        alter_voucher(v, &b)
    };
    assert!(matches!(moved(1, KA), Err(EngineError::Duplicate { .. })));
    assert!(moved(3, MH).is_ok());
}

#[test]
fn a_deletion_closes_the_gap_in_its_own_registration() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    for (id, reg) in [(1, MH), (2, KA), (3, MH), (4, KA), (5, MH)] {
        post(&mut b, voucher(id, T_CHALLAN, d, Some(reg)));
    }
    // MH: 1, 3, 5 numbered 1, 2, 3; KA: 2, 4 numbered 1, 2. Deleting MH's 1 gives MH 1, 2.
    let after = altered(&b, events(delete_voucher(VoucherId(1), &b).unwrap()));
    let expected = [(2, "1"), (3, "1"), (4, "2"), (5, "2")].map(|(id, n)| (id, n.to_owned()));
    assert_eq!(numbers(&after), expected);
}

#[test]
fn numbers_do_not_move_past_a_voucher_that_records_none() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_CHALLAN, d, Some(MH)));
    post(&mut b, voucher(2, T_CHALLAN, d, None));
    let Outcome::Unsupported(u) = delete_voucher(VoucherId(1), &b).unwrap() else {
        panic!("voucher 2 may be of either sequence");
    };
    assert!(u.reason.contains("voucher '2'"), "{}", u.reason);
}

#[test]
fn an_insertion_moves_only_its_own_registration() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    for (id, reg) in [(1, MH), (2, KA), (3, MH)] {
        post(&mut b, voucher(id, T_CHALLAN, d, Some(reg)));
    }
    let insert = |reg| {
        insert_voucher_with_lock(
            voucher(9, T_CHALLAN, d, Some(reg)),
            VoucherId(1),
            &b,
            None,
            &|_| None,
        )
    };
    let after = altered(&b, events(insert(MH).unwrap()));
    // The new one is 1; MH's 1 and 2 become 2 and 3; KA's 1 stays.
    let expected = [(1, "2"), (2, "1"), (3, "3"), (9, "1")].map(|(id, n)| (id, n.to_owned()));
    assert_eq!(numbers(&after), expected);
    assert!(insert(KA).is_err(), "it goes before a voucher of MH");
}

#[test]
fn an_old_voucher_is_recorded_even_when_cancelled_and_nothing_else_changes() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_SALES, d, None));
    assert!(cancel_voucher(VoucherId(1), &b).is_ok());
    let cancelled = cancelled_form(b.vouchers.get(&VoucherId(1)).unwrap());
    b.vouchers.insert(VoucherId(1), cancelled.clone());
    let made = record_registration(VoucherId(1), &gstin(KA), &b, None).unwrap();
    let mut expected = cancelled.clone();
    expected.rare.gst_registration = Some(gstin(KA));
    assert_eq!(
        made,
        [Event::VoucherAltered {
            before: cancelled,
            after: expected
        }]
    );
    let after = altered(&b, made);
    let again = |to| record_registration(VoucherId(1), &gstin(to), &after, None);
    assert_eq!(again(KA).unwrap(), Vec::new(), "said already");
    assert!(again(MH).is_err(), "it is KA's");
}

#[test]
fn a_locked_or_foreign_registration_is_not_recorded() {
    let mut b = books(&[MH, KA]);
    let d = date!(2026 - 10 - 01);
    post(&mut b, voucher(1, T_SALES, d, None));
    assert!(matches!(
        record_registration(VoucherId(1), &gstin(MH), &b, Some(d)),
        Err(EngineError::PeriodLocked { .. })
    ));
    assert!(record_registration(VoucherId(1), &gstin(TN), &b, None).is_err());
}
