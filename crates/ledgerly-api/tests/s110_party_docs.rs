//! Round s110: statements of account, payment reminders and balance confirmations through the
//! facade (`ledgerly_api::PartyDocRequest`).
//!
//! Provenance: derived by hand from the vouchers in `setup`, all in 2026. Asha Stores (a customer,
//! bill-wise):
//! - 10 Apr: Dr 10,000.00, new bill A-1 due 10 May;
//! - 5 Jun: Dr 4,000.00, new bill A-2 due 30 Jun;
//! - 20 Jun: Cr 2,500.00 against A-1;
//! - 25 Jun: Dr 1,000.00, new bill A-3 due 31 Jul;
//! - 26 Jun: Cr 300.00 on account.
//!
//! June: opening 10,000.00 Dr; balances 14,000.00, 11,500.00, 12,500.00, 12,200.00 Dr; debits
//! 4,000 + 1,000 = 5,000.00; credits 2,500 + 300 = 2,800.00; closing 10,000 + 5,000 - 2,800 =
//! 12,200.00 Dr.
//!
//! As on 30 Jun: A-1 has 10,000 - 2,500 = 7,500.00 open, 21 (May) + 30 = 51 days overdue, so 31-60
//! days; A-2 has 4,000.00 open, due that day, 0 days; A-3 is not due. Overdue 7,500 + 4,000 =
//! 11,500.00; net 11,500 + 1,000 - 300 = 12,200.00 Dr, the ledger's closing balance.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, Command, CommandResult, PartyDocKind, PartyDocRequest, PartyDocSkip,
    PartyDocWording, PartyDocsRun, PartyDocsStop, PartySide,
};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, Date, GroupId, Gstin, LedgerId, Outcome, Paise, Period,
    SignedAmount, StateCode, VoucherId, VoucherTypeId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Company, EntityKind,
    Features, GstRegistration, Ledger, LedgerLine, NegativeStockPolicy, ReservedGroup, Voucher,
    VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const SALES: LedgerId = LedgerId(1);
const CASH: LedgerId = LedgerId(2);
const ASHA: LedgerId = LedgerId(3);
/// A customer with no vouchers.
const NIL: LedgerId = LedgerId(4);
/// A supplier with no vouchers.
const BHARAT: LedgerId = LedgerId(5);
/// A customer without bill-by-bill details.
const PLAIN: LedgerId = LedgerId(6);

const JUNE_30: Date = date!(2026 - 06 - 30);

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

fn reserved(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: GroupId) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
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

fn value(out: Result<Outcome<CommandResult>, ApiError>) -> CommandResult {
    match out {
        Ok(Outcome::Value(result)) => result,
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: bills.into(),
        cost: Vec::new().into(),
    }
}

fn bill(kind: BillRefKind, name: &str, due: Option<Date>, amount: SignedAmount) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: due,
        credit_days: None,
        amount,
    }
}

/// A journal between Asha Stores (its first line) and `other`.
fn post(api: &mut Api, id: u64, on: Date, bill: BillAllocation, other: LedgerId) {
    let base = if other == CASH {
        BaseVoucherKind::Receipt
    } else {
        BaseVoucherKind::Journal
    };
    let type_id: VoucherTypeId = default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id;
    let amount = bill.amount;
    let back = SignedAmount::from_signed(Paise::new(-amount.to_signed().unwrap().get())).unwrap();
    let voucher = Voucher {
        id: VoucherId(id),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: vec![
            line(ASHA, amount, vec![bill]),
            line(other, back, Vec::new()),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    value(api.execute(Command::PostVoucher(voucher)));
}

fn dr(rupees: i64) -> SignedAmount {
    SignedAmount::dr(Paise::new(rupees * 100))
}

fn cr(rupees: i64) -> SignedAmount {
    SignedAmount::cr(Paise::new(rupees * 100))
}

fn setup() -> (tempfile::TempDir, PathBuf, Api) {
    setup_of(&company())
}

fn setup_of(company: &Company) -> (tempfile::TempDir, PathBuf, Api) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = Api::create(&dir.path().join("c.ledgerly"), company, clock()).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let debtors = reserved(ReservedGroup::SundryDebtors);
    let creditors = reserved(ReservedGroup::SundryCreditors);
    for (id, name, group, bill_wise) in [
        (
            SALES,
            "Sales",
            reserved(ReservedGroup::SalesAccounts),
            false,
        ),
        (CASH, "Cash", reserved(ReservedGroup::CashInHand), false),
        (ASHA, "Asha Stores", debtors, true),
        (NIL, "Nil Traders", debtors, true),
        (BHARAT, "Bharat Mills", creditors, true),
        (PLAIN, "Plain Traders", debtors, false),
    ] {
        let mut l = ledger(id, name, group);
        l.bill_wise = bill_wise.then_some(BillWiseConfig {
            default_credit_days: None,
        });
        value(api.execute(Command::CreateLedger(l)));
    }
    let new = BillRefKind::New;
    let a1 = bill(new, "A-1", Some(date!(2026 - 05 - 10)), dr(10_000));
    post(&mut api, 1, date!(2026 - 04 - 10), a1, SALES);
    let a2 = bill(new, "A-2", Some(JUNE_30), dr(4_000));
    post(&mut api, 2, date!(2026 - 06 - 05), a2, SALES);
    let paid = bill(BillRefKind::Against, "A-1", None, cr(2_500));
    post(&mut api, 3, date!(2026 - 06 - 20), paid, CASH);
    let a3 = bill(new, "A-3", Some(date!(2026 - 07 - 31)), dr(1_000));
    post(&mut api, 4, date!(2026 - 06 - 25), a3, SALES);
    let loose = bill(BillRefKind::OnAccount, "", None, cr(300));
    post(&mut api, 5, date!(2026 - 06 - 26), loose, CASH);
    (dir, out, api)
}

fn june() -> PartyDocRequest {
    PartyDocRequest::Statement(Period::new(date!(2026 - 06 - 01), JUNE_30).unwrap())
}

/// The strings a PDF writes as text, read back from the uncompressed content streams.
fn texts(pdf: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < pdf.len() {
        if pdf[i] != b'(' {
            i += 1;
            continue;
        }
        let mut depth = 1;
        let mut s = Vec::new();
        i += 1;
        while i < pdf.len() && depth > 0 {
            match pdf[i] {
                b'\\' => {
                    i += 1;
                    s.push(pdf[i]);
                }
                b'(' => {
                    depth += 1;
                    s.push(b'(');
                }
                b')' => {
                    depth -= 1;
                    if depth > 0 {
                        s.push(b')');
                    }
                }
                other => s.push(other),
            }
            i += 1;
        }
        out.push(String::from_utf8(s).unwrap());
    }
    out
}

fn letter(api: &Api, ledger: LedgerId, request: &PartyDocRequest) -> Vec<String> {
    match api.party_doc(ledger, request) {
        Ok(Outcome::Value(doc)) => texts(&doc.pdf),
        other => panic!("expected a letter, got {other:?}"),
    }
}

/// Asserts that `wanted` come one after the other, in this order, among `texts`.
fn in_order(texts: &[String], wanted: &[&str]) {
    let mut rest = texts.iter();
    for w in wanted {
        assert!(rest.any(|t| t == w), "{w} is not in its place in {texts:?}");
    }
}

fn run(api: &Api, parties: &[LedgerId], request: &PartyDocRequest, out: &Path) -> PartyDocsRun {
    match api.write_party_docs(parties, request, out, &CancelToken::new(), &mut |_, _| {}) {
        Ok(Outcome::Value(run)) => run,
        other => panic!("expected a run, got {other:?}"),
    }
}

fn reasons(run: &PartyDocsRun) -> Vec<(LedgerId, PartyDocSkip)> {
    run.skipped
        .iter()
        .map(|s| (s.ledger, s.reason.clone()))
        .collect()
}

#[test]
fn a_statement_has_the_opening_each_voucher_the_running_balance_and_the_closing() {
    let (_dir, _out, api) = setup();
    let texts = letter(&api, ASHA, &june());
    in_order(
        &texts,
        &[
            "Test Traders",
            "Statement of account",
            "01-06-2026 to 30-06-2026",
            "Asha Stores",
            "Opening Balance",
            "10,000.00 Dr",
            "4,000.00",
            "14,000.00 Dr",
            "2,500.00",
            "11,500.00 Dr",
            "1,000.00",
            "12,500.00 Dr",
            "300.00",
            "12,200.00 Dr",
            "Total",
            "5,000.00",
            "2,800.00",
            "Closing Balance",
            "12,200.00 Dr",
        ],
    );
}

#[test]
fn a_letter_names_each_gstin_in_force_on_its_last_day_once() {
    // derived: CGST Act s.25 gives a person one registration in a State with one GSTIN, and a
    // change to the composition levy (s.10) does not change it, so a GSTIN kept as two entries is
    // printed once. A registration from 1 July 2026 is not the company's on 30 June, and is on 1
    // July. GSTIN bodies are made up; the check characters come from the library.
    let of = |first14: &str, from: Date, composition: bool| {
        let check = gstin_check_character(first14).unwrap();
        let gstin = Gstin::parse(&format!("{first14}{check}")).unwrap();
        GstRegistration {
            state: gstin.state().unwrap(),
            gstin,
            effective_from: from,
            composition,
            type_changes: Vec::new(),
            address: None,
        }
    };
    let regular = of("27ABCDE1234F1Z", date!(2026 - 04 - 01), false);
    let composition = of("27ABCDE1234F1Z", date!(2026 - 06 - 01), true);
    let later = of("29ABCDE1234F1Z", date!(2026 - 07 - 01), false);
    let company = Company {
        registrations: vec![regular.clone(), composition, later.clone()],
        ..company()
    };
    let (_dir, _out, api) = setup_of(&company);
    let gstins = |on: Date| -> Vec<String> {
        letter(&api, ASHA, &PartyDocRequest::Confirmation(on))
            .into_iter()
            .filter(|t| t.starts_with("GSTIN: "))
            .collect()
    };
    let first = format!("GSTIN: {}", regular.gstin.as_str());
    let second = format!("GSTIN: {}", later.gstin.as_str());
    assert_eq!(gstins(JUNE_30), std::slice::from_ref(&first));
    assert_eq!(gstins(date!(2026 - 07 - 01)), [first, second]);
}

#[test]
fn a_reminder_lists_the_overdue_bills_and_not_the_one_that_is_not_due() {
    let (_dir, _out, api) = setup();
    let texts = letter(&api, ASHA, &PartyDocRequest::Reminder(JUNE_30));
    for bill in [
        [
            "A-1",
            "10-04-2026",
            "10-05-2026",
            "51",
            "31-60 days",
            "7,500.00 Dr",
        ],
        [
            "A-2",
            "05-06-2026",
            "30-06-2026",
            "0",
            "0-30 days",
            "4,000.00 Dr",
        ],
    ] {
        in_order(&texts, &bill);
    }
    in_order(
        &texts,
        &[
            "Total overdue",
            "11,500.00 Dr",
            "Net outstanding",
            "12,200.00 Dr",
        ],
    );
    in_order(&texts, &["Not yet due", "1,000.00 Dr"]);
    assert!(!texts.iter().any(|t| t == "A-3"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "300.00 Cr"), "{texts:?}");
}

#[test]
fn a_confirmation_states_the_balance_on_the_date() {
    // On 5 Jun only the bills of 10 Apr and 5 Jun are in: 10,000 + 4,000 = 14,000.00 Dr.
    let (_dir, _out, api) = setup();
    let on = PartyDocRequest::Confirmation(date!(2026 - 06 - 05));
    let texts = letter(&api, ASHA, &on);
    in_order(
        &texts,
        &["Balance confirmation", "Asha Stores", "Rs 14,000.00 Dr"],
    );
    let all = texts.join(" ");
    assert!(all.contains("payable by you to us"), "{all}");
}

#[test]
fn every_party_without_a_letter_is_listed_with_its_reason() {
    let (_dir, out, api) = setup();
    let all = [ASHA, NIL, BHARAT, PLAIN, CASH, LedgerId(99), ASHA];
    let reminders = run(&api, &all, &PartyDocRequest::Reminder(JUNE_30), &out);
    // Asha Stores is named twice and gets one letter.
    assert_eq!(reminders.written.len(), 1);
    assert_eq!(
        reasons(&reminders),
        [
            (NIL, PartyDocSkip::NothingOverdue),
            (BHARAT, PartyDocSkip::Supplier),
            (PLAIN, PartyDocSkip::NotBillWise),
            (CASH, PartyDocSkip::NotAParty),
            (LedgerId(99), PartyDocSkip::NotAParty),
        ]
    );
    let statements = run(&api, &[NIL], &june(), &out);
    assert_eq!(reasons(&statements), [(NIL, PartyDocSkip::NoEntries)]);
    let on = PartyDocRequest::Confirmation(JUNE_30);
    let confirmations = run(&api, &[NIL], &on, &out);
    assert_eq!(reasons(&confirmations), [(NIL, PartyDocSkip::NilBalance)]);
    // Before 10 May nothing is due, though 10,000.00 is owed.
    let early = PartyDocRequest::Reminder(date!(2026 - 05 - 09));
    let early = run(&api, &[ASHA], &early, &out);
    assert_eq!(reasons(&early), [(ASHA, PartyDocSkip::NothingOverdue)]);
}

#[test]
fn a_customer_that_owes_nothing_on_the_whole_gets_no_reminder() {
    // 12,200.00 more received on account on 30 Jun: the bills stay overdue, the net is nil.
    let (_dir, out, mut api) = setup();
    let paid = bill(BillRefKind::OnAccount, "", None, cr(12_200));
    post(&mut api, 6, JUNE_30, paid, CASH);
    let done = run(&api, &[ASHA], &PartyDocRequest::Reminder(JUNE_30), &out);
    assert_eq!(done.written, []);
    assert_eq!(reasons(&done), [(ASHA, PartyDocSkip::OwesNothing)]);
}

#[test]
fn a_second_run_replaces_no_file() {
    let (_dir, out, api) = setup();
    let first = run(&api, &[ASHA], &june(), &out);
    let second = run(&api, &[ASHA], &june(), &out);
    let base = "Statement of account - Asha Stores - 2026-06-01 to 2026-06-30";
    assert_eq!(first.written[0].path, out.join(format!("{base}.pdf")));
    assert_eq!(second.written[0].path, out.join(format!("{base} (2).pdf")));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
}

#[test]
fn a_cancelled_run_keeps_what_is_written_and_says_how_many_are_left() {
    // Cancelled while the first of three parties is made (`progress` is told 0 before it and the
    // token is read before each party): cancelling at 1 done leaves the second and the third, 2.
    let (_dir, out, api) = setup();
    let cancel = CancelToken::new();
    let mut progress = |done: usize, _total: usize| {
        if done == 1 {
            cancel.cancel();
        }
    };
    let parties = [ASHA, NIL, BHARAT];
    let answer = api.write_party_docs(&parties, &june(), &out, &cancel, &mut progress);
    let Ok(Outcome::Value(done)) = answer else {
        panic!("expected a run, got {answer:?}");
    };
    assert_eq!(done.written.len(), 1);
    assert_eq!(done.stopped, Some(PartyDocsStop::Cancelled { left: 2 }));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn a_missing_folder_or_no_party_is_refused() {
    let (_dir, out, api) = setup();
    let cancel = CancelToken::new();
    for (parties, folder) in [(&[ASHA][..], out.join("none")), (&[][..], out)] {
        let answer = api.write_party_docs(parties, &june(), &folder, &cancel, &mut |_, _| {});
        assert!(matches!(answer, Ok(Outcome::Unsupported(_))), "{answer:?}");
    }
}

#[test]
fn the_wording_is_the_companys_own_until_it_is_cleared() {
    let (_dir, _out, mut api) = setup();
    let kind = PartyDocKind::Reminder;
    let own = PartyDocWording {
        before: "Hello {party}, {overdue} is due".to_owned(),
        after: String::new(),
    };
    let stored = api.set_party_doc_wording(kind, Some(&own)).unwrap();
    assert_eq!(stored, Outcome::Value(()));
    assert_eq!(api.party_doc_wording(kind).unwrap(), own);
    let words = letter(&api, ASHA, &PartyDocRequest::Reminder(JUNE_30)).join(" ");
    assert!(
        words.contains("Hello Asha Stores, Rs 11,500.00 Dr is due"),
        "{words}"
    );
    // A statement has no overdue figure, so its wording cannot name one.
    let refused = api.set_party_doc_wording(PartyDocKind::Statement, Some(&own));
    assert!(
        matches!(refused, Ok(Outcome::Unsupported(_))),
        "{refused:?}"
    );
    api.set_party_doc_wording(kind, None).unwrap();
    assert_eq!(
        api.party_doc_wording(kind).unwrap(),
        PartyDocWording::standard(kind)
    );
}

#[test]
fn the_parties_are_the_customers_and_suppliers_by_name() {
    let (_dir, _out, api) = setup();
    let Outcome::Value(parties) = api.party_doc_parties().unwrap() else {
        panic!("expected the parties");
    };
    let parties: Vec<(LedgerId, PartySide)> = parties.iter().map(|p| (p.ledger, p.side)).collect();
    assert_eq!(
        parties,
        [
            (ASHA, PartySide::Customer),
            (BHARAT, PartySide::Supplier),
            (NIL, PartySide::Customer),
            (PLAIN, PartySide::Customer),
        ]
    );
}
