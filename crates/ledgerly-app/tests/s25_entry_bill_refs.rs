//! S25: bill-wise details on a journal, with references typed by hand (New Ref, Agst Ref,
//! Advance, On Account) under the party's open bills.
//!
//! The accounting product's Bill-wise Details screen opens on any voucher whose ledger tracks
//! bills and takes one of four reference types: New Ref, Agst Ref, Advance and On Account
//! (<https://help.tallysolutions.com/article/Tally.ERP9/sales/sales-of-goods-services-tally.htm>, read 2026-11-29; Advance and Agst Ref also in
//! <https://help.tallysolutions.com/advances-received/>, read 2026-11-29). The mock is
//! `design/mock-v2/index.html` state `journal.bill-wise`.
//!
//! Provenance: `derived`. A journal that books Vardhaman Logistics' bill VL/902 for 1,840.00
//! (Dr Freight inward, Cr Vardhaman Logistics) adds VL/902 to the party's open bills with 1,840.00
//! open on the credit side; a journal that settles 150.00 of VL/861 (open 1,50,000.00 Cr) leaves
//! 1,50,000.00 - 150.00 = 1,49,850.00 open.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::{Field, VoucherEntryScreen};
use ledgerly_core::{Clock, DrCr, FinancialYear, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, Books, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn sample(name: &str) -> Api {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s25_entry_bill_refs");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.ledgerly"));
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

fn books(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn ledger(b: &Books, name: &str) -> LedgerId {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn journal(b: &Books) -> VoucherEntryScreen {
    let t = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    match VoucherEntryScreen::open(
        b,
        t,
        FinancialYear::april(2026).unwrap(),
        date!(2026 - 11 - 20),
    )
    .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn open_bills(api: &Api, party: LedgerId) -> Vec<ledgerly_api::OpenBill> {
    match api.open_bills(party, date!(2026 - 11 - 20)).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn build(s: &VoucherEntryScreen, b: &Books) -> Voucher {
    match s
        .draft()
        .build_voucher(
            &b.masters,
            FinancialYear::april(2026).unwrap(),
            b.company.books_begin,
        )
        .unwrap()
    {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// F7, Freight inward Dr 1,840.00, then Vardhaman Logistics on line 2 with the offered 1,840.00
/// accepted: the bill-wise details of line 2 open, and the engine's open bills are handed in.
fn vardhaman_credit(api: &Api, b: &Books) -> VoucherEntryScreen {
    let mut s = journal(b);
    s.set_ledger_text(0, "Freight inward");
    s.submit(&b.masters);
    s.set_amount_text(0, "1840");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, "Vardhaman Logistics");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Amount(1), "{:?}", s.error_text());
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Bill(0), "{:?}", s.error_text());
    let party = ledger(b, "Vardhaman Logistics");
    s.set_open_bills(party, open_bills(api, party));
    s
}

#[test]
fn a_journal_line_of_a_party_that_tracks_bills_opens_its_bill_wise_details() {
    let api = sample("opens");
    let b = books(&api);
    let s = vardhaman_credit(&api, &b);
    let names: Vec<&str> = s
        .open_bills()
        .unwrap()
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert!(names.contains(&"VL/861"), "{names:?}");
    // The line is a credit, like the open bill VL/861: nothing is offered against it, and the
    // keyboard skips it (an Against must be on the side opposite the bill, which the engine's
    // `validate_bill_refs` enforces).
    assert!(
        s.draft().rows[1]
            .bills
            .iter()
            .all(|x| x.amount_text.is_empty())
    );
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
}

#[test]
fn a_new_ref_typed_under_the_open_bills_is_saved_and_opens_the_bill() {
    let mut api = sample("new-ref");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    // The party's open bills are all on the line's own side (credit), so none takes an amount
    // here: the keyboard goes straight to the other references.
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
    s.set_ref_kind_text(0, "n");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefName(0), "{:?}", s.error_text());
    assert_eq!(s.draft().rows[1].refs[0].kind_text, "New Ref");
    s.set_ref_name_text(0, "VL/902");
    s.submit(&b.masters);
    // Round s32: a New Ref asks its due date or credit days next; left empty, it has neither.
    assert_eq!(s.focus(), Field::RefDue(0), "{:?}", s.error_text());
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefAmount(0), "{:?}", s.error_text());
    // derived: the line is 1,840.00 and nothing else is typed, so 1,840.00 is offered.
    assert_eq!(s.draft().rows[1].refs[0].amount_text, "1840.00");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefKind(1));
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Narration, "{:?}", s.error_text());
    let v = build(&s, &b);
    assert_eq!(
        v.ledger_lines[1].bills,
        vec![BillAllocation {
            kind: BillRefKind::New,
            name: "VL/902".to_owned(),
            due_date: None,
            credit_days: None,
            amount: SignedAmount {
                amount: Paise::new(184_000),
                side: DrCr::Cr,
            },
        }]
    );
    match api.execute(Command::PostVoucher(v)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let party = ledger(&books(&api), "Vardhaman Logistics");
    let after = open_bills(&api, party);
    let new = after.iter().find(|o| o.name == "VL/902").unwrap();
    assert_eq!(new.open, SignedAmount::cr(Paise::new(184_000)));
}

#[test]
fn an_agst_ref_on_a_journal_settles_part_of_the_open_bill() {
    let mut api = sample("agst-ref");
    let b = books(&api);
    let party = ledger(&b, "Vardhaman Logistics");
    let before = open_bills(&api, party);
    let vl861 = before.iter().find(|o| o.name == "VL/861").unwrap().open;
    assert_eq!(vl861, SignedAmount::cr(Paise::new(15_000_000)));
    // Dr Vardhaman Logistics 150.00 (the debit settles the credit bill), Cr Freight inward.
    let mut s = journal(&b);
    s.set_ledger_text(0, "Vardhaman Logistics");
    s.submit(&b.masters);
    s.set_amount_text(0, "150");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Bill(0), "{:?}", s.error_text());
    s.set_open_bills(party, before.clone());
    // The debit line is offered against the first open credit bill, for the line's 150.00.
    let first = &before[0].name;
    let offered = s.draft().rows[0]
        .bills
        .iter()
        .find(|x| &x.name == first)
        .unwrap()
        .amount_text
        .clone();
    assert_eq!(offered, "150.00");
    // Enter on the last bill: the bills already add up to the line, so the details are accepted.
    for _ in 0..before.len() {
        s.submit(&b.masters);
    }
    assert_eq!(s.focus(), Field::Ledger(1), "{:?}", s.error_text());
    s.set_ledger_text(1, "Freight inward");
    s.submit(&b.masters);
    s.submit(&b.masters);
    let v = build(&s, &b);
    assert_eq!(v.ledger_lines[0].bills.len(), 1);
    assert_eq!(v.ledger_lines[0].bills[0].kind, BillRefKind::Against);
    let settled = v.ledger_lines[0].bills[0].name.clone();
    match api.execute(Command::PostVoucher(v)).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let was = before.iter().find(|o| o.name == settled).unwrap().open;
    let now = open_bills(&api, party)
        .into_iter()
        .find(|o| o.name == settled)
        .unwrap()
        .open;
    // derived: 150.00 less open on the credit side.
    assert_eq!(
        was.amount.checked_sub(now.amount).unwrap(),
        Paise::new(15_000)
    );
    assert_eq!(now.side, DrCr::Cr);
}

#[test]
fn an_agst_ref_typed_by_hand_must_name_an_open_bill() {
    let api = sample("agst-unknown");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
    s.set_ref_kind_text(0, "ag");
    s.submit(&b.masters);
    s.set_ref_name_text(0, "VL/999");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefName(0));
    assert_eq!(
        s.error_text(),
        Some("No bill named 'VL/999' is open for this party.")
    );
}

#[test]
fn a_type_that_names_none_of_the_four_and_a_new_ref_without_a_name_are_refused() {
    let api = sample("refused");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
    s.set_ref_kind_text(0, "x");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefKind(0));
    assert_eq!(
        s.error_text(),
        Some("The type is New Ref, Agst Ref, Advance or On Account.")
    );
    s.set_ref_kind_text(0, "new");
    s.submit(&b.masters);
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefName(0));
    assert_eq!(s.error_text(), Some("Give the New Ref a name."));
}

#[test]
fn references_that_do_not_add_up_to_the_line_are_not_accepted() {
    let api = sample("short");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
    s.set_ref_kind_text(0, "adv");
    s.submit(&b.masters);
    s.set_ref_name_text(0, "ADV/1");
    s.submit(&b.masters);
    // Round s32: the due date or credit days, left empty.
    s.submit(&b.masters);
    s.set_ref_amount_text(0, "1000");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefKind(1));
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefKind(1));
    assert_eq!(
        s.error_text(),
        Some(
            "The bills settle 1,000.00 of 1,840.00. Make them add up to the line, or clear them to leave it On Account."
        )
    );
}

#[test]
fn enter_on_an_empty_type_with_nothing_typed_leaves_the_line_on_account() {
    let api = sample("on-account");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::Narration, "{:?}", s.error_text());
    let v = build(&s, &b);
    assert_eq!(v.ledger_lines[1].bills.len(), 1);
    assert_eq!(v.ledger_lines[1].bills[0].kind, BillRefKind::OnAccount);
    assert_eq!(
        v.ledger_lines[1].bills[0].amount,
        SignedAmount::cr(Paise::new(184_000))
    );
}

#[test]
fn esc_in_the_references_goes_back_to_the_amount_and_the_line_is_not_saved_without_them() {
    let api = sample("esc");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    s.close_bills();
    assert_eq!(s.focus(), Field::Amount(1));
    let err = s
        .draft()
        .build_voucher(
            &b.masters,
            FinancialYear::april(2026).unwrap(),
            b.company.books_begin,
        )
        .unwrap_err();
    assert_eq!(
        err,
        ledgerly_app::screens::voucher_entry::DraftError::BillsNeeded { line: 2 }
    );
}

#[test]
fn an_agst_ref_typed_by_hand_on_the_bills_own_side_is_refused() {
    // VL/861 is open on the credit side and the line is a credit: an Against must be on the side
    // opposite the bill (`ledgerly_engine::bills::validate_bill_refs`), so the screen refuses it
    // at the name instead of letting the engine refuse the voucher on save.
    let api = sample("agst-same-side");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    s.set_ref_kind_text(0, "ag");
    s.submit(&b.masters);
    s.set_ref_name_text(0, "VL/861");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefName(0));
    assert_eq!(
        s.error_text(),
        Some(
            "VL/861 is open on the credit side, like this line; an Agst Ref settles a bill from the other side. Type a New Ref instead."
        )
    );
}

#[test]
fn an_agst_ref_typed_by_hand_on_a_bill_listed_above_is_refused() {
    // On a debit line VL/861 is listed above with its own amount field; typing it again below
    // would settle the one bill twice, so the screen sends the user to the row above.
    let api = sample("agst-listed");
    let b = books(&api);
    let party = ledger(&b, "Vardhaman Logistics");
    let bills = open_bills(&api, party);
    let mut s = journal(&b);
    s.set_ledger_text(0, "Vardhaman Logistics");
    s.submit(&b.masters);
    s.set_amount_text(0, "150");
    s.submit(&b.masters);
    s.set_open_bills(party, bills.clone());
    for x in &mut s.draft_mut().rows[0].bills {
        x.amount_text.clear();
    }
    for _ in 0..bills.len() {
        if matches!(s.focus(), Field::Bill(_)) {
            s.submit(&b.masters);
        }
    }
    assert_eq!(s.focus(), Field::RefKind(0), "{:?}", s.error_text());
    s.set_ref_kind_text(0, "ag");
    s.submit(&b.masters);
    s.set_ref_name_text(0, "VL/861");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefName(0));
    assert_eq!(
        s.error_text(),
        Some("VL/861 is listed above; type its amount on its own row.")
    );
}

/// Round s32: "Due Date or Credit Days" in the Bill-wise Details screen
/// (<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/01_Accounting_Vouchers/Print_Pymt_Rcpt_JV_Due_Date.htm>,
/// read 2026-12-06: "enter the Due Date or Credit Days"; it applies to New Ref, Agst Ref and
/// Advance). Here a New Ref or an Advance asks it after the name: a number is credit days and
/// reads "30 days"; a date reads dd-mm-yyyy; anything else is refused and Enter stays.
// provenance: derived from the page above: what is typed is what is saved.
#[test]
fn a_new_ref_takes_credit_days_or_a_due_date_and_saves_them() {
    let api = sample("due");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    s.set_ref_kind_text(0, "n");
    s.submit(&b.masters);
    s.set_ref_name_text(0, "VL/902");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefDue(0));
    s.set_ref_due_text(0, "soon");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefDue(0));
    assert_eq!(
        s.error_text(),
        Some("Type the credit days (30) or the due date (dd-mm-yyyy).")
    );
    s.set_ref_due_text(0, "30");
    s.submit(&b.masters);
    assert_eq!(s.draft().rows[1].refs[0].due_text, "30 days");
    assert_eq!(s.focus(), Field::RefAmount(0));
    s.submit(&b.masters);
    s.submit(&b.masters);
    let v = build(&s, &b);
    assert_eq!(v.ledger_lines[1].bills[0].credit_days, Some(30));
    assert_eq!(v.ledger_lines[1].bills[0].due_date, None);

    // A date instead, typed short: written out in full and saved as the due date.
    let mut s = vardhaman_credit(&api, &b);
    s.set_ref_kind_text(0, "adv");
    s.submit(&b.masters);
    s.set_ref_name_text(0, "ADV/2");
    s.submit(&b.masters);
    s.set_ref_due_text(0, "21-12-2026");
    s.submit(&b.masters);
    assert_eq!(s.draft().rows[1].refs[0].due_text, "21-12-2026");
    s.submit(&b.masters);
    s.submit(&b.masters);
    let v = build(&s, &b);
    assert_eq!(
        v.ledger_lines[1].bills[0].due_date,
        Some(date!(2026 - 12 - 21))
    );
    assert_eq!(v.ledger_lines[1].bills[0].credit_days, None);
}

/// On Account has no name and no due date: Enter goes from its type to its amount, as before.
// provenance: derived (the page names New Ref, Agst Ref and Advance only).
#[test]
fn on_account_asks_no_due_date() {
    let api = sample("due-on-account");
    let b = books(&api);
    let mut s = vardhaman_credit(&api, &b);
    s.set_ref_kind_text(0, "on");
    s.submit(&b.masters);
    assert_eq!(s.focus(), Field::RefAmount(0));
}
