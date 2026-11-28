//! S23: the 180-day rule over the sample company's books (`Api::unpaid_bills`).
//!
//! Provenance: `derived` by hand in each test from:
//! * CGST Act s.16(2) second proviso and CGST Rules Rule 37(1) (CBIC tax information portal,
//!   read 2026-11-27): credit on an invoice not paid "within a period of one hundred and eighty
//!   days from the date of issue of invoice" is reversed, "proportionate to the amount not paid",
//!   in GSTR-3B "for the tax period immediately following the period of one hundred and eighty
//!   days"; not for supplies under reverse charge.
//! * s.16(4) as substituted w.e.f. 1.10.2022: no credit after 30 November following the end of
//!   the financial year, or the annual return if furnished earlier.
//! * The sample's seed (crates/ledgerly-sample/assets/godavari.toml): PB/0141 of 8 Nov 2026,
//!   Kaveri Packaging (Karnataka, so integrated tax), 64,000.00 at 18%: credit 11,520.00, bill
//!   75,520.00, nothing paid. PB/0144 of 20 Nov 2026, Nilgiri Steel (Karnataka), 1,00,000.00 at
//!   18%: credit 18,000.00, bill 1,18,000.00, nothing paid. KP/2205 (47,200.00, paid 18 Oct),
//!   VL/858 (14,160.00, paid 26 Oct) and RP/5398 (19,73,016.00, paid 20 Oct) are paid in full
//!   within days. The three opening bills (PB/0118 to PB/0120) carry no tax line and no HSN.
//! * The 180th day: 8 Nov 2026 + 180 days = 22 (rest of Nov) + 31 + 31 + 28 + 31 + 30 = 173 to
//!   30 Apr 2027, so 7 May 2027 (6 May if the invoice day counts); 20 Nov 2026 + 180 = 19 May
//!   2027 (18 May). Both counts fall in May 2027, so a monthly filer reverses in June 2027.
//!   FY 2026-27 ends 31 Mar 2027, so the s.16(4) limit is 30 Nov 2027.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, BillStatus, GstFiling, UnpaidBill, UnpaidBillsWorking};
use ledgerly_core::{Clock, Gstin, Outcome, Paise, Period};
use time::macros::date;
use time::{Date, OffsetDateTime};

fn sample(dir: &std::path::Path, filing: Option<GstFiling>) -> Api {
    let mut api = ledgerly_sample::create(
        &dir.join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    if let Some(f) = filing {
        assert!(matches!(api.set_gst_filing(f), Ok(Outcome::Value(()))));
    }
    api
}

fn working(api: &Api, on: Date) -> UnpaidBillsWorking {
    let gstin = Gstin::parse(ledgerly_sample_gstin()).unwrap();
    match api.unpaid_bills(&gstin, on).unwrap() {
        Outcome::Value(w) => w,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn ledgerly_sample_gstin() -> &'static str {
    // The sample's GSTIN (godavari.toml [company]).
    "27ZZZZZ0000Z1ZQ"
}

fn bill<'a>(w: &'a UnpaidBillsWorking, invoice: &str) -> &'a UnpaidBill {
    w.bills
        .iter()
        .find(|b| b.invoice.as_deref() == Some(invoice))
        .unwrap_or_else(|| panic!("{invoice} not in {:?}", w.bills))
}

fn june_2027() -> Period {
    Period::new(date!(2027 - 06 - 01), date!(2027 - 06 - 30)).unwrap()
}

#[test]
fn unpaid_bills_wait_for_their_180th_day() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    let w = working(&api, date!(2026 - 11 - 21));
    let kp = bill(&w, "KP/2231");
    assert_eq!(kp.payable, Some(Paise::new(7_552_000)));
    assert_eq!(kp.credit.integrated, Paise::new(1_152_000));
    assert_eq!(kp.credit_latest_by, Outcome::Value(date!(2027 - 11 - 30)));
    assert_eq!(
        kp.status,
        Outcome::Value(BillStatus::Running {
            unpaid: Paise::new(7_552_000),
            day_180: date!(2027 - 05 - 07),
            reversal_in: Outcome::Value(june_2027()),
        })
    );
    let nst = bill(&w, "NST/1145");
    assert_eq!(
        nst.status,
        Outcome::Value(BillStatus::Running {
            unpaid: Paise::new(11_800_000),
            day_180: date!(2027 - 05 - 19),
            reversal_in: Outcome::Value(june_2027()),
        })
    );
    // KP/2205, VL/858 and RP/5398 were paid in full.
    assert_eq!(w.paid_in_time, 3);
    for paid in ["KP/2205", "VL/858", "RP/5398"] {
        assert!(w.bills.iter().all(|b| b.invoice.as_deref() != Some(paid)));
    }
}

#[test]
fn bills_the_books_cannot_place_are_listed_with_the_reason() {
    // The opening bills carry no tax line and no HSN: whether reverse charge applies is not
    // known, so neither is their credit. They are rows, never dropped.
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    let w = working(&api, date!(2026 - 11 - 21));
    for opening in ["KP/2198", "NST/1102", "VL/861"] {
        assert!(
            matches!(bill(&w, opening).status, Outcome::Unsupported(_)),
            "{opening}"
        );
    }
    assert_eq!(w.bills.len(), 5);
}

#[test]
fn after_180_days_unpaid_credit_is_reversed_in_the_next_return() {
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), Some(GstFiling::Monthly));
    let w = working(&api, date!(2027 - 06 - 15));
    let kp = bill(&w, "KP/2231");
    let Outcome::Value(BillStatus::Due(r)) = &kp.status else {
        panic!("{:?}", kp.status)
    };
    // Nothing paid: the whole bill is unpaid and the whole credit is reversed.
    assert_eq!(r.tax_period, june_2027());
    assert_eq!(r.unpaid, Paise::new(7_552_000));
    assert_eq!(r.reversal.integrated, Paise::new(1_152_000));
    let nst = bill(&w, "NST/1145");
    let Outcome::Value(BillStatus::Due(r)) = &nst.status else {
        panic!("{:?}", nst.status)
    };
    assert_eq!(r.reversal.integrated, Paise::new(1_800_000));
    assert_eq!(w.paid_in_time, 3);
}

#[test]
fn with_no_filing_frequency_the_return_is_not_named() {
    // The frequency is the company's choice; it is never taken as monthly.
    let dir = tempfile::tempdir().unwrap();
    let api = sample(dir.path(), None);
    let w = working(&api, date!(2026 - 11 - 21));
    let Outcome::Value(BillStatus::Running {
        unpaid,
        reversal_in,
        ..
    }) = &bill(&w, "KP/2231").status
    else {
        panic!()
    };
    assert_eq!(*unpaid, Paise::new(7_552_000));
    assert!(matches!(reversal_in, Outcome::Unsupported(_)));
    // After the 180 days, a bill paid in time is still paid in time; the unpaid ones cannot
    // name their return.
    let w = working(&api, date!(2027 - 06 - 15));
    assert_eq!(w.paid_in_time, 3);
    assert!(matches!(
        bill(&w, "KP/2231").status,
        Outcome::Unsupported(_)
    ));
}

#[test]
fn a_purchase_from_outside_india_is_not_placed() {
    // provenance: derived. s.16(2) second proviso and Rule 37(1) turn on paying "the supplier"
    // the value of the supply "along with tax payable thereon"; on an import the integrated tax
    // is paid at customs, not to the supplier, and the sources read do not settle how the rule
    // reads for it. So a bill from a party outside India is a row with the reason, never a figure
    // and never left out.
    let dir = tempfile::tempdir().unwrap();
    let mut api = sample(dir.path(), Some(GstFiling::Monthly));
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let mut kaveri = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Kaveri Packaging Pvt Ltd")
        .cloned()
        .unwrap();
    let party = kaveri.party.as_mut().unwrap();
    party.registration = ledgerly_model::RegistrationType::Overseas;
    party.gstin = None;
    match api.execute(ledgerly_api::Command::AlterLedger(kaveri)) {
        Ok(Outcome::Value(_)) => {}
        other => panic!("the ledger was not altered: {other:?}"),
    }
    let w = working(&api, date!(2026 - 11 - 21));
    for invoice in ["KP/2231", "KP/2205"] {
        match &bill(&w, invoice).status {
            // The engine's reason (crates/ledgerly-gst voucher tax): imports are not computed.
            Outcome::Unsupported(u) => assert!(u.reason.contains("imports"), "{u:?}"),
            other @ Outcome::Value(_) => panic!("{invoice}: {other:?}"),
        }
    }
    // VL/858 and RP/5398 are still paid in time; NST/1145 still runs.
    assert_eq!(w.paid_in_time, 2);
    assert!(matches!(
        bill(&w, "NST/1145").status,
        Outcome::Value(BillStatus::Running { .. })
    ));
}
