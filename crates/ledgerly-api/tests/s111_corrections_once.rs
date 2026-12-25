//! Round s111: the tax of a document corrected or entered after its GSTR-1 was filed is in one
//! GSTR-3B, never in two.
//!
//! Provenance: `derived`, by hand, beside each case. CGST Act s.37(3): whoever finds an error or
//! omission in the details furnished pays "the tax and interest, if any, in case there is a short
//! payment of tax on account of such error or omission, in the return to be furnished for such tax
//! period" (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25). What the
//! GSTR-3B of the document's own month held already is no short payment. Tax is 18 per cent: IGST
//! 18 between States, CGST 9 and SGST 9 within Karnataka.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command, Gstr3bWorking};
use ledgerly_core::{Clock, Date, LedgerId, Outcome, Paise, Period, VoucherId};
use ledgerly_model::{BaseVoucherKind, Voucher};
use s23_fixture::{COMPANY, KA_BUYER, MH_BUYER, gstin_of, note_of, ok};
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn december() -> Period {
    Period::new(date!(2026 - 12 - 01), date!(2026 - 12 - 31)).unwrap()
}

fn on(api: &mut Api, at: OffsetDateTime) {
    api.set_clock(Clock::Fixed(at));
}

fn taxed(api: &Api, id: u64, buyer: LedgerId, day: Date, amount: i64) -> Voucher {
    let place = if buyer == MH_BUYER { 27 } else { 29 };
    let mut v = note_of(BaseVoucherKind::Sales, buyer, Some(place), 1, amount);
    v.id = VoucherId(id);
    v.date = day;
    v.number = Some(format!("S/{id}").into());
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v
}

fn post(api: &mut Api, id: u64, buyer: LedgerId, day: Date, amount: i64) {
    let v = taxed(api, id, buyer, day, amount);
    ok(api.execute(Command::PostVoucher(v)));
}

fn alter(api: &mut Api, id: u64, buyer: LedgerId, day: Date, amount: i64) {
    let v = taxed(api, id, buyer, day, amount);
    ok(api.execute(Command::AlterVoucher(v)));
}

/// S/1 of October (10,000.00 to Maharashtra) and S/2 of November (5,000.00 within Karnataka);
/// October's GSTR-1 is recorded on 10 November.
fn october_filed() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = s23_fixture::company_file();
    on(&mut api, datetime!(2026-11-10 10:00 UTC));
    post(&mut api, 1, MH_BUYER, date!(2026 - 10 - 05), 1_000_000);
    post(&mut api, 2, KA_BUYER, date!(2026 - 11 - 05), 500_000);
    let _ = ok(api.record_gstr1_filed(&gstin_of(COMPANY), october(), date!(2026 - 11 - 10), None));
    (dir, api)
}

fn mark_october(api: &mut Api) {
    on(api, datetime!(2026-11-20 10:00 UTC));
    ok(api.mark_gstr3b_filed(&gstin_of(COMPANY), october(), date!(2026 - 11 - 20)));
}

fn figures(w: &Gstr3bWorking) -> [i64; 4] {
    let t = w.outward_tax;
    [w.outward_taxable_value, t.integrated, t.central, t.state_ut].map(Paise::get)
}

fn working(api: &Api, period: Period) -> [i64; 4] {
    figures(&ok(api.gstr3b(&gstin_of(COMPANY), period)))
}

fn refusal(api: &Api, period: Period) -> String {
    match api.gstr3b(&gstin_of(COMPANY), period).unwrap() {
        Outcome::Unsupported(u) => u.reason,
        Outcome::Value(w) => panic!("expected a refusal, got {:?}", figures(&w)),
    }
}

#[test]
fn an_invoice_in_the_gstr_3b_of_its_own_month_is_not_added_again() {
    // derived: S/3 of 20 October, 2,000.00 (180.00 + 180.00), is entered on 15 November. October's
    // GSTR-3B, filed on 20 November, has it: 12,000.00, IGST 1,800.00 of S/1, CGST and SGST 180.00
    // each. November has S/2 alone: 5,000.00, 450.00 + 450.00.
    let (_dir, mut api) = october_filed();
    on(&mut api, datetime!(2026-11-15 10:00 UTC));
    post(&mut api, 3, KA_BUYER, date!(2026 - 10 - 20), 200_000);
    assert_eq!(
        working(&api, october()),
        [1_200_000, 180_000, 18_000, 18_000]
    );
    mark_october(&mut api);
    assert_eq!(working(&api, november()), [500_000, 0, 45_000, 45_000]);
    // GSTR-1 of November still lists it, as October's left it out.
    let e = api.earlier_returns(&gstin_of(COMPANY), november()).unwrap();
    assert_eq!((e.listed, e.entries, e.paid_there), (1, 0, 1));

    // Entered after October's GSTR-3B, it is in November's: S/4, 1,000.00 (90.00 + 90.00).
    on(&mut api, datetime!(2026-11-25 10:00 UTC));
    post(&mut api, 4, KA_BUYER, date!(2026 - 10 - 21), 100_000);
    assert_eq!(working(&api, november()), [600_000, 0, 54_000, 54_000]);
}

#[test]
fn a_document_of_a_month_whose_gstr_3b_is_not_recorded_is_asked_about() {
    let (_dir, mut api) = october_filed();
    post(&mut api, 3, KA_BUYER, date!(2026 - 10 - 20), 200_000);
    let why = refusal(&api, november());
    assert!(why.contains("GSTR-3B of 2026-10-01"), "{why}");
    assert!(why.contains("S/3"), "{why}");
}

#[test]
fn only_what_changed_after_the_gstr_3b_of_its_month_is_added() {
    // derived: S/1 was filed in GSTR-1 at 10,000.00, stood at 12,000.00 in October's GSTR-3B of
    // 20 November, and is 13,000.00 since 25 November. November's GSTR-1 lists 10,000.00 to
    // 13,000.00; its GSTR-3B takes 1,000.00, IGST 180.00, beside S/2: 6,000.00.
    let (_dir, mut api) = october_filed();
    on(&mut api, datetime!(2026-11-15 10:00 UTC));
    alter(&mut api, 1, MH_BUYER, date!(2026 - 10 - 05), 1_200_000);
    mark_october(&mut api);
    on(&mut api, datetime!(2026-11-25 10:00 UTC));
    alter(&mut api, 1, MH_BUYER, date!(2026 - 10 - 05), 1_300_000);
    assert_eq!(working(&api, november()), [600_000, 18_000, 45_000, 45_000]);
    let gstin = gstin_of(COMPANY);
    let t = ok(api.gstr1_amendments(&gstin, november(), date!(2026 - 12 - 10)));
    let change = t.differential().unwrap();
    assert_eq!(
        (change.taxable, change.igst),
        (Paise::new(300_000), Paise::new(54_000))
    );

    // Filed in November: the same figures stay there, and December has none of it.
    on(&mut api, datetime!(2026-12-10 10:00 UTC));
    let _ = ok(api.record_gstr1_filed(&gstin, november(), date!(2026 - 12 - 10), Some(true)));
    assert_eq!(working(&api, november()), [600_000, 18_000, 45_000, 45_000]);
    assert_eq!(working(&api, december()), [0, 0, 0, 0]);
}

#[test]
fn a_correction_is_in_one_return_only_when_one_between_is_not_recorded() {
    // derived: S/3 is entered after October's GSTR-3B, and November's GSTR-1 is not recorded. The
    // correction is November's: 7,000.00. December cannot have it too, so it is refused by name.
    let (_dir, mut api) = october_filed();
    mark_october(&mut api);
    on(&mut api, datetime!(2026-12-15 10:00 UTC));
    assert_eq!(working(&api, december()), [0, 0, 0, 0]);
    post(&mut api, 3, KA_BUYER, date!(2026 - 10 - 20), 200_000);
    assert_eq!(working(&api, november()), [700_000, 0, 63_000, 63_000]);
    let why = refusal(&api, december());
    assert!(why.contains("only up to 2026-10-31"), "{why}");
    assert!(why.contains("S/3"), "{why}");
    // Home shows the same working's cash, so it gives no figure either.
    let home = api.home_gst(date!(2026 - 12 - 15)).unwrap();
    match home.cash_payable {
        Outcome::Unsupported(u) => assert!(u.reason.contains("S/3"), "{}", u.reason),
        Outcome::Value(cash) => panic!("a cash figure with a correction undecided: {cash:?}"),
    }
}

#[test]
fn a_company_that_records_no_gstr_1_keeps_its_figures() {
    // derived: S/3 of October goes by its date, whenever it is entered: October 12,000.00,
    // November 5,000.00.
    let (_dir, mut api) = s23_fixture::company_file();
    on(&mut api, datetime!(2026-11-10 10:00 UTC));
    post(&mut api, 1, MH_BUYER, date!(2026 - 10 - 05), 1_000_000);
    post(&mut api, 2, KA_BUYER, date!(2026 - 11 - 05), 500_000);
    mark_october(&mut api);
    on(&mut api, datetime!(2026-11-25 10:00 UTC));
    post(&mut api, 3, KA_BUYER, date!(2026 - 10 - 20), 200_000);
    assert_eq!(
        working(&api, october()),
        [1_200_000, 180_000, 18_000, 18_000]
    );
    assert_eq!(working(&api, november()), [500_000, 0, 45_000, 45_000]);
    assert_eq!(working(&api, december()), [0, 0, 0, 0]);
}
