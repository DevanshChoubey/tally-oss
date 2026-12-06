//! Round s32: the recovery key on the command line, and restore of an encrypted backup.
//!
//! Provenance (`derived`): an encrypted company opens with its vault password or its recovery
//! key, which never changes (`Api::change_vault_password`: "the recovery key keeps working"); a
//! backup of an encrypted company is encrypted too and is restored with either, the restored file
//! staying encrypted (`ledgerly-api/tests/s32_encrypted_restore.rs`). Secrets are read from
//! standard input, never from the command line (`tests/s32_cli_sign_in.rs`):
//! `--recovery-key-stdin` reads the recovery key as one line, in place of the vault password.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use ledgerly_api::{
    Address, Api, Company, EntityKind, Features, NegativeStockPolicy, VaultSecret, open_vault,
};
use ledgerly_core::{Clock, CompanyId, Date, Month, OffsetDateTime, StateCode};

const VAULT: &str = "vault-pass";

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

fn export_args<'a>(path: &'a Path, out: &'a Path) -> Vec<&'a str> {
    vec![
        "export",
        "tally-xml",
        path.to_str().unwrap(),
        "--dir",
        out.to_str().unwrap(),
    ]
}

/// An encrypted company file with one backup: the folder, the file, the backup, the recovery key.
fn encrypted_with_backup() -> (tempfile::TempDir, PathBuf, PathBuf, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let key = api.encrypt_company(VAULT).unwrap().expose().to_owned();
    let backup = api.back_up_now().unwrap();
    drop(api);
    (dir, path, backup, key)
}

#[test]
fn the_recovery_key_on_standard_input_opens_an_encrypted_file() {
    let (dir, path, _backup, key) = encrypted_with_backup();
    let out = ledgerly(
        &["--recovery-key-stdin", "verify", path.to_str().unwrap()],
        &format!("{key}\n"),
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let mut args = vec!["--recovery-key-stdin"];
    args.extend(export_args(&path, dir.path()));
    let out = ledgerly(&args, &format!("{key}\n"));
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(dir.path().join("masters.xml").is_file());
}

#[test]
fn a_vault_password_and_a_recovery_key_together_are_refused() {
    let (_dir, path, _backup, key) = encrypted_with_backup();
    let out = ledgerly(
        &[
            "--vault-password-stdin",
            "--recovery-key-stdin",
            "verify",
            path.to_str().unwrap(),
        ],
        &format!("{VAULT}\n{key}\n"),
    );
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("not both"), "{}", stderr(&out));
}

#[test]
fn an_encrypted_backup_restores_with_its_vault_password_and_stays_encrypted() {
    let (dir, _path, backup, _key) = encrypted_with_backup();
    let target = dir.path().join("restored.ledgerly");
    let out = ledgerly(
        &[
            "--vault-password-stdin",
            "restore",
            backup.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
        &format!("{VAULT}\n"),
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let reopened = open_vault(&target, VaultSecret::Password(VAULT)).unwrap();
    assert!(reopened.is_encrypted());
}

#[test]
fn an_encrypted_backup_restores_with_the_recovery_key() {
    let (dir, _path, backup, key) = encrypted_with_backup();
    let target = dir.path().join("restored.ledgerly");
    let out = ledgerly(
        &[
            "--recovery-key-stdin",
            "restore",
            backup.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
        &format!("{key}\n"),
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(open_vault(&target, VaultSecret::Password(VAULT)).is_ok());
}

#[test]
fn an_encrypted_backup_without_a_secret_is_refused_and_says_how() {
    let (dir, _path, backup, _key) = encrypted_with_backup();
    let target = dir.path().join("restored.ledgerly");
    let out = ledgerly(
        &[
            "restore",
            backup.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!(code(&out), 2);
    let err = stderr(&out);
    assert!(
        err.contains("encrypted")
            && err.contains("--vault-password-stdin")
            && err.contains("--recovery-key-stdin"),
        "{err}"
    );
    assert!(!target.exists());
}

#[test]
fn a_wrong_vault_password_restores_nothing() {
    let (dir, _path, backup, _key) = encrypted_with_backup();
    let target = dir.path().join("restored.ledgerly");
    let out = ledgerly(
        &[
            "--vault-password-stdin",
            "restore",
            backup.to_str().unwrap(),
            target.to_str().unwrap(),
        ],
        "not-it\n",
    );
    assert_eq!(code(&out), 2);
    assert!(!target.exists());
}

#[test]
fn an_encrypted_file_opened_without_a_secret_names_both_flags() {
    let (_dir, path, _backup, _key) = encrypted_with_backup();
    let out = ledgerly(&["verify", path.to_str().unwrap()], "");
    assert_eq!(code(&out), 2);
    let err = stderr(&out);
    assert!(
        err.contains("--vault-password-stdin") && err.contains("--recovery-key-stdin"),
        "{err}"
    );
}

#[test]
fn a_refused_command_that_never_reads_a_large_input_still_reports_the_refusal() {
    // 1 MiB is more than a pipe holds, so the write is still going when the command exits: the
    // race CI met on macOS (BrokenPipe), made certain here.
    let big = "x".repeat(1 << 20);
    let out = ledgerly(
        &[
            "--vault-password-stdin",
            "--recovery-key-stdin",
            "verify",
            "nowhere.ledgerly",
        ],
        &big,
    );
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("not both"), "{}", stderr(&out));
}
