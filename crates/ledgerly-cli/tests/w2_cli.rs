//! Card W2 tests: the `ledgerly` command line. They run the built binary and check its exit codes
//! and its output.
//!
//! Provenance. Expected values are `derived` from the documented exit codes in `main.rs` (0 passed,
//! 1 a check failed, 2 could not run) and from the spec: `ledgerly verify` prints a pass/fail
//! certificate (spec 6.6), and a tampered chain must fail (card W2). The tamper fixture is the
//! reserved group name `Capital Account` written by the seed (`ledgerly_model::seed_groups`).
//! The GSTIN `29ABCDE1234F1ZW` is the fictional fixture with a valid check character used by the
//! store tests. Tally import and the GSTR-1 content are not tested here: they belong to W3 and W4.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use ledgerly_api::{Address, Api, Company, EntityKind, Features, NegativeStockPolicy};
use ledgerly_core::{Clock, CompanyId, Date, Month, OffsetDateTime, StateCode};

fn ledgerly(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .output()
        .unwrap()
}

fn exit_code(out: &Output) -> i32 {
    out.status.code().unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn company() -> Company {
    let april_first = Date::from_calendar_date(2026, Month::April, 1).unwrap();
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: april_first,
        books_begin: april_first,
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// A company file with the seed only. Returns the directory guard and the file path.
fn company_file() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    drop(api);
    (dir, path)
}

/// Rewrites every occurrence of `from` in the company file, and in its `-wal` file when one is
/// left, to `to` (same length). Each write to the company file leaves old copies of a page in
/// free space, so only one occurrence may be the live event row. Changing all of them changes the
/// live event bytes, and the chain hash over them then fails. The chain columns are untouched.
fn rewrite_bytes_in_file(path: &Path, from: &str, to: &str) {
    assert_eq!(from.len(), to.len());
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let mut changed = 0usize;
    for file in [path.to_path_buf(), PathBuf::from(wal)] {
        if !file.is_file() {
            continue;
        }
        let mut bytes = std::fs::read(&file).unwrap();
        let mut start = 0usize;
        while let Some(offset) = bytes
            .get(start..)
            .and_then(|rest| rest.windows(from.len()).position(|w| w == from.as_bytes()))
        {
            let at = start + offset;
            bytes
                .get_mut(at..at + to.len())
                .unwrap()
                .copy_from_slice(to.as_bytes());
            start = at + to.len();
            changed += 1;
        }
        std::fs::write(&file, bytes).unwrap();
    }
    assert!(
        changed > 0,
        "the fixture text is stored in the company file"
    );
}

#[test]
fn help_lists_the_subcommands() {
    let out = ledgerly(&["--help"]);
    assert_eq!(exit_code(&out), 0);
    let text = stdout(&out);
    for name in [
        "import-tally",
        "check-file",
        "verify",
        "export",
        "rebuild-check",
        "conformance",
    ] {
        assert!(text.contains(name), "help lacks {name}: {text}");
    }
}

#[test]
fn unknown_subcommand_is_a_usage_error() {
    // Derived: clap reports a usage error with exit code 2 (the "could not run" code).
    let out = ledgerly(&["frobnicate"]);
    assert_eq!(exit_code(&out), 2);
}

#[test]
fn verify_of_a_missing_file_exits_2_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.ledgerly");
    let out = ledgerly(&["verify", path.to_str().unwrap()]);
    assert_eq!(exit_code(&out), 2);
    assert!(!path.exists(), "verify must not create a company file");
}

#[test]
fn verify_passes_on_a_fresh_company() {
    let (_dir, path) = company_file();
    let out = ledgerly(&["verify", path.to_str().unwrap()]);
    assert_eq!(exit_code(&out), 0, "{}", stderr(&out));
    assert!(stdout(&out).starts_with("Audit chain integrity: PASS\n"));
}

#[test]
fn verify_exits_1_on_a_tampered_chain() {
    let (_dir, path) = company_file();
    rewrite_bytes_in_file(&path, "Capital Account", "Capital Accounx");
    let out = ledgerly(&["verify", path.to_str().unwrap()]);
    // Derived: spec 6.6 and card W2, a tampered chain exits 1.
    assert_eq!(exit_code(&out), 1);
    assert!(stdout(&out).starts_with("Audit chain integrity: FAIL\n"));
}

#[test]
fn rebuild_check_passes_on_a_file_the_api_created() {
    let (_dir, path) = company_file();
    let out = ledgerly(&["rebuild-check", path.to_str().unwrap()]);
    // Updated with owner approval (2026-11-21). This test used to be
    // `rebuild_check_does_not_report_a_match_while_projections_are_not_maintained` and expected
    // exit 2 with "This is not a match.". That pinned the W2 gap "nothing maintains the projection
    // tables", which Wave 3 C6 closed: `Api::create` switches maintenance on. Derived from the
    // command's exit codes (0 pass, 1 check failed, 2 could not run): a Match is a pass.
    assert_eq!(exit_code(&out), 0, "{}", stdout(&out));
    assert!(!stdout(&out).contains("This is not a match."));
}

#[test]
fn export_checks_the_gstin_before_it_opens_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.ledgerly");
    let out = ledgerly(&[
        "export",
        "gstr1",
        path.to_str().unwrap(),
        "--gstin",
        "NOTAGSTIN",
        "--from",
        "2026-04-01",
        "--to",
        "2026-06-30",
    ]);
    assert_eq!(exit_code(&out), 2);
    assert!(stderr(&out).contains("GSTIN"), "{}", stderr(&out));
    assert!(!path.exists());
}

#[test]
fn export_rejects_a_reversed_period() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.ledgerly");
    let out = ledgerly(&[
        "export",
        "gstr1",
        path.to_str().unwrap(),
        "--gstin",
        "29ABCDE1234F1ZW",
        "--from",
        "2026-06-30",
        "--to",
        "2026-04-01",
    ]);
    assert_eq!(exit_code(&out), 2);
    assert!(stderr(&out).contains("--from"), "{}", stderr(&out));
}

#[test]
fn export_rejects_a_date_that_is_not_a_calendar_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.ledgerly");
    let out = ledgerly(&[
        "export",
        "gstr1",
        path.to_str().unwrap(),
        "--gstin",
        "29ABCDE1234F1ZW",
        "--from",
        "2026-13-01",
        "--to",
        "2026-06-30",
    ]);
    assert_eq!(exit_code(&out), 2);
    assert!(stderr(&out).contains("--from must be a date"));
}

#[test]
fn import_tally_on_a_missing_file_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.ledgerly");
    let out = ledgerly(&[
        "import-tally",
        path.to_str().unwrap(),
        "--company",
        "Example Traders",
    ]);
    assert_eq!(exit_code(&out), 2);
    assert!(!path.exists());
}

#[test]
fn conformance_with_no_cases_and_an_empty_pass_list_passes() {
    let dir = tempfile::tempdir().unwrap();
    let cases = dir.path().join("cases");
    std::fs::create_dir_all(&cases).unwrap();
    let pass_list = dir.path().join("pass-list.txt");
    std::fs::write(&pass_list, "# nothing listed yet\n").unwrap();
    let out = ledgerly(&[
        "conformance",
        "--cases",
        cases.to_str().unwrap(),
        "--pass-list",
        pass_list.to_str().unwrap(),
    ]);
    // Derived from rule A6: a ratchet with nothing listed has no violation.
    assert_eq!(exit_code(&out), 0, "{}", stderr(&out));
}

#[test]
fn conformance_exits_1_when_a_listed_case_is_not_in_the_suite() {
    let dir = tempfile::tempdir().unwrap();
    let cases = dir.path().join("cases");
    std::fs::create_dir_all(&cases).unwrap();
    let pass_list = dir.path().join("pass-list.txt");
    std::fs::write(&pass_list, "ghost.case\n").unwrap();
    let out = ledgerly(&[
        "conformance",
        "--cases",
        cases.to_str().unwrap(),
        "--pass-list",
        pass_list.to_str().unwrap(),
    ]);
    // Derived from rule A6: a listed id that has left the suite is a violation.
    assert_eq!(exit_code(&out), 1);
    assert!(stderr(&out).contains("ghost.case"), "{}", stderr(&out));
}

#[test]
fn conformance_with_a_missing_cases_directory_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let cases = dir.path().join("no-such-cases");
    let pass_list = dir.path().join("pass-list.txt");
    std::fs::write(&pass_list, "").unwrap();
    let out = ledgerly(&[
        "conformance",
        "--cases",
        cases.to_str().unwrap(),
        "--pass-list",
        pass_list.to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&out), 2);
}

/// A masters file in the help's import envelope (<https://help.tallysolutions.com/sample-xml/>,
/// read 2026-11-27) holding `messages`.
fn masters(dir: &Path, messages: &str) -> PathBuf {
    let path = dir.join("Master.xml");
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY>\
             <IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME></REQUESTDESC>\
             <REQUESTDATA>{messages}</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    path
}

#[test]
fn check_file_passes_when_the_file_has_nothing_the_books_do_not() {
    let (dir, file) = company_file();
    let path = masters(dir.path(), "");
    let out = ledgerly(&[
        "check-file",
        file.to_str().unwrap(),
        "--masters",
        path.to_str().unwrap(),
        "--as-of",
        "2027-03-31",
    ]);
    assert_eq!(exit_code(&out), 0, "{}{}", stdout(&out), stderr(&out));
    assert!(stdout(&out).contains("0 difference(s)"), "{}", stdout(&out));
}

#[test]
fn check_file_exits_1_and_names_a_ledger_the_books_do_not_hold() {
    // derived: the seed-only books have no Petty Cash, and the file closes it at Dr 100.
    let (dir, file) = company_file();
    let path = masters(
        dir.path(),
        "<TALLYMESSAGE><LEDGER NAME=\"Petty Cash\"><NAME>Petty Cash</NAME>\
         <PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>-100.00</OPENINGBALANCE></LEDGER>\
         </TALLYMESSAGE>",
    );
    let out = ledgerly(&[
        "check-file",
        file.to_str().unwrap(),
        "--masters",
        path.to_str().unwrap(),
        "--as-of",
        "2027-03-31",
    ]);
    assert_eq!(exit_code(&out), 1, "{}{}", stdout(&out), stderr(&out));
    assert!(stdout(&out).contains("Petty Cash"), "{}", stdout(&out));
}

#[test]
fn check_file_rejects_a_date_that_is_not_a_calendar_date() {
    let (dir, file) = company_file();
    let path = masters(dir.path(), "");
    let out = ledgerly(&[
        "check-file",
        file.to_str().unwrap(),
        "--masters",
        path.to_str().unwrap(),
        "--as-of",
        "2027-02-30",
    ]);
    assert_eq!(exit_code(&out), 2);
    assert!(stderr(&out).contains("--as-of"), "{}", stderr(&out));
}

#[test]
fn verify_writes_a_printable_certificate_when_asked() {
    // derived: S23, the certificate is a PDF of the verifier's result; the exit code stays the
    // verifier's (0 for a fresh company).
    let (dir, path) = company_file();
    let pdf = dir.path().join("certificate.pdf");
    let out = ledgerly(&[
        "verify",
        path.to_str().unwrap(),
        "--certificate",
        pdf.to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&out), 0, "{}", stderr(&out));
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
}

#[test]
fn verify_writes_the_certificate_of_a_tampered_chain_and_still_exits_1() {
    let (dir, path) = company_file();
    rewrite_bytes_in_file(&path, "Capital Account", "Capital Accounx");
    let pdf = dir.path().join("certificate.pdf");
    let out = ledgerly(&[
        "verify",
        path.to_str().unwrap(),
        "--certificate",
        pdf.to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&out), 1);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
}

#[test]
fn export_tally_xml_writes_both_files() {
    let (dir, path) = company_file();
    let out_dir = dir.path().join("xml");
    std::fs::create_dir(&out_dir).unwrap();
    let out = ledgerly(&[
        "export",
        "tally-xml",
        path.to_str().unwrap(),
        "--dir",
        out_dir.to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&out), 0, "{}", stderr(&out));
    let masters = std::fs::read_to_string(out_dir.join("masters.xml")).unwrap();
    assert!(
        masters.contains("<REPORTNAME>All Masters</REPORTNAME>"),
        "{masters}"
    );
    assert!(out_dir.join("vouchers.xml").is_file());
}

#[test]
fn export_tally_xml_into_a_missing_folder_exits_2() {
    let (dir, path) = company_file();
    let out = ledgerly(&[
        "export",
        "tally-xml",
        path.to_str().unwrap(),
        "--dir",
        dir.path().join("nope").to_str().unwrap(),
    ]);
    assert_eq!(exit_code(&out), 2);
}

/// S23. Provenance: derived. Without `--vault-password-stdin` (round s32,
/// `tests/s32_cli_sign_in.rs`) an encrypted file is refused with exit code 2 and a message that
/// names it as encrypted, rather than read as a damaged file.
#[test]
fn verify_and_export_refuse_an_encrypted_file_clearly() {
    let (dir, path) = company_file();
    let mut api = Api::open(&path).unwrap();
    let _key = api.encrypt_company("vault-pass").unwrap();
    drop(api);
    for args in [
        vec!["verify", path.to_str().unwrap()],
        vec![
            "export",
            "tally-xml",
            path.to_str().unwrap(),
            "--dir",
            dir.path().to_str().unwrap(),
        ],
    ] {
        let out = ledgerly(&args);
        assert_eq!(exit_code(&out), 2, "{args:?}");
        assert!(
            stderr(&out).contains("is an encrypted company file"),
            "{args:?}: {}",
            stderr(&out)
        );
    }
}
