//! Round s55: a sum of other income to a non-resident who has not furnished a PAN (law list
//! item 6).
//!
//! Provenance (derived; read 2026-12-08 in the browser pane, wm.incometaxindia.gov.in):
//! * 1961 s.206AA(1) (/w/section-206aa-16, the Act as in 2025): without a PAN "tax shall be
//!   deducted at the higher of the following rates, namely: (i) at the rate specified in the
//!   relevant provision of this Act; or (ii) at the rate or rates in force; or (iii) at the rate
//!   of twenty per cent". Sub-section (7) lifts the section for a non-resident only on interest on
//!   long-term bonds (s.194LC) and on payments under prescribed conditions (r.37BC, read round
//!   s51: interest, royalty, fees for technical services, dividend and transfer of a capital
//!   asset; not other income).
//! * Income-tax Act 2025 s.397(2)(b)(i) (/w/section-397-6): the higher of (A) the provision's
//!   rate, (B) the rate or rates in force, (C) 5% for s.393(1) Sl. 8(ii) or 8(v), 20% in any
//!   other case; clause (c) keeps the same two non-resident exceptions.
//! * s.195 (2025 Act s.393(2) Sl. 17) deducts "at the rates in force": Part II of the First
//!   Schedule, other income 30% for a person other than a company and 35% for a foreign company
//!   (Finance (No. 2) Act 2024, Finance Acts 2025 and 2026; round s27 and s54), with cess 4%.
//!   Both are above 20%, so the higher rate is the rate in force, whether or not an exception
//!   applies: the figure is the one with a PAN. On 1,00,000: 30,000.00 + cess 1,200.00 =
//!   31,200.00; for a foreign company 35,000.00 + 1,400.00 = 36,400.00.

#![allow(clippy::panic, reason = "a test fails by panicking")]

use ledgerly_core::{Date, Outcome, Paise};
use ledgerly_tds::{
    DeducteeType, NonResidentAnswers, NonResidentIncome, NonResidentInput, NonResidentWorking,
    deduct_non_resident,
};
use time::macros::date;

fn rupees(r: i64) -> Paise {
    Paise::new(r * 100)
}

fn input(date: Date, deductee: DeducteeType, pan_furnished: bool) -> NonResidentInput {
    NonResidentInput {
        date,
        deductee,
        amount: rupees(100_000),
        pan_furnished,
        year_so_far: Paise::new(0),
        answers: NonResidentAnswers {
            income: Some(NonResidentIncome::OtherIncome),
            treaty_claimed: Some(false),
            within_surcharge_threshold: Some(true),
            past_threshold: None,
        },
        non_filer: Some(false),
    }
}

fn worked(i: &NonResidentInput) -> NonResidentWorking {
    match deduct_non_resident(i) {
        Ok(Outcome::Value(w)) => w,
        other => panic!("expected a working, got {other:?}"),
    }
}

const YEARS: [Date; 3] = [
    date!(2024 - 09 - 10),
    date!(2025 - 09 - 10),
    date!(2026 - 09 - 10),
];

#[test]
fn other_income_without_a_pan_is_deducted_at_the_rates_in_force() {
    for day in YEARS {
        let w = worked(&input(day, DeducteeType::IndividualHuf, false));
        assert_eq!(
            (w.income_tax, w.surcharge, w.cess, w.total),
            (rupees(30_000), Paise::new(0), rupees(1_200), rupees(31_200)),
            "{day}"
        );
        assert!(w.without_pan, "{day}");
        let w = worked(&input(day, DeducteeType::Company, false));
        assert_eq!(
            (w.income_tax, w.cess, w.total),
            (rupees(35_000), rupees(1_400), rupees(36_400)),
            "{day}"
        );
        assert!(w.without_pan, "{day}");
    }
}

#[test]
fn the_working_without_a_pan_is_the_working_with_one_but_for_the_mark() {
    for day in YEARS {
        for kind in [
            DeducteeType::IndividualHuf,
            DeducteeType::Firm,
            DeducteeType::Company,
            DeducteeType::Other,
        ] {
            let with = worked(&input(day, kind, true));
            let without = worked(&input(day, kind, false));
            assert!(!with.without_pan);
            assert_eq!(
                NonResidentWorking {
                    without_pan: false,
                    ..without
                },
                with,
                "{day} {kind:?}"
            );
        }
    }
}
