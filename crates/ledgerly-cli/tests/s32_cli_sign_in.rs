//! Round s32: the command line signs in to a secured company and opens an encrypted one, with
//! the passwords read from standard input, never from the command line.
//!
//! Provenance (`derived`):
//! - A company with security control is opened by a user with a password, and an encrypted
//!   (vault) company only with its vault password (help.tallysolutions.com
//!   /tally-prime/access-control-data-security/manage-users-in-tallyprime/ and /data-security-faq/,
//!   read 2026-11-27 and 2026-11-28; the app's own sign-in and vault screens).
//! - Passwords stay off the command line, where other users of the computer can read them in the
//!   process list (`design/PARITY-GAPS.md`, Command line): `--password-stdin` reads the user's
//!   password and `--vault-password-stdin` the vault password, one line each; with both, the vault
//!   password is the first line.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use ledgerly_api::{Address, Api, Company, EntityKind, Features, NegativeStockPolicy, Password};
use ledgerly_core::{Clock, CompanyId, Date, Month, OffsetDateTime, StateCode};

fn ledgerly(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command refused before it reads its input (two secret flags at once) exits first and
    // closes the pipe, so the write meets BrokenPipe; the caller still checks the exit code and
    // the output. Every other write error fails the test.
    match child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {}
        Err(e) => panic!("writing to ledgerly's input: {e}"),
    }
    child.wait_with_output().unwrap()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap()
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

/// A company file, secured (Meera is the administrator) and/or encrypted as asked.
fn company_file(secured: bool, encrypted: bool) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    if secured {
        api.enable_security("Meera", &Password::new("admin-pass"))
            .unwrap();
    }
    if encrypted {
        let _key = api.encrypt_company("vault-pass").unwrap();
    }
    drop(api);
    (dir, path)
}

fn export_args<'a>(path: &'a Path, out: &'a Path) -> Vec<&'a str> {
    vec![
        "export",
        "tally-xml",
        path.to_str().unwrap(),
        "--dir",
        out.to_str().unwrap(),
    ]
}

#[test]
fn a_secured_company_is_refused_without_a_user_and_says_how_to_sign_in() {
    let (dir, path) = company_file(true, false);
    let out = ledgerly(&export_args(&path, dir.path()), "");
    assert_eq!(code(&out), 2);
    assert!(
        stderr(&out).contains("--user") && stderr(&out).contains("--password-stdin"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_user_and_a_password_on_standard_input_sign_in() {
    let (dir, path) = company_file(true, false);
    let mut args = vec!["--user", "Meera", "--password-stdin"];
    args.extend(export_args(&path, dir.path()));
    let out = ledgerly(&args, "admin-pass\n");
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(dir.path().join("masters.xml").is_file());
}

#[test]
fn a_wrong_password_is_refused_and_nothing_is_written() {
    let (dir, path) = company_file(true, false);
    let mut args = vec!["--user", "Meera", "--password-stdin"];
    args.extend(export_args(&path, dir.path()));
    let out = ledgerly(&args, "not-it\n");
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("sign in"), "{}", stderr(&out));
    assert!(!dir.path().join("masters.xml").exists());
}

#[test]
fn a_user_without_password_stdin_is_refused_before_opening() {
    let (dir, path) = company_file(true, false);
    let mut args = vec!["--user", "Meera"];
    args.extend(export_args(&path, dir.path()));
    let out = ledgerly(&args, "");
    assert_eq!(code(&out), 2);
    assert!(
        stderr(&out).contains("--password-stdin"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn an_encrypted_file_opens_with_its_vault_password_on_standard_input() {
    let (dir, path) = company_file(false, true);
    let out = ledgerly(
        &["--vault-password-stdin", "verify", path.to_str().unwrap()],
        "vault-pass\n",
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let mut args = vec!["--vault-password-stdin"];
    args.extend(export_args(&path, dir.path()));
    let out = ledgerly(&args, "vault-pass\n");
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(dir.path().join("masters.xml").is_file());
}

#[test]
fn a_wrong_vault_password_is_refused() {
    let (_dir, path) = company_file(false, true);
    let out = ledgerly(
        &["--vault-password-stdin", "verify", path.to_str().unwrap()],
        "nope\n",
    );
    assert_eq!(code(&out), 2);
}

#[test]
fn an_encrypted_secured_company_reads_the_vault_password_first_then_the_user_s() {
    let (dir, path) = company_file(true, true);
    let mut args = vec![
        "--vault-password-stdin",
        "--user",
        "Meera",
        "--password-stdin",
    ];
    args.extend(export_args(&path, dir.path()));
    let out = ledgerly(&args, "vault-pass\nadmin-pass\n");
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(dir.path().join("masters.xml").is_file());
}
