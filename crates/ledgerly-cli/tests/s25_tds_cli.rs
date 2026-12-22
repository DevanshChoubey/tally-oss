//! S25: the `tds` commands reach the TDS/TCS masters, the working of a voucher, the stat
//! payment with its challan, the outstandings and the quarterly return data.
//!
//! Provenance: `derived`, as in the API tests `s25_tds_voucher` and `s25_tds_reports`: s.194C
//! firm 2% (35,000.00 -> 700.00), s.194J(1)(a) with no PAN at 20% under s.206AA
//! (60,000.00 -> 12,000.00), deposit by the 7th of the next month (r.30(2), read 2026-11-29).
//! A TAN is ten capital letters and digits (r.114A); a BSR code is digits.
//!
//! Seen failing (round s25): the first five tests failed before the `tds` command existed (exit
//! 2, unknown subcommand). The last three were written after the code and checked by breaking it:
//! - K1 certificates dropped when a deductee is set again: `tcs_roles_and_a_lower_certificate_are_set_and_listed`.
//! - K2 `--off` clears TDS as well: `off_clears_the_details_of_one_tax_only`.
//! - K3 TCS status printed wrongly: `the_tcs_working_of_a_scrap_sale_is_printed`.
//! - K4 manufacturing declaration dropped: `tcs_roles_and_a_lower_certificate_are_set_and_listed`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

#[path = "../../ledgerly-api/tests/s25_tds_fixture/mod.rs"]
mod s25_tds_fixture;

use std::process::{Command, Output};

use ledgerly_api::Api;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{DeductorStatus, TdsNature};
use ledgerly_core::{Outcome, SignedAmount, VoucherId};
use ledgerly_model::BaseVoucherKind;
use s25_tds_fixture::*;
use time::macros::date;

fn ledgerly(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn path_of(dir: &tempfile::TempDir) -> String {
    dir.path()
        .join("company.ledgerly")
        .to_string_lossy()
        .into_owned()
}

/// The fixture company with a contract bill (700.00 deducted) on 1-8-2025 and a professional
/// bill from a party with no PAN (12,000.00 deducted) on 1-9-2025.
fn two_deductions() -> (tempfile::TempDir, String) {
    let (dir, mut api) = tds_file();
    let v = applied(
        &api,
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
    );
    post(&mut api, v);
    let v = applied(
        &api,
        journal(
            2,
            date!(2025 - 09 - 01),
            PROFESSIONAL,
            CONSULTANT_NO_PAN,
            60_000,
        ),
    );
    post(&mut api, v);
    drop(api);
    let file = path_of(&dir);
    (dir, file)
}

#[test]
fn deductor_details_are_set_shown_and_a_bad_tan_is_refused() {
    let (dir, api) = bare_file();
    drop(api);
    let file = path_of(&dir);
    let out = ledgerly(&["tds", "deductor", &file, "--tax", "tds"]);
    assert!(stdout(&out).contains("TDS is not enabled"));
    let bad = ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--tan",
        "pnef12345c",
        "--status",
        "not_individual_huf",
        "--office",
        "other",
        "--name",
        "Asha Kulkarni",
        "--designation",
        "Director",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unsupported"));
    let set = ledgerly(&[
        "tds",
        "deductor",
        &file,
        "--tax",
        "tds",
        "--tan",
        "PNEF12345C",
        "--status",
        "not_individual_huf",
        "--office",
        "other",
        "--name",
        "Asha Kulkarni",
        "--designation",
        "Director",
    ]);
    stdout(&set);
    let shown = stdout(&ledgerly(&["tds", "deductor", &file, "--tax", "tds"]));
    assert!(shown.contains("TAN\tPNEF12345C"), "{shown}");
    assert!(
        shown.contains("responsible person\tAsha Kulkarni"),
        "{shown}"
    );
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    let d = api.deductor_details(TaxKind::Tds).unwrap().unwrap();
    assert_eq!(d.status, DeductorStatus::NotIndividualHuf);
    assert_eq!(api.deductor_details(TaxKind::Tcs).unwrap(), None);
}

#[test]
fn a_ledger_role_is_set_by_ledger_name_and_listed() {
    let (dir, mut api) = bare_file();
    assert_eq!(
        api.set_deductor_details(TaxKind::Tds, Some(&deductor()))
            .unwrap(),
        Outcome::Value(())
    );
    drop(api);
    let file = path_of(&dir);
    stdout(&ledgerly(&[
        "tds",
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Contract Charges",
        "--role",
        "expense",
        "--nature",
        "contractor",
    ]));
    stdout(&ledgerly(&[
        "tds",
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Shah Builders",
        "--role",
        "deductee",
        "--deductee-type",
        "firm",
    ]));
    // A party ledger cannot be a duty ledger: its type of duty is not TDS.
    let refused = ledgerly(&[
        "tds",
        "ledger",
        &file,
        "--tax",
        "tds",
        "--ledger",
        "Shah Builders",
        "--role",
        "duty",
    ]);
    assert_eq!(refused.status.code(), Some(2));
    let missing = ledgerly(&[
        "tds", "ledger", &file, "--tax", "tds", "--ledger", "Nobody", "--role", "none",
    ]);
    assert_eq!(missing.status.code(), Some(2));
    let listed = stdout(&ledgerly(&["tds", "ledgers", &file, "--tax", "tds"]));
    assert!(
        listed.contains("Contract Charges\texpense\tcontractor"),
        "{listed}"
    );
    assert!(listed.contains("Shah Builders\tdeductee\tfirm"), "{listed}");
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    assert_eq!(
        api.tds_ledger_roles().unwrap().get(&CONTRACT),
        Some(&TdsLedgerRole::Expense {
            nature: TdsNature::Contractor
        })
    );
}

#[test]
fn the_working_of_a_posted_voucher_is_printed() {
    // provenance: derived — 2% of 35,000.00 = 700.00 under s.194C (a firm, PAN furnished).
    let (_dir, file) = two_deductions();
    let text = stdout(&ledgerly(&[
        "tds",
        "working",
        &file,
        "--tax",
        "tds",
        "--voucher",
        "1",
    ]));
    assert!(text.contains("section\t194C"), "{text}");
    assert!(text.contains("rate\t2"), "{text}");
    assert!(text.contains("base\t35000.00"), "{text}");
    assert!(text.contains("tax\t700.00"), "{text}");
}

#[test]
fn outstandings_list_each_pending_deduction() {
    // provenance: derived — on 10-10-2025: 700.00 due 7-9-2025 is 33 days overdue; 12,000.00
    // due 7-10-2025 is 3 days overdue; total 12,700.00.
    let (_dir, file) = two_deductions();
    let text = stdout(&ledgerly(&[
        "tds",
        "outstandings",
        &file,
        "--tax",
        "tds",
        "--on",
        "2025-10-10",
    ]));
    assert!(
        text.contains("2025-08-01\t1\tShah Builders\t194C\t700.00\t700.00\t2025-09-07\t33"),
        "{text}"
    );
    assert!(
        text.contains(
            "2025-09-01\t2\tRao Consultants\t194J(1)(a)\t12000.00\t12000.00\t2025-10-07\t3"
        ),
        "{text}"
    );
    assert!(text.contains("section\t194C\t700.00"), "{text}");
    assert!(text.contains("total\t12700.00"), "{text}");
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one flow from payment to return, read top to bottom"
)]
fn pay_and_challan_then_the_return_shows_the_challan() {
    // provenance: derived — paying August pays the 700.00 only; the September 12,000.00 stays
    // pending, and the Q2 return lists both deductees and the one challan.
    let (_dir, file) = two_deductions();
    let paid = stdout(&ledgerly(&[
        "tds",
        "pay",
        &file,
        "--tax",
        "tds",
        "--from",
        "2025-08-01",
        "--to",
        "2025-08-31",
        "--bank",
        "State Bank",
        "--mode",
        "neft",
        "--date",
        "2025-09-05",
    ]));
    assert!(paid.contains("posted\t3\t700.00"), "{paid}");
    let bad = ledgerly(&[
        "tds",
        "challan",
        &file,
        "--payment",
        "3",
        "--bsr",
        "05A",
        "--challan",
        "00123",
        "--challan-date",
        "2025-09-05",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    stdout(&ledgerly(&[
        "tds",
        "challan",
        &file,
        "--payment",
        "3",
        "--bsr",
        "0510308",
        "--challan",
        "00123",
        "--challan-date",
        "2025-09-05",
    ]));
    let left = stdout(&ledgerly(&[
        "tds",
        "outstandings",
        &file,
        "--tax",
        "tds",
        "--on",
        "2025-10-10",
    ]));
    assert!(!left.contains("Shah Builders"), "{left}");
    assert!(left.contains("total\t12000.00"), "{left}");
    let ret = stdout(&ledgerly(&[
        "tds",
        "return",
        &file,
        "--tax",
        "tds",
        "--year",
        "2025",
        "--quarter",
        "2",
    ]));
    assert!(ret.contains("form\tForm 26Q"), "{ret}");
    assert!(
        ret.contains(
            "deductee\t2025-08-01\t1\tShah Builders\tAAAFS1234K\t194C\t2\tnormal\t-\t35000.00\t700.00\t00123"
        ),
        "{ret}"
    );
    assert!(
        ret.contains(
            "deductee\t2025-09-01\t2\tRao Consultants\tPANNOTAVBL\t194J(1)(a)\t20\tno PAN\t-\t60000.00\t12000.00\t-"
        ),
        "{ret}"
    );
    assert!(
        ret.contains("challan\t3\t2025-09-05\t0510308\t00123\t2025-09-05\t700.00\t1"),
        "{ret}"
    );
    assert!(ret.contains("uncertain\t"), "{ret}");
    let q5 = ledgerly(&[
        "tds",
        "return",
        &file,
        "--tax",
        "tds",
        "--year",
        "2025",
        "--quarter",
        "5",
    ]);
    assert_eq!(q5.status.code(), Some(2));
}

#[test]
fn tcs_roles_and_a_lower_certificate_are_set_and_listed() {
    let (dir, mut api) = bare_file();
    for kind in [TaxKind::Tds, TaxKind::Tcs] {
        assert_eq!(
            api.set_deductor_details(kind, Some(&deductor())).unwrap(),
            Outcome::Value(())
        );
    }
    drop(api);
    let file = path_of(&dir);
    let set = |ledger: &str, rest: &[&str]| {
        let mut args = vec!["tds", "ledger", file.as_str(), "--ledger", ledger];
        args.extend_from_slice(rest);
        ledgerly(&args)
    };
    stdout(&set(
        "Metal Recyclers",
        &[
            "--tax",
            "tcs",
            "--role",
            "buyer",
            "--deductee-type",
            "company",
            "--manufacturing-declaration",
        ],
    ));
    stdout(&set(
        "Scrap Sales",
        &["--tax", "tcs", "--role", "goods", "--nature", "scrap"],
    ));
    stdout(&set("TCS Payable", &["--tax", "tcs", "--role", "duty"]));
    // A TDS role is refused for TCS.
    assert_eq!(
        set("Scrap Sales", &["--tax", "tcs", "--role", "expense"])
            .status
            .code(),
        Some(2)
    );
    let cert = [
        "--tax",
        "tds",
        "--role",
        "deductee",
        "--deductee-type",
        "firm",
        "--certificate",
        "LDC123",
        "--certificate-rate",
        "0.5",
        "--certificate-from",
        "2025-04-01",
        "--certificate-to",
        "2026-03-31",
    ];
    // A certificate needs the nature of payment it is for.
    assert_eq!(set("Shah Builders", &cert).status.code(), Some(2));
    let mut with_nature = cert.to_vec();
    with_nature.extend_from_slice(&["--nature", "contractor"]);
    stdout(&set("Shah Builders", &with_nature));
    // Setting the deductee type again keeps the certificate.
    stdout(&set(
        "Shah Builders",
        &[
            "--tax",
            "tds",
            "--role",
            "deductee",
            "--deductee-type",
            "firm",
        ],
    ));
    let tcs = stdout(&ledgerly(&["tds", "ledgers", &file, "--tax", "tcs"]));
    assert!(
        tcs.contains("Metal Recyclers\tbuyer\tcompany\tmanufacturing declaration"),
        "{tcs}"
    );
    assert!(tcs.contains("Scrap Sales\tgoods\tscrap"), "{tcs}");
    assert!(tcs.contains("TCS Payable\tduty\tany"), "{tcs}");
    let tds = stdout(&ledgerly(&["tds", "ledgers", &file, "--tax", "tds"]));
    assert!(
        tds.contains("Shah Builders\tcertificate\tcontractor\tLDC123\t0.5\t2025-04-01\t2026-03-31"),
        "{tds}"
    );
}

#[test]
fn off_clears_the_details_of_one_tax_only() {
    let (dir, api) = tds_file();
    drop(api);
    let file = path_of(&dir);
    stdout(&ledgerly(&[
        "tds", "deductor", &file, "--tax", "tcs", "--off",
    ]));
    let api = Api::open(&dir.path().join("company.ledgerly")).unwrap();
    assert_eq!(api.deductor_details(TaxKind::Tcs).unwrap(), None);
    assert!(api.deductor_details(TaxKind::Tds).unwrap().is_some());
}

#[test]
fn the_tcs_working_of_a_scrap_sale_is_printed() {
    // provenance: derived — s.206C(1) table item (vi), scrap, 1% of the amount payable by the
    // buyer, 1,18,000.00 (sale 1,00,000.00 + IGST 18,000.00) = 1,180.00.
    let (dir, mut api) = tds_file();
    let mut v = voucher(
        1,
        ledgerly_model::BaseVoucherKind::Sales,
        date!(2025 - 06 - 01),
        vec![
            line(SCRAP_BUYER, ledgerly_core::SignedAmount::dr(rs(118_000))),
            line(SCRAP_SALES, ledgerly_core::SignedAmount::cr(rs(100_000))),
            line(IGST, ledgerly_core::SignedAmount::cr(rs(18_000))),
        ],
    );
    v.party = Some(SCRAP_BUYER);
    let Outcome::Value(v) = api.apply_tcs(v).unwrap() else {
        panic!("TCS unsupported")
    };
    post(&mut api, v);
    drop(api);
    let file = path_of(&dir);
    let text = stdout(&ledgerly(&[
        "tds",
        "working",
        &file,
        "--tax",
        "tcs",
        "--voucher",
        "1",
    ]));
    assert!(text.contains("section\t206C(1)(vi)"), "{text}");
    assert!(text.contains("base\t118000.00"), "{text}");
    assert!(text.contains("tax\t1180.00"), "{text}");
    assert!(text.contains("status\tcollected"), "{text}");
}

/// Round s32: a payment from a bank ledger records its transaction type, number and date in its
/// bank allocation (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06), so
/// `tds pay` takes them as `--mode`, `--inst-no` and `--inst-date`. Seen failing: with `--mode`
/// read as absent, the payment was refused (exit 2).
#[test]
fn pay_by_cheque_records_the_cheque_on_the_bank_line() {
    let (_dir, file) = two_deductions();
    let paid = stdout(&ledgerly(&[
        "tds",
        "pay",
        &file,
        "--tax",
        "tds",
        "--from",
        "2025-08-01",
        "--to",
        "2025-08-31",
        "--bank",
        "State Bank",
        "--mode",
        "cheque",
        "--inst-no",
        "000117",
        "--inst-date",
        "2025-09-04",
        "--date",
        "2025-09-05",
    ]));
    assert!(paid.contains("posted\t3\t700.00"), "{paid}");
    let api = Api::open(std::path::Path::new(&file)).unwrap();
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books")
    };
    let line = books
        .vouchers
        .get(&ledgerly_core::VoucherId(3))
        .unwrap()
        .ledger_lines
        .iter()
        .find(|l| l.ledger == BANK)
        .unwrap()
        .clone();
    let bank = line.rare.bank.clone().unwrap();
    assert_eq!(bank.instrument, ledgerly_model::InstrumentKind::Cheque);
    assert_eq!(bank.instrument_number.as_deref(), Some("000117"));
    assert_eq!(bank.instrument_date, Some(date!(2025 - 09 - 04)));
    assert_eq!(bank.bank_date, None);
}

/// Round s32: no mode names no transaction type, and no fetched page gives a default, so a
/// payment from a bank ledger without `--mode` is refused and nothing is posted. Seen failing:
/// with the API's refusal of a bank ledger without a type off, the payment was posted.
#[test]
fn pay_from_a_bank_without_a_mode_is_refused() {
    let (_dir, file) = two_deductions();
    let out = ledgerly(&[
        "tds",
        "pay",
        &file,
        "--tax",
        "tds",
        "--from",
        "2025-08-01",
        "--to",
        "2025-08-31",
        "--bank",
        "State Bank",
        "--date",
        "2025-09-05",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("transaction type"), "{err}");
    assert_eq!(out.stdout, b"");
}

#[test]
fn an_unknown_nature_code_lists_the_codes() {
    // Round s110: the refusal named no code, so rent's could not be found.
    let (_dir, file) = two_deductions();
    for (tax, role, code) in [
        ("tds", "expense", "rent_land_building"),
        ("tcs", "goods", "scrap"),
    ] {
        let out = ledgerly(&[
            "tds",
            "ledger",
            &file,
            "--tax",
            tax,
            "--role",
            role,
            "--ledger",
            "Contract Charges",
            "--nature",
            "rent",
        ]);
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(text.contains(code), "{text}");
    }
}

/// A certificate is for its own days (2025 Act s.395(1): it holds for the period it states), so
/// next year's does not take this year's off the ledger: the vouchers of this year are worked with
/// it. One with days in common takes the place of the old one. A rate below nil would make a
/// negative tax, and a period that ends before it starts covers nothing.
#[test]
fn a_certificate_for_another_period_is_kept_beside_the_new_one() {
    let (dir, api) = tds_file();
    drop(api);
    let file = path_of(&dir);
    let set = |number: &str, rate: &str, from: &str, to: &str| {
        ledgerly(&[
            "tds",
            "ledger",
            &file,
            "--ledger",
            "Shah Builders",
            "--tax",
            "tds",
            "--role",
            "deductee",
            "--deductee-type",
            "firm",
            "--nature",
            "contractor",
            "--certificate",
            number,
            &format!("--certificate-rate={rate}"),
            "--certificate-from",
            from,
            "--certificate-to",
            to,
        ])
    };
    let numbers = || {
        let api = Api::open(std::path::Path::new(&file)).unwrap();
        match api.tds_ledger_roles().unwrap().remove(&BUILDER) {
            Some(TdsLedgerRole::Deductee { certificates, .. }) => certificates
                .into_iter()
                .map(|c| c.certificate.number)
                .collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        }
    };
    stdout(&set("1111AA111A", "1", "2025-04-01", "2026-03-31"));
    stdout(&set("2222BB222B", "0.5", "2026-04-01", "2027-03-31"));
    assert_eq!(numbers(), ["1111AA111A", "2222BB222B"]);
    stdout(&set("3333CC333C", "0.5", "2026-06-01", "2027-03-31"));
    assert_eq!(numbers(), ["1111AA111A", "3333CC333C"]);
    for bad in [
        set("4444DD444D", "-1", "2025-04-01", "2026-03-31"),
        set("4444DD444D", "120", "2025-04-01", "2026-03-31"),
        set("4444DD444D", "1", "2026-03-31", "2025-04-01"),
    ] {
        assert_ne!(bad.status.code(), Some(0));
    }
    assert_eq!(numbers(), ["1111AA111A", "3333CC333C"]);
}

#[test]
fn a_tax_payment_does_not_take_a_deleted_vouchers_id() {
    // provenance: derived — the deduction is 1, two like payments are 3 and 4. The answer that
    // these are no duplicates is kept under their ids (rule D-02), and 4 is deleted, so the tax
    // payment is 4 + 1 = 5. August's tax is 700.00, as above.
    let (dir, mut api) = tds_file();
    for v in [
        journal(1, date!(2025 - 08 - 01), CONTRACT, BUILDER, 35_000),
        voucher(
            3,
            BaseVoucherKind::Payment,
            date!(2025 - 08 - 11),
            vec![
                line(SCRAP_BUYER, SignedAmount::dr(rs(500))),
                line(BANK, SignedAmount::cr(rs(500))),
            ],
        ),
        voucher(
            4,
            BaseVoucherKind::Payment,
            date!(2025 - 08 - 12),
            vec![
                line(SCRAP_BUYER, SignedAmount::dr(rs(500))),
                line(BANK, SignedAmount::cr(rs(500))),
            ],
        ),
    ] {
        let v = if v.id == VoucherId(1) {
            applied(&api, v)
        } else {
            // Rule D-02 compares the words of two payments, and none is not the same words.
            ledgerly_model::Voucher {
                narration: "scrap returned".into(),
                ..v
            }
        };
        post(&mut api, v);
    }
    assert_eq!(
        api.mark_not_duplicate(VoucherId(3), VoucherId(4), date!(2025 - 09 - 04))
            .unwrap(),
        Outcome::Value(())
    );
    let gone = api.execute(ledgerly_api::Command::DeleteVoucher(VoucherId(4)));
    assert!(matches!(gone, Ok(Outcome::Value(_))), "{gone:?}");
    drop(api);
    let paid = stdout(&ledgerly(&[
        "tds",
        "pay",
        &path_of(&dir),
        "--tax",
        "tds",
        "--from",
        "2025-08-01",
        "--to",
        "2025-08-31",
        "--bank",
        "State Bank",
        "--mode",
        "neft",
        "--date",
        "2025-09-05",
    ]));
    assert!(paid.contains("posted\t5\t700.00"), "{paid}");
}
