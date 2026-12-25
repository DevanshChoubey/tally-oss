//! Round s111: a party ledger saved with its credit terms and its MSME details, in one commit.
//!
//! Provenance: `derived`. What is checked is what was typed here: kept whole, or not at all. The
//! limit's arithmetic stands next to its figures; what counts against a limit is worked in
//! `ledgerly-engine/tests/s110_credit_limit.rs` and `s111_post_dated_receipts.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    Api, ApiError, Command, CreditPolicy, PartyTerms, ReportKind, default_report_params,
};
use ledgerly_core::{Clock, Decimal, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{
    BankRate, BankRates, BaseVoucherKind, EnterpriseClass, Ledger, LedgerLine, LineRare,
    MasterSnapshot, MsmeFact, MsmeHistory, ReservedGroup, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{PURCHASE, SALES, SUPPLIER, company_file, invoice, ok, plain, vtype};
use time::macros::{date, datetime};

const BANK: LedgerId = LedgerId(40);

fn msme(days: u32) -> MsmeHistory {
    MsmeHistory::new(vec![MsmeFact {
        from: date!(2026 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: Some(days),
    }])
    .unwrap()
}

fn terms(rupees: i64) -> PartyTerms {
    PartyTerms {
        limit: Some(Paise::new(rupees * 100)),
        check_overdue: false,
        count_post_dated: true,
        msme: msme(30),
    }
}

fn stored(api: &Api, id: LedgerId) -> Ledger {
    ok(api.books()).masters.ledgers.get(&id).unwrap().clone()
}

/// A ledger like the supplier's, with a name of its own.
fn like(api: &Api, name: &str) -> Ledger {
    Ledger {
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        party: None,
        ..stored(api, SUPPLIER)
    }
}

fn named(api: &Api, name: &str) -> Option<LedgerId> {
    let books = ok(api.books());
    let found = books.masters.ledgers.values().find(|l| l.name == name);
    found.map(|l| l.id)
}

#[test]
fn a_new_party_is_saved_with_its_terms_and_an_altered_one_with_both_changes() {
    let (_dir, mut api) = company_file();
    let new = Command::CreateLedger(like(&api, "Asha Papers"));
    ok(api.save_party_ledger(None, &new, &terms(50_000)));
    let id = named(&api, "Asha Papers").unwrap();
    assert_eq!(ok(api.party_terms(id)), terms(50_000));
    assert_eq!(api.msme_suppliers().unwrap().get(&id), Some(&msme(30)));

    let before = stored(&api, id);
    let renamed = Ledger {
        name: "Asha Paper Mart".to_owned(),
        ..before.clone()
    };
    let opened = (MasterSnapshot::Ledger(before), terms(50_000));
    let to = PartyTerms {
        limit: None,
        count_post_dated: false,
        msme: msme(45),
        ..terms(50_000)
    };
    ok(api.save_party_ledger(Some(&opened), &Command::AlterLedger(renamed), &to));
    assert_eq!(stored(&api, id).name, "Asha Paper Mart");
    assert_eq!(ok(api.party_terms(id)), to);
}

#[test]
fn a_part_that_is_refused_leaves_the_ledger_unsaved_too() {
    let (_dir, mut api) = company_file();
    // Overdue bills cannot be checked where no bills are kept.
    let no_bills = like(&api, "Asha Papers");
    assert_eq!(no_bills.bill_wise, None);
    let check = PartyTerms {
        check_overdue: true,
        ..terms(50_000)
    };
    let refused = api.save_party_ledger(None, &Command::CreateLedger(no_bills), &check);
    assert!(matches!(refused, Err(ApiError::Engine(_))), "{refused:?}");
    // MSME details, and limits, are a party's.
    let sales = Ledger {
        name: "Asha Papers".to_owned(),
        id: LedgerId(0),
        aliases: Vec::new(),
        ..stored(&api, SALES)
    };
    let only_msme = PartyTerms {
        msme: msme(30),
        ..PartyTerms::default()
    };
    let refused = api.save_party_ledger(None, &Command::CreateLedger(sales), &only_msme);
    assert!(
        matches!(refused, Ok(Outcome::Unsupported(_))),
        "{refused:?}"
    );
    assert_eq!(named(&api, "Asha Papers"), None);
}

#[test]
fn terms_changed_since_the_form_opened_are_not_put_back() {
    let (_dir, mut api) = company_file();
    let before = stored(&api, SUPPLIER);
    let opened = (
        MasterSnapshot::Ledger(before.clone()),
        ok(api.party_terms(SUPPLIER)),
    );
    // Another user records the MSME details meanwhile.
    ok(api.set_msme_supplier(SUPPLIER, &msme(45)));
    let renamed = Ledger {
        name: "Renamed".to_owned(),
        ..before.clone()
    };
    let saved = api.save_party_ledger(Some(&opened), &Command::AlterLedger(renamed), &terms(1));
    assert!(matches!(saved, Err(ApiError::BooksChanged(_))), "{saved:?}");
    assert_eq!(stored(&api, SUPPLIER), before);
    let now = ok(api.party_terms(SUPPLIER));
    assert_eq!((now.limit, now.msme), (None, msme(45)));
}

/// A journal or receipt that debits `to` and credits `by` with `rupees`.
fn moves(kind: BaseVoucherKind, to: LedgerId, by: LedgerId, rupees: i64) -> Voucher {
    let amount = Paise::new(rupees * 100);
    let line = |ledger, amount| LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: LineRare::new(),
    };
    let lines = vec![
        line(to, SignedAmount::dr(amount)),
        line(by, SignedAmount::cr(amount)),
    ];
    let mut v = invoice(kind, VoucherMode::AsVoucher, SUPPLIER, None, lines);
    v.type_id = vtype(kind);
    v.party = None;
    v.id = VoucherId(0);
    v.number = None;
    v
}

#[test]
fn a_post_dated_receipt_makes_room_only_with_the_choice_on() {
    let (_dir, mut api) = company_file();
    ok(api.execute(Command::CreateLedger(plain(
        BANK,
        "Bank",
        ReservedGroup::BankAccounts,
    ))));
    let party = like(&api, "Asha Papers");
    let off = PartyTerms {
        limit: Some(Paise::new(100_000)),
        ..PartyTerms::default()
    };
    ok(api.save_party_ledger(None, &Command::CreateLedger(party), &off));
    api.set_credit_policy(CreditPolicy::Refuse).unwrap();
    let id = named(&api, "Asha Papers").unwrap();
    // Owes 900 against 1,000; a cheque of 500 is dated long after the day the test runs on.
    ok(api.execute(Command::PostVoucher(moves(
        BaseVoucherKind::Journal,
        id,
        PURCHASE,
        900,
    ))));
    let mut cheque = moves(BaseVoucherKind::Receipt, BANK, id, 500);
    cheque.status = VoucherStatus::PostDated;
    cheque.date = date!(2027 - 03 - 31);
    ok(api.execute(Command::PostVoucher(cheque)));
    // 900 + 400 = 1,300 is past 1,000.
    let more = || Command::PostVoucher(moves(BaseVoucherKind::Journal, id, PURCHASE, 400));
    assert!(matches!(api.execute(more()), Err(ApiError::CreditLimit(_))));

    let opened = (MasterSnapshot::Ledger(stored(&api, id)), off.clone());
    let on = PartyTerms {
        count_post_dated: true,
        ..off
    };
    let same = Command::AlterLedger(stored(&api, id));
    ok(api.save_party_ledger(Some(&opened), &same, &on));
    assert_eq!(ok(api.party_terms(id)), on);
    // 900 - 500 + 400 = 800 is within it; 800 + 300 = 1,100 is over by 100, and says why.
    ok(api.execute(more()));
    let last = Command::PostVoucher(moves(BaseVoucherKind::Journal, id, PURCHASE, 300));
    let why = api.execute(last).unwrap_err().to_string();
    assert!(
        why.contains("over its credit limit by") && why.contains("100.00"),
        "{why}"
    );
    assert!(
        why.contains("post-dated receipts of") && why.contains("500.00"),
        "{why}"
    );
}

#[test]
fn the_bank_rates_are_kept_and_the_interest_report_reads_them() {
    let (_dir, mut api) = company_file();
    assert_eq!(api.msme_bank_rates().unwrap(), BankRates::default());
    let rates = BankRates::new(vec![BankRate {
        from: date!(2026 - 04 - 01),
        percent: Decimal::new(55, 1),
    }])
    .unwrap();
    api.set_clock(Clock::Fixed(datetime!(2026 - 12 - 25 0:00 UTC)));
    api.set_msme_bank_rates(&rates).unwrap();
    assert_eq!(api.msme_bank_rates().unwrap(), rates);
    for kind in [
        ledgerly_api::AnalysisKind::MsmeInterest,
        ledgerly_api::AnalysisKind::MsmePaidLater,
    ] {
        let p = default_report_params(ReportKind::Analysis(kind), &ok(api.books())).unwrap();
        let report = ok(api.report(&p));
        assert!(report.rows.is_empty(), "nothing is owed: {report:?}");
    }
    // A percentage has a range, and a day has one rate.
    let bad = |percent| {
        BankRates::new(vec![BankRate {
            from: date!(2026 - 04 - 01),
            percent,
        }])
    };
    assert!(bad(Decimal::ZERO).is_err());
    assert!(bad(Decimal::ONE_HUNDRED).is_err());
    assert!(bad(Decimal::new(5_123_456, 6)).is_err());
}
