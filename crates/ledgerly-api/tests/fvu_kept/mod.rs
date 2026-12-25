//! The files the validation utility read, kept in `crates/ledgerly-tds/tests/fvu/`.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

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
