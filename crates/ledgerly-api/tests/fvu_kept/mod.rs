//! The files the validation utility read, kept in `crates/ledgerly-tds/tests/fvu/`.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

/// The three numbers the utility checks against a digit or a list of its own, so that it refuses
/// invented ones: the TAN (T-FV-1010), the Accounts Office number (T-FV-2226) and the Form 24G
/// receipt number (T-FV-3149). The kept files hold invented ones. For a run of the utility,
/// `LEDGERLY_FVU_NUMBERS` gives three it takes, those of Protean's published sample files, parted by
/// spaces; they are not written in this repository.
pub struct Numbers {
    pub tan: String,
    pub ain: String,
    pub receipt: String,
}

pub fn numbers() -> Numbers {
    let given = std::env::var("LEDGERLY_FVU_NUMBERS").unwrap_or_default();
    let mut given = given.split_whitespace().map(str::to_owned);
    let mut next = |invented: &str| given.next().unwrap_or_else(|| invented.to_owned());
    Numbers {
        tan: next("MUMA12345B"),
        ain: next("1234567"),
        receipt: next("7654321"),
    }
}

/// Compares `text` with the kept file `name`.txt; or, with `LEDGERLY_FVU_OUT` set to a folder,
/// writes it there for the utility to read.
pub fn kept(name: &str, text: &str) {
    if let Some(folder) = std::env::var_os("LEDGERLY_FVU_OUT") {
        std::fs::write(Path::new(&folder).join(format!("{name}.txt")), text).unwrap();
        return;
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ledgerly-tds/tests/fvu")
        .join(format!("{name}.txt"));
    // Kept with LF endings, as the repository keeps text; the utility read CR LF.
    let read = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        text.replace("\r\n", "\n"),
        read.replace("\r\n", "\n"),
        "{name}"
    );
}
