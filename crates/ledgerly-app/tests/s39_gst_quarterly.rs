//! Round s39: the GST returns of a quarterly (QRMP) filer are quarters.
//!
//! Source, read 2026-12-07: the GST portal's QRMP FAQ
//! (`tutorial.gst.gov.in/userguide/returns/FAQs_change_profile.htm`): under the scheme "both Form
//! GSTR-1 and Form GSTR-3B will be required to be filed at quarterly frequency", in the quarters
//! April to June, July to September, October to December and January to March. The page gives no
//! due date for the quarterly GSTR-1, so none is shown for a quarter.
//!
//! The filing frequency is the company's own setting (`Api::gst_filing`, round S9).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use ledgerly_api::GstFiling;
use ledgerly_app::screens::gst::{GstScreen, GstTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_core::{Clock, Gstin, Outcome, Period};
use time::OffsetDateTime;
use time::macros::date;

fn gstin() -> Gstin {
    Gstin::parse("27ZZZZZ0000Z1ZQ").unwrap()
}

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

fn year() -> Period {
    Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap()
}

fn open(filing: Option<GstFiling>) -> (tempfile::TempDir, ApiWorker) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    if let Some(filing) = filing {
        assert!(matches!(api.set_gst_filing(filing), Ok(Outcome::Value(()))));
    }
    (dir, ApiWorker::spawn(api).unwrap())
}

fn settle(s: &mut GstScreen, w: &ApiWorker) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        s.tick(Some(w));
        if !s.is_loading() && !s.has_pending_changes() {
            return;
        }
        assert!(Instant::now() < until, "the worker did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn loaded(w: &ApiWorker) -> GstScreen {
    let mut s = GstScreen::new("November 2026", Some(gstin())).with_year(year());
    s.switch_tab(GstTab::Gstr1);
    s.request_load(gstin(), november());
    settle(&mut s, w);
    s
}

#[test]
fn a_quarterly_filer_sees_the_quarter_the_month_falls_in() {
    // provenance: derived from the FAQ above: November falls in October to December.
    let (_dir, w) = open(Some(GstFiling::Quarterly));
    let s = loaded(&w);
    assert_eq!(
        s.requested_period(),
        Some(Period::new(date!(2026 - 10 - 01), date!(2026 - 12 - 31)).unwrap())
    );
    let tr = ledgerly_app::i18n::current();
    let sub = s.subtitle_in(&tr);
    assert!(sub.contains("October to December 2026"), "{sub}");
    assert!(sub.contains("quarterly"), "{sub}");
    assert!(!sub.contains("monthly"), "{sub}");
    assert_eq!(
        s.picker_labels(),
        [
            "April to June 2026",
            "July to September 2026",
            "October to December 2026",
            "January to March 2027"
        ]
    );
}

#[test]
fn a_monthly_filer_keeps_the_month() {
    // provenance: derived: with no quarterly choice the return stays the calendar month asked for.
    let (_dir, w) = open(None);
    let s = loaded(&w);
    assert_eq!(s.requested_period(), Some(november()));
    let sub = s.subtitle_in(&ledgerly_app::i18n::current());
    assert!(sub.contains("monthly"), "{sub}");
    assert_eq!(s.picker_labels().len(), 12);
}
