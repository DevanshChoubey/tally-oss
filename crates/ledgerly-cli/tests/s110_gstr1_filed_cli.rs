//! Round s110: `ledgerly gstr1-filed` records a filed GSTR-1 and `ledgerly export
//! gstr1-amendments` lists what the books differ by.
//!
//! Provenance: `derived`, by hand, beside the case; the sources are in
//! `ledgerly_gst::gstr1_amend`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s23_fixture/mod.rs"]
mod s23_fixture;

use std::path::Path;
use std::process::Output;

use ledgerly_api::{Api, Command};
use ledgerly_core::Period;
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherMode};
use s23_fixture::{COMPANY, MH_BUYER, SALES, gstin_of, invoice, items, ok};
use time::macros::date;

/// S/1 of `amount` paise to the Maharashtra buyer on 5 October 2026, with its GST block.
fn sale(api: &Api, amount: i64) -> Voucher {
    let mut v = Voucher {
        inventory_lines: items(1, amount, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            MH_BUYER,
            Some(27),
            Vec::new(),
        )
    };
    v.number = Some("S/1".to_owned().into());
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    v
}

fn run(words: &[&str], file: &Path, rest: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(words)
        .arg(file)
        .args(["--gstin", gstin_of(COMPANY).as_str()])
        .args(rest)
        .output()
        .unwrap()
}

#[test]
fn a_filed_return_is_recorded_and_the_changed_invoice_is_listed() {
    // derived: 10,000.00 + IGST 18% 1,800.00 filed; now 12,000.00 + 2,160.00. The difference is
    // 2,000.00 and 360.00.
    let (dir, mut api) = s23_fixture::company_file();
    let file = dir.path().join("company.ledgerly");
    let v = sale(&api, 1_000_000);
    ok(api.execute(Command::PostVoucher(v)));
    drop(api);

    let october = ["--from", "2026-10-01", "--to", "2026-10-31"];
    let november = ["--from", "2026-11-01", "--to", "2026-11-30"];
    let with = |period: [&'static str; 4], on: &'static str| {
        let mut args = period.to_vec();
        args.extend(["--on", on]);
        args
    };
    let before = run(
        &["export", "gstr1-amendments"],
        &file,
        &with(november, "2026-12-10"),
    );
    assert_eq!(before.status.code(), Some(2));
    let recorded = run(
        &["gstr1-filed", "record"],
        &file,
        &with(october, "2026-11-10"),
    );
    assert!(recorded.status.success(), "{recorded:?}");
    let listed = run(&["gstr1-filed", "list"], &file, &[]);
    let listed = String::from_utf8(listed.stdout).unwrap();
    assert!(
        listed.contains("2026-10-01\t2026-10-31\t2026-11-10\t"),
        "{listed}"
    );

    let mut api = Api::open(&file).unwrap();
    let changed = sale(&api, 1_200_000);
    ok(api.execute(Command::AlterVoucher(changed)));
    drop(api);
    let out = run(
        &["export", "gstr1-amendments"],
        &file,
        &with(november, "2026-12-10"),
    );
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("\nchange\t"), "{text}");
    assert!(
        text.contains("\t2000.00\t360.00\t0.00\t0.00\t0.00\n"),
        "{text}"
    );
}

#[test]
fn the_json_export_names_a_voucher_to_check_on_standard_error() {
    // derived: a sale to the Maharashtra buyer whose source gave the Karnataka buyer's GSTIN. The
    // books cannot say which is right, so the file is made (exit code 0) and the voucher is named.
    let (dir, mut api) = s23_fixture::company_file();
    let given = gstin_of(s23_fixture::KA_BUYER_GSTIN);
    let mut sale = s23_fixture::note_of(
        BaseVoucherKind::Sales,
        s23_fixture::MH_BUYER,
        Some(27),
        10,
        1_000_000,
    );
    sale.rare
        .extra
        .insert("PARTYGSTIN".to_owned(), given.to_string());
    let _ = s23_fixture::save_note(&mut api, "INV/0001", sale);
    drop(api);
    let file = dir.path().join("company.ledgerly");
    let out = run(
        &["export", "gstr1"],
        &file,
        &["--from", "2026-10-01", "--to", "2026-10-31"],
    );
    let named = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{named}");
    assert!(named.contains("check: "), "{named}");
    assert!(named.contains("INV/0001"), "{named}");
    assert!(named.contains(given.as_str()), "{named}");
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(!json.contains(given.as_str()), "{json}");
}

#[test]
fn a_gstr_1a_and_the_gstr_3b_line_come_from_the_recorded_return() {
    // derived (round s111; CGST Rule 59(1) proviso, Notification 12/2024-Central Tax): S/1 filed at
    // 10,000.00 is now 12,000.00, so October's GSTR-1A amends it in Table 9A, the change 2,000.00
    // and IGST 360.00; and November's GSTR-3B, with no sale of its own, has that change in 3.1(a).
    // October's GSTR-3B was filed on 20 November with 10,000.00, so the 2,000.00 are a short payment
    // of October (CGST Act s.37(3)).
    let (dir, mut api) = s23_fixture::company_file();
    let file = dir.path().join("company.ledgerly");
    let v = sale(&api, 1_000_000);
    ok(api.execute(Command::PostVoucher(v)));
    drop(api);
    let october = ["--from", "2026-10-01", "--to", "2026-10-31"];
    let none = run(&["export", "gstr1a"], &file, &october);
    assert_eq!(none.status.code(), Some(2));
    let mut record = october.to_vec();
    record.extend(["--on", "2026-11-10"]);
    let recorded = run(&["gstr1-filed", "record"], &file, &record);
    assert!(recorded.status.success(), "{recorded:?}");
    let mut api = Api::open(&file).unwrap();
    let changed = sale(&api, 1_200_000);
    ok(api.execute(Command::AlterVoucher(changed)));
    drop(api);

    let out = run(&["export", "gstr1a"], &file, &october);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("9A\t2026-10-01 to 2026-10-31\tamended\t"),
        "{text}"
    );
    assert!(
        text.contains("\t2000.00\t360.00\t0.00\t0.00\t0.00\n"),
        "{text}"
    );
    let mut api = Api::open(&file).unwrap();
    let own = Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap();
    ok(api.mark_gstr3b_filed(&gstin_of(COMPANY), own, date!(2026 - 11 - 20)));
    drop(api);
    let november = ["--from", "2026-11-01", "--to", "2026-11-30"];
    let three_b = run(&["export", "gstr3b"], &file, &november);
    let text = String::from_utf8(three_b.stdout).unwrap();
    assert!(text.contains("3.1(a)\ttaxable value\t2000.00\n"), "{text}");
    assert!(text.contains("3.1(a)\tintegrated tax\t360.00\n"), "{text}");
    assert!(
        text.contains("# table 3.1 has the change from 1 corrections"),
        "{text}"
    );
}
