//! Round s111: a godown says which GSTIN of the company its stock is under, so a stock journal
//! between two godowns is told apart: within one GSTIN nothing is supplied, between two it is a
//! supply that needs a tax invoice.
//!
//! Provenance: `derived`, by hand, beside each case. CGST Act s.25(4) and (5) (distinct persons),
//! s.143 (job work) and Schedule I para 2 (a supply between distinct persons without
//! consideration), <https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25.
//! All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Date, GodownId, Gstin, Outcome, Period, StateCode, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Godown, GodownPlace, JournalSide, Voucher, VoucherMode, VoucherStatus,
};
use s23_fixture::{
    COMPANY, KA_BUYER, MAIN, PURCHASE, SALES, SUPPLIER, gstin_of, invoice, items, ok,
};
use time::macros::date;

/// The company's Maharashtra GSTIN, first 14 characters.
const MAHARASHTRA: &str = "27ABCDE1234F1Z";
const PUNE: GodownId = GodownId(2);

fn ka() -> Gstin {
    gstin_of(COMPANY)
}

fn mh() -> Gstin {
    gstin_of(MAHARASHTRA)
}

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn under(gstin: Gstin) -> GodownPlace {
    GodownPlace::Registration(gstin)
}

fn godown(id: GodownId, place: Option<GodownPlace>) -> Godown {
    let name = if id == MAIN {
        "Main Location"
    } else {
        "Pune Store"
    };
    Godown {
        id,
        name: name.to_owned(),
        parent: None,
        tally: None,
        gst_place: place,
    }
}

fn set(api: &mut Api, id: GodownId, place: Option<GodownPlace>) {
    ok(api.execute(Command::AlterGodown(godown(id, place))));
}

fn refusal<T: Debug>(out: Result<Outcome<T>, ApiError>) -> String {
    match out {
        Ok(Outcome::Unsupported(u)) => u.reason,
        Err(e) => e.to_string(),
        Ok(Outcome::Value(v)) => panic!("expected a refusal, got {v:?}"),
    }
}

/// The company with one GSTIN, in Karnataka: a Pune store, and 10 Widgets bought into Main
/// Location on 1 September.
fn one() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    ok(api.execute(Command::CreateGodown(godown(PUNE, None))));
    s23_fixture::classify_purchases(&mut api);
    let mut bought = Voucher {
        date: date!(2026 - 09 - 01),
        inventory_lines: items(10, 100_000, PURCHASE).into(),
        ..invoice(
            BaseVoucherKind::Purchase,
            VoucherMode::ItemInvoice,
            SUPPLIER,
            Some(29),
            Vec::new(),
        )
    };
    bought.number = Some("P-1".into());
    let built = ok(api.invoice_gst(&bought));
    bought.ledger_lines = built.ledger_lines.into();
    bought.gst = Some(Box::new(built.stored));
    ok(api.execute(Command::PostVoucher(bought)));
    (dir, api)
}

/// [`one`] with a Maharashtra GSTIN from 1 April, the purchase recorded as Karnataka's.
fn two() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = one();
    add_maharashtra(&mut api, date!(2026 - 04 - 01));
    (dir, api)
}

fn add_maharashtra(api: &mut Api, from: Date) {
    ok(api.add_gst_registration(&mh(), from, false));
    let (from, to) = (date!(2026 - 04 - 01), date!(2026 - 12 - 31));
    assert_eq!(ok(api.record_registration_between(&ka(), from, to)), 1);
}

/// One Widget worth 100.00 out of each godown of `out` and into each of `into` on 10 October.
fn journal(out: &[GodownId], into: &[GodownId]) -> Voucher {
    let side = |side: JournalSide, godown: GodownId| {
        let mut line = items(1, 10_000, SALES).remove(0);
        line.ledger = None;
        line.refs.side = Some(side);
        line.godowns[0].godown = godown;
        line
    };
    let mut lines: Vec<_> = out.iter().map(|g| side(JournalSide::Source, *g)).collect();
    lines.extend(into.iter().map(|g| side(JournalSide::Destination, *g)));
    Voucher {
        id: VoucherId(2),
        party: None,
        date: date!(2026 - 10 - 10),
        inventory_lines: lines.into(),
        ..invoice(
            BaseVoucherKind::StockJournal,
            VoucherMode::AsVoucher,
            KA_BUYER,
            None,
            Vec::new(),
        )
    }
}

fn said(api: &Api) -> Option<String> {
    ok(api.unchecked_stock_journals(october()))
}

// derived: Main Location and the Pune store are both under the Karnataka GSTIN: one registration is
// one person (s.25(4)), so nothing is supplied and the return has nothing to say. Until both say
// so, the one that does not is named.
#[test]
fn a_transfer_within_one_gstin_is_not_named() {
    let (_dir, mut api) = two();
    set(&mut api, MAIN, Some(under(ka())));
    ok(api.execute(Command::PostVoucher(journal(&[MAIN], &[PUNE]))));
    let named = said(&api).unwrap();
    assert!(named.contains("not checked"), "{named}");
    assert!(
        named.contains("Pune Store does not say which GSTIN it is under"),
        "{named}"
    );
    assert!(!named.contains("Main Location does not say"), "{named}");
    set(&mut api, PUNE, Some(under(ka())));
    assert_eq!(said(&api), None);
}

// derived: goods go from the Karnataka GSTIN's place to the Maharashtra GSTIN's: a supply between
// distinct persons (s.25(4), Schedule I para 2). A stock journal is no tax invoice, so it is not
// saved; an optional one moves nothing and is.
#[test]
fn a_transfer_between_two_gstins_is_refused_by_name() {
    let (_dir, mut api) = two();
    set(&mut api, MAIN, Some(under(ka())));
    set(&mut api, PUNE, Some(under(mh())));
    let reason = refusal(api.execute(Command::PostVoucher(journal(&[MAIN], &[PUNE]))));
    for part in [
        "Main Location",
        ka().as_str(),
        "Pune Store",
        mh().as_str(),
        "enter a tax invoice",
    ] {
        assert!(reason.contains(part), "{part}: {reason}");
    }
    assert_eq!(ok(api.books()).vouchers.len(), 1);
    let optional = Voucher {
        status: VoucherStatus::Optional,
        ..journal(&[MAIN], &[PUNE])
    };
    ok(api.execute(Command::PostVoucher(optional)));
    assert_eq!(said(&api), None);
}

// derived: the journal of 10 October was saved before the godowns said whose they are. Karnataka
// is the supplier, so its October returns lack a supply and are held back; Maharashtra has no
// invoice to take credit on, so its returns are as they were, and so is Karnataka's November. Both
// Octobers name the journal. Once it is cancelled nothing is held back.
#[test]
fn a_saved_transfer_holds_back_the_return_of_the_gstin_it_left() {
    let (_dir, mut api) = two();
    let posted = ok(api.execute(Command::PostVoucher(journal(&[MAIN], &[PUNE]))));
    let id = posted.posted.unwrap().id;
    ok(api.gstr1(&ka(), october()));
    set(&mut api, MAIN, Some(under(ka())));
    set(&mut api, PUNE, Some(under(mh())));
    for reason in [
        refusal(api.gstr1(&ka(), october())),
        refusal(api.gstr3b(&ka(), october())),
    ] {
        assert!(reason.contains("of 2026-10-10"), "{reason}");
        assert!(reason.contains("Pune Store"), "{reason}");
        assert!(reason.contains("enter a tax invoice"), "{reason}");
    }
    ok(api.gstr1(&mh(), october()));
    ok(api.gstr3b(&mh(), october()));
    ok(api.gstr1(&ka(), november()));
    let named = said(&api).unwrap();
    assert!(named.contains("are not in this return"), "{named}");
    assert!(named.contains("2026-10-10"), "{named}");
    assert!(!named.contains("not checked"), "{named}");
    ok(api.execute(Command::CancelVoucher(id)));
    assert_eq!(said(&api), None);
    ok(api.gstr1(&ka(), october()));
}

// derived: goods used up and made in one godown go nowhere, whoever holds it. Goods that only go
// out may have come into another place by a second journal, so that one stays named.
#[test]
fn a_journal_in_one_godown_moves_nothing_and_a_one_sided_one_is_named() {
    let (_dir, mut api) = two();
    ok(api.execute(Command::PostVoucher(journal(&[MAIN], &[MAIN]))));
    assert_eq!(said(&api), None);
    let mut lost = journal(&[MAIN], &[]);
    lost.id = VoucherId(3);
    ok(api.execute(Command::PostVoucher(lost)));
    let named = said(&api).unwrap();
    assert!(named.contains("one way only"), "{named}");
}

// derived: s.143(1) lets goods go to a job worker without tax, and s.143(3) makes them a supply
// when they are not back within a year, which the journal does not show: named, not refused.
#[test]
fn a_transfer_to_a_third_party_is_named_as_not_checked() {
    let (_dir, mut api) = two();
    set(&mut api, MAIN, Some(under(ka())));
    set(&mut api, PUNE, Some(GodownPlace::ThirdParty));
    ok(api.execute(Command::PostVoucher(journal(&[MAIN], &[PUNE]))));
    let named = said(&api).unwrap();
    assert!(named.contains("not checked"), "{named}");
    assert!(named.contains("s.143"), "{named}");
    ok(api.gstr1(&ka(), october()));
}

// derived: s.25(5): a company registered in Karnataka with a place in Maharashtra has two
// establishments of distinct persons, though it has one GSTIN. While the store says nothing, the
// company is taken as one person, as before.
#[test]
fn a_place_in_a_state_without_a_gstin_is_another_person() {
    let (_dir, mut api) = one();
    ok(api.execute(Command::PostVoucher(journal(&[MAIN], &[PUNE]))));
    assert_eq!(said(&api), None);
    let maharashtra = StateCode::new(27).unwrap();
    set(&mut api, PUNE, Some(GodownPlace::Unregistered(maharashtra)));
    let reason = refusal(api.gstr1(&ka(), october()));
    assert!(reason.contains("no GSTIN in Maharashtra"), "{reason}");
    let mut second = journal(&[MAIN], &[PUNE]);
    second.id = VoucherId(3);
    let reason = refusal(api.execute(Command::PostVoucher(second)));
    assert!(reason.contains("Pune Store (Maharashtra"), "{reason}");
    // A GSTIN there makes the answer out of date: the store has to say which it is under.
    add_maharashtra(&mut api, date!(2026 - 04 - 01));
    let named = said(&api).unwrap();
    assert!(named.contains("not checked"), "{named}");
    assert!(named.contains("recorded as in Maharashtra"), "{named}");
}

// derived: Maharashtra's GSTIN takes effect on 1 November, so on 10 October the store was not yet
// under it: whose it was then is not told.
#[test]
fn a_transfer_before_the_gstin_took_effect_is_not_checked() {
    let (_dir, mut api) = one();
    add_maharashtra(&mut api, date!(2026 - 11 - 01));
    set(&mut api, MAIN, Some(under(ka())));
    set(&mut api, PUNE, Some(under(mh())));
    ok(api.execute(Command::PostVoucher(journal(&[MAIN], &[PUNE]))));
    let named = said(&api).unwrap();
    assert!(named.contains("took effect only on 2026-11-01"), "{named}");
}

// derived: a godown is under a GSTIN the company holds, and a State is recorded only where it holds
// none (s.25(4) tells persons apart by registration). A GSTIN a godown is under is not removed.
#[test]
fn the_godown_and_the_companys_gstins_agree() {
    let (_dir, mut api) = two();
    let place = |api: &mut Api, place| api.execute(Command::AlterGodown(godown(PUNE, place)));
    let reason = refusal(place(&mut api, Some(under(gstin_of("33ABCDE1234F1Z")))));
    assert!(
        reason.contains("not a registration of the company"),
        "{reason}"
    );
    let karnataka = StateCode::new(29).unwrap();
    let reason = refusal(place(&mut api, Some(GodownPlace::Unregistered(karnataka))));
    assert!(reason.contains(ka().as_str()), "{reason}");
    set(&mut api, PUNE, Some(under(mh())));
    let reason = refusal(api.remove_gst_registration(&mh()));
    assert!(reason.contains("Pune Store"), "{reason}");
    set(&mut api, PUNE, None);
    ok(api.remove_gst_registration(&mh()));
}
