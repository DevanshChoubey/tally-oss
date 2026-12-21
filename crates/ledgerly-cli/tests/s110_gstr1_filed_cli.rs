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
use ledgerly_model::{BaseVoucherKind, Voucher, VoucherMode};
use s23_fixture::{COMPANY, MH_BUYER, SALES, gstin_of, invoice, items, ok};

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
