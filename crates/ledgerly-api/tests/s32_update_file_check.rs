//! Round s32: comparing a downloaded file with the release the update check found (mock
//! `backup.updates-file-matches` and `.updates-file-differs`), as `ledgerly check-update
//! --compare` does.
//!
//! Provenance (`derived`): the file is the release's when its SHA-256 (FIPS 180-4) is the one
//! the release gives for that file name. The expected hashes are computed here with `sha2` from
//! the bytes the test writes; the release below is written by hand.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::update_check::{FileCheck, Release, ReleaseAsset, check_download};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

fn release(name: &str, sha256: &str) -> Release {
    Release {
        tag: "v1.1.0".to_owned(),
        version: "1.1.0".to_owned(),
        page_url: "https://example.invalid/releases/tag/v1.1.0".to_owned(),
        assets: vec![ReleaseAsset {
            name: name.to_owned(),
            sha256: sha256.to_owned(),
            url: "https://example.invalid/download".to_owned(),
        }],
    }
}

const NAME: &str = "ledgerly-1.1.0-linux-x86_64.tar.gz";

#[test]
fn a_file_with_the_release_s_hash_for_its_name_matches() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(NAME);
    std::fs::write(&file, b"the real release").unwrap();
    let expected = hex(b"the real release");
    assert_eq!(
        check_download(&release(NAME, &expected), &file).unwrap(),
        FileCheck::Matches {
            name: NAME.to_owned(),
            sha256: expected,
        }
    );
}

#[test]
fn a_file_with_another_hash_differs_and_both_hashes_are_given() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(NAME);
    std::fs::write(&file, b"something else").unwrap();
    let expected = hex(b"the real release");
    assert_eq!(
        check_download(&release(NAME, &expected), &file).unwrap(),
        FileCheck::Differs {
            name: NAME.to_owned(),
            actual: hex(b"something else"),
            expected,
        }
    );
}

#[test]
fn a_file_whose_name_is_not_in_the_release_is_said_so() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("setup.exe");
    std::fs::write(&file, b"anything").unwrap();
    assert_eq!(
        check_download(&release(NAME, &hex(b"x")), &file).unwrap(),
        FileCheck::NotInRelease {
            name: "setup.exe".to_owned(),
            tag: "v1.1.0".to_owned(),
        }
    );
}
