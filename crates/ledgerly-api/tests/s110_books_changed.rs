//! S110: a voucher whose TDS was worked out on books another program has changed since is not saved
//! as it stands.
//!
//! Provenance: `derived`, by hand from the Income-tax Act 1961: s.194C(1) deducts "at the time of
//! credit of such sum ... or at the time of payment thereof ..., whichever is earlier" and
//! s.194C(5) leaves out one sum of Rs 30,000 or less (`wm.incometaxindia.gov.in/w/section-194c`);
//! s.206AA(1) puts the rate at twenty per cent for a payee who gives no PAN. Figures are in rupees.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::TdsNature;
use ledgerly_api::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds};
use ledgerly_api::{Api, ApiError, Books, BooksChange, Command};
use ledgerly_core::{Outcome, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, GstRegistration, Voucher,
};
use s25_tds_fixture::*;
use time::macros::date;

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap()
}

/// Two programs on one company file with TDS on. The consultant, who gave no PAN, is not a
/// deductee yet; the role they are to get is given too.
fn two_programs() -> (tempfile::TempDir, Api, Api, TdsLedgerRole) {
    let (dir, mut app) = tds_file();
    let mut master = books(&app)
        .masters
        .ledgers
        .get(&CONSULTANT_NO_PAN)
        .unwrap()
        .clone();
    master.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let done = app.execute(Command::AlterLedger(master));
    assert!(matches!(done, Ok(Outcome::Value(_))), "{done:?}");
    let role = app
        .tds_ledger_roles()
        .unwrap()
        .get(&CONSULTANT_NO_PAN)
        .unwrap()
        .clone();
    assert_eq!(
        app.set_tds_ledger_role(CONSULTANT_NO_PAN, None).unwrap(),
        Outcome::Value(())
    );
    let other = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    (dir, app, other, role)
}

/// A payment of 40,000 to the consultant from the bank, on an Advance reference, with the answers
/// the engine asks for a deductee when `answered`.
fn advance(answered: bool) -> Voucher {
    let mut party = line(CONSULTANT_NO_PAN, SignedAmount::dr(rs(40_000)));
    party.bills = vec![BillAllocation {
        kind: BillRefKind::Advance,
        name: "ADV-1".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(rs(40_000)),
    }]
    .into();
    let mut v = voucher(
        0,
        BaseVoucherKind::Payment,
        date!(2025 - 08 - 01),
        vec![party, line(BANK, SignedAmount::cr(rs(40_000)))],
    );
    v.id = VoucherId(0);
    v.number = None;
    if answered {
        let details = AdvanceTds {
            nature: TdsNature::Contractor,
            includes_gst: false,
        };
        v.rare
            .extra
            .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    }
    v
}

fn worked(api: &Api, v: Voucher) -> Voucher {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn posted(result: Result<Outcome<ledgerly_api::CommandResult>, ApiError>) -> Voucher {
    match result.unwrap() {
        Outcome::Value(result) => result.posted.unwrap(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// derived: 40,000 is above the 30,000 of one sum, so tax is deducted; with no PAN at 20%:
/// 40,000 x 20 / 100 = 8,000. The bank pays 40,000 - 8,000 = 32,000.
fn assert_8000(v: &Voucher) {
    assert_eq!(
        amount_on(v, TDS_CONTRACT),
        Some(SignedAmount::cr(rs(8_000)))
    );
    assert_eq!(amount_on(v, BANK), Some(SignedAmount::cr(rs(32_000))));
    assert_eq!(
        amount_on(v, CONSULTANT_NO_PAN),
        Some(SignedAmount::dr(rs(40_000)))
    );
}

#[test]
fn a_payment_worked_before_its_party_became_a_deductee_is_not_saved_without_tds() {
    let (_dir, mut app, mut other, role) = two_programs();
    // Worked out while the consultant is no deductee: no TDS.
    let stale = worked(&app, advance(false));
    assert_eq!(amount_on(&stale, TDS_CONTRACT), None);
    other
        .set_tds_ledger_role(CONSULTANT_NO_PAN, Some(&role))
        .unwrap();

    let refused = app.execute(Command::PostVoucher(stale));
    assert!(
        matches!(
            refused,
            Err(ApiError::BooksChanged(BooksChange::TaxAtSource))
        ),
        "{refused:?}"
    );
    assert!(books(&app).vouchers.is_empty(), "nothing was saved");

    // The refusal read the newest books: the same payment now carries its tax.
    let v = worked(&app, advance(true));
    assert_8000(&posted(app.execute(Command::PostVoucher(v))));
}

#[test]
fn a_change_that_does_not_touch_the_payment_does_not_stop_it() {
    let (_dir, mut app, mut other, role) = two_programs();
    app.set_tds_ledger_role(CONSULTANT_NO_PAN, Some(&role))
        .unwrap();
    assert!(other.catch_up().unwrap());
    let v = worked(&app, advance(true));
    // Another deductee's bill (its own year's sums), another ledger's details, and a new ledger.
    let bill = applied(
        &other,
        journal(1, date!(2025 - 07 - 01), CONTRACT, BUILDER, 50_000),
    );
    post(&mut other, bill);
    let mut builder = books(&other).masters.ledgers.get(&BUILDER).unwrap().clone();
    builder.aliases = vec!["SB".to_owned()];
    for cmd in [
        Command::AlterLedger(builder),
        Command::CreateLedger(ledger(
            ledgerly_core::LedgerId(0),
            "Tea and Snacks",
            ledgerly_model::ReservedGroup::IndirectExpenses,
        )),
    ] {
        let done = other.execute(cmd);
        assert!(matches!(done, Ok(Outcome::Value(_))), "{done:?}");
    }

    let saved = posted(app.execute(Command::PostVoucher(v)));
    assert_8000(&saved);
    // Both programs' vouchers are in the books.
    assert_eq!(books(&app).vouchers.len(), 2);
    // The other program reads only what is new, and then holds the same books.
    assert!(other.catch_up().unwrap());
    assert!(!other.catch_up().unwrap(), "nothing more");
    assert_eq!(books(&other), books(&app));
}

#[test]
fn a_return_answer_or_the_keys_chosen_elsewhere_do_not_stop_it() {
    // derived: the payment is 40,000 to a deductee: 8,000 at 20%. Whether the company pays tax as
    // an e-commerce operator and which keys the screens use are in none of its figures.
    let (_dir, mut app, mut other, role) = two_programs();
    app.set_tds_ledger_role(CONSULTANT_NO_PAN, Some(&role))
        .unwrap();
    let gstin = ledgerly_core::Gstin::parse("27AABCF1234E1Z6").unwrap();
    let mut company = books(&app).company;
    company.registrations = vec![GstRegistration {
        gstin: gstin.clone(),
        state: company.state,
        effective_from: company.books_begin,
        composition: false,
        type_changes: Vec::new(),
        address: None,
    }];
    let done = app.alter_company(&company);
    assert!(matches!(done, Ok(Outcome::Value(()))), "{done:?}");
    let v = worked(&app, advance(true));
    assert!(other.catch_up().unwrap());
    assert_eq!(
        other.set_pays_as_operator(&gstin, Some(false)).unwrap(),
        Outcome::Value(())
    );
    company.keyboard_preset = Some("classic".to_owned());
    let done = other.alter_company(&company);
    assert!(matches!(done, Ok(Outcome::Value(()))), "{done:?}");
    assert_8000(&posted(app.execute(Command::PostVoucher(v))));
}

#[test]
fn an_earlier_sum_to_the_same_party_saved_elsewhere_stops_it() {
    // derived: s.194C(5) proviso: tax is deducted once the year's sums pass 1,00,000. A bill of
    // 25,000 alone carries none (25,000 <= 30,000). After the other program saves bills of
    // 28,000 on 1, 2 and 3 July the year's sums are 28,000 x 3 + 25,000 = 1,09,000, so the tax on
    // this bill comes out differently.
    let (_dir, mut app) = tds_file();
    let path = app.company_file().to_owned();
    let mut other = Api::open(&path).unwrap();
    let bill = journal(9, date!(2025 - 08 - 01), CONTRACT, BUILDER, 25_000);
    let stale = worked(&app, bill);
    assert_eq!(amount_on(&stale, TDS_CONTRACT), None);
    for (id, on) in [
        (1, date!(2025 - 07 - 01)),
        (2, date!(2025 - 07 - 02)),
        (3, date!(2025 - 07 - 03)),
    ] {
        let earlier = applied(&other, journal(id, on, CONTRACT, BUILDER, 28_000));
        post(&mut other, earlier);
    }
    let refused = app.execute(Command::PostVoucher(stale));
    assert!(
        matches!(
            refused,
            Err(ApiError::BooksChanged(BooksChange::TaxAtSource))
        ),
        "{refused:?}"
    );
    assert_eq!(books(&app).vouchers.len(), 3);
}

#[test]
fn an_alteration_never_undoes_one_made_elsewhere() {
    let (_dir, mut app) = tds_file();
    post(
        &mut app,
        voucher(
            1,
            BaseVoucherKind::Journal,
            date!(2025 - 08 - 01),
            vec![
                line(SCRAP_SALES, SignedAmount::dr(rs(100))),
                line(BANK, SignedAmount::cr(rs(100))),
            ],
        ),
    );
    let mut other = Api::open(app.company_file()).unwrap();
    let stored = books(&app).vouchers.get(&VoucherId(1)).unwrap().clone();
    let mut theirs = stored.clone();
    theirs.narration = "theirs".into();
    let done = other.execute(Command::AlterVoucher(theirs.clone()));
    assert!(matches!(done, Ok(Outcome::Value(_))), "{done:?}");
    let mut ours = stored;
    ours.narration = "ours".into();
    let refused = app.execute(Command::AlterVoucher(ours));
    assert!(
        matches!(
            refused,
            Err(ApiError::BooksChanged(BooksChange::ThisVoucher))
        ),
        "{refused:?}"
    );
    assert_eq!(
        books(&app).vouchers.get(&VoucherId(1)).unwrap().narration,
        theirs.narration
    );
}
