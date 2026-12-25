//! S111: an advance the party pays back, and two advances that share one reference.
//!
//! Provenance: `derived`, by hand in each test. Tax is deducted at the earlier of credit and
//! payment; a firm at two per cent; none on one sum of Rs 30,000 or less while the year's sums
//! stay at Rs 1,00,000 or less (1961 s.194C(1), (5) and its proviso, cited in
//! `s98_tds_advance.rs`). The amount deducted is to be paid to the Central Government, with nothing
//! said of a sum paid back (2025 Act s.397(3)(a), Gazette copy at
//! resource.cdn.icai.org/87647dtc-aps2139-inceome-tax-act-2025.pdf; 1961 s.200(1)). Figures are in
//! rupees.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s25_tds_fixture;

use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::{TdsNature, TdsWorking};
use ledgerly_api::tds::voucher::{ADVANCE_TDS_KEY, AdvanceTds, stored_tds_working};
use ledgerly_api::{Api, Command};
use ledgerly_core::{Date, DrCr, Outcome, SignedAmount, VoucherId};
use ledgerly_model::{BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Voucher};
use s25_tds_fixture::*;
use time::macros::date;

type Refs<'a> = &'a [(BillRefKind, &'a str, i64)];

fn refs(side: DrCr, list: Refs<'_>) -> Vec<BillAllocation> {
    list.iter()
        .map(|(kind, name, amount)| BillAllocation {
            kind: *kind,
            name: (*name).to_owned(),
            due_date: None,
            credit_days: None,
            amount: match side {
                DrCr::Dr => SignedAmount::dr(rs(*amount)),
                DrCr::Cr => SignedAmount::cr(rs(*amount)),
            },
        })
        .collect()
}

/// The fixture's company with bill-wise details on for the builder.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = tds_file();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let mut master = books.masters.ledgers.get(&BUILDER).unwrap().clone();
    master.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let result = api.execute(Command::AlterLedger(master));
    assert!(matches!(result, Ok(Outcome::Value(_))), "{result:?}");
    (dir, api)
}

fn advance(id: u64, on: Date, rupees: i64, name: &str) -> Voucher {
    let mut party = line(BUILDER, SignedAmount::dr(rs(rupees)));
    party.bills = refs(DrCr::Dr, &[(BillRefKind::Advance, name, rupees)]).into();
    let mut v = voucher(
        id,
        BaseVoucherKind::Payment,
        on,
        vec![party, line(BANK, SignedAmount::cr(rs(rupees)))],
    );
    let details = AdvanceTds {
        nature: TdsNature::Contractor,
        includes_gst: false,
    };
    v.rare
        .extra
        .insert(ADVANCE_TDS_KEY.to_owned(), details.to_text().unwrap());
    v
}

fn bill(id: u64, on: Date, rupees: i64, list: Refs<'_>) -> Voucher {
    let mut v = journal(id, on, CONTRACT, BUILDER, rupees);
    v.ledger_lines[1].bills = refs(DrCr::Cr, list).into();
    v
}

/// The bank receives `rupees` from the builder against advance `A1`.
fn refund(id: u64, on: Date, rupees: i64) -> Voucher {
    let mut party = line(BUILDER, SignedAmount::cr(rs(rupees)));
    party.bills = refs(DrCr::Cr, &[(BillRefKind::Against, "A1", rupees)]).into();
    voucher(
        id,
        BaseVoucherKind::Receipt,
        on,
        vec![line(BANK, SignedAmount::dr(rs(rupees))), party],
    )
}

fn value(outcome: Outcome<Voucher>) -> Voucher {
    match outcome {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn refused(api: &Api, v: Voucher) -> String {
    match api.apply_tax_at_source(v).unwrap() {
        Outcome::Unsupported(u) => format!("{} {}", u.what, u.reason),
        Outcome::Value(v) => panic!("expected a refusal: {v:?}"),
    }
}

/// Works the tax out and saves, as the app does.
fn save(api: &mut Api, v: Voucher) -> Voucher {
    let v = value(api.apply_tax_at_source(v).unwrap());
    post(api, v.clone());
    v
}

fn worked(v: &Voucher) -> TdsWorking {
    stored_tds_working(v).unwrap().unwrap()
}

#[test]
fn an_advance_paid_back_leaves_its_deduction_and_is_no_longer_open() {
    // derived: advance 50,000 of 1 Aug 2025, 2% = 1,000. All of it comes back on 20 Aug: the
    // deduction and its row in the quarter stay (50,000 and 1,000). A bill of 40,000 on 25 Aug with
    // an On Account part (nothing said of the link) is then not beside an open advance: 40,000 is
    // above 30,000, so 2% = 800 whether the advance is counted (90,000 in the year) or not (40,000).
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 01), 50_000, "A1"));
    let receipt = refund(2, date!(2025 - 08 - 20), 50_000);
    assert_eq!(save(&mut api, receipt.clone()), receipt);
    let Outcome::Value(data) = api.quarterly_return(TaxKind::Tds, 2025, 2).unwrap() else {
        panic!("return unsupported")
    };
    let rows: Vec<_> = data.deductees.iter().map(|d| (d.amount, d.tax)).collect();
    assert_eq!(rows, vec![(rs(50_000), rs(1_000))]);
    let v = save(
        &mut api,
        bill(
            3,
            date!(2025 - 08 - 25),
            40_000,
            &[(BillRefKind::OnAccount, "", 40_000)],
        ),
    );
    assert_eq!(worked(&v).total_tax, rs(800));
    assert_eq!(worked(&v).open_advances.len(), 0);
}

#[test]
fn a_bill_uses_only_what_was_not_paid_back() {
    // derived: advance 50,000 (tax 1,000); 20,000 comes back, 30,000 is open. A bill of 50,000
    // against those 30,000 and 20,000 new: 2% of 20,000 = 400. Against 40,000 it would use more
    // than is open: 20,000 + 40,000 = 60,000 on an advance of 50,000.
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 01), 50_000, "A1"));
    save(&mut api, refund(2, date!(2025 - 08 - 20), 20_000));
    let too_much = bill(
        3,
        date!(2025 - 08 - 25),
        50_000,
        &[
            (BillRefKind::Against, "A1", 40_000),
            (BillRefKind::New, "INV-3", 10_000),
        ],
    );
    assert!(refused(&api, too_much).contains("more is set against"));
    // The same for a bill dated before the refund: its part was paid back already.
    let backdated = bill(
        3,
        date!(2025 - 08 - 10),
        50_000,
        &[(BillRefKind::Against, "A1", 50_000)],
    );
    assert!(refused(&api, backdated).contains("more is set against"));
    let v = save(
        &mut api,
        bill(
            3,
            date!(2025 - 08 - 25),
            50_000,
            &[
                (BillRefKind::Against, "A1", 30_000),
                (BillRefKind::New, "INV-3", 20_000),
            ],
        ),
    );
    let w = worked(&v);
    assert_eq!(w.total_tax, rs(400));
    assert_eq!(w.advance_cover.len(), 1);
    assert_eq!(w.advance_cover[0].amount, rs(30_000));
}

#[test]
fn a_bill_whose_tax_depends_on_counting_the_sum_paid_back_is_refused() {
    // derived: advance 1,50,000 (tax 3,000), all of it paid back. A bill of 20,000: with the
    // advance counted the year is 1,70,000, above 1,00,000, so 400; without it the bill is within
    // both limits, so nil. The Acts do not say which.
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 01), 150_000, "A1"));
    save(&mut api, refund(2, date!(2025 - 08 - 20), 150_000));
    let text = refused(
        &api,
        bill(
            3,
            date!(2025 - 08 - 25),
            20_000,
            &[(BillRefKind::New, "INV-3", 20_000)],
        ),
    );
    assert!(text.contains("paid back"), "{text}");
    // A bill of 40,000 is taxed for its own size either way: 800.
    let v = save(
        &mut api,
        bill(
            3,
            date!(2025 - 08 - 25),
            40_000,
            &[(BillRefKind::New, "INV-3", 40_000)],
        ),
    );
    assert_eq!(worked(&v).total_tax, rs(800));
}

#[test]
fn a_receipt_that_cannot_be_the_advance_coming_back_is_refused() {
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 05), 50_000, "A1"));
    let more = refused(&api, refund(2, date!(2025 - 08 - 20), 50_001));
    assert!(more.contains("only 50000"), "{more}");
    let early = refused(&api, refund(2, date!(2025 - 08 - 04), 50_000));
    assert!(early.contains("dated after this receipt"), "{early}");
    // A journal against the advance on a ledger with no nature of payment may be a bill or a
    // set-off, so it stays refused.
    let mut set_off = refund(2, date!(2025 - 08 - 20), 50_000);
    set_off.type_id = vtype(BaseVoucherKind::Journal);
    let text = refused(&api, set_off);
    assert!(text.contains("advance A1"), "{text}");
}

#[test]
fn an_advance_that_was_paid_back_cannot_be_cancelled_under_the_receipt() {
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 01), 50_000, "A1"));
    save(&mut api, refund(2, date!(2025 - 08 - 20), 50_000));
    let result = api.execute(Command::CancelVoucher(VoucherId(1))).unwrap();
    let Outcome::Unsupported(u) = result else {
        panic!("cancelled")
    };
    assert!(u.reason.contains("receipt 2"), "{u:?}");
}

#[test]
fn bills_use_two_taxed_advances_of_one_reference_the_older_first() {
    // derived: A1 of 40,000 on 1 Aug (800) and A1 again of 35,000 on 5 Aug (above 30,000: 700),
    // one open sum of 75,000. Bill 3 of 60,000 against 50,000 of it and 10,000 new: 200; it takes
    // 40,000 of the first and 10,000 of the second. Bill 4 of 35,000 against the 25,000 left and
    // 10,000 new: 200. In all 1,900 = 2% of the 95,000 of bills, which is the year's sum counted
    // once.
    let (_dir, mut api) = file();
    save(&mut api, advance(1, date!(2025 - 08 - 01), 40_000, "A1"));
    save(&mut api, advance(2, date!(2025 - 08 - 05), 35_000, "A1"));
    let covers = |v: &Voucher| -> Vec<(String, ledgerly_core::Paise)> {
        worked(v)
            .advance_cover
            .into_iter()
            .map(|c| (c.voucher, c.amount))
            .collect()
    };
    let first = save(
        &mut api,
        bill(
            3,
            date!(2025 - 08 - 10),
            60_000,
            &[
                (BillRefKind::Against, "A1", 50_000),
                (BillRefKind::New, "INV-3", 10_000),
            ],
        ),
    );
    assert_eq!(worked(&first).total_tax, rs(200));
    assert_eq!(
        covers(&first),
        vec![("1".to_owned(), rs(40_000)), ("2".to_owned(), rs(10_000))]
    );
    let too_much = bill(
        4,
        date!(2025 - 08 - 15),
        35_000,
        &[
            (BillRefKind::Against, "A1", 26_000),
            (BillRefKind::New, "INV-4", 9_000),
        ],
    );
    let text = refused(&api, too_much);
    assert!(text.contains("advances 1, 2"), "{text}");
    let second = save(
        &mut api,
        bill(
            4,
            date!(2025 - 08 - 15),
            35_000,
            &[
                (BillRefKind::Against, "A1", 25_000),
                (BillRefKind::New, "INV-4", 10_000),
            ],
        ),
    );
    assert_eq!(worked(&second).total_tax, rs(200));
    assert_eq!(worked(&second).year_total, rs(95_000));
    assert_eq!(covers(&second), vec![("2".to_owned(), rs(25_000))]);
}
