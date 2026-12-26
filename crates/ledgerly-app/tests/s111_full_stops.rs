//! Round s111: a message ends with one full stop, whether or not the reason in it brought its own.
//!
//! provenance: derived. The reasons are the API's own forms: "cannot import opening.csv: the
//! workbook has no sheets" has no stop, "Voucher number 4 is already used. The new number will be 5.
//! Save again to use it." has one (`ledgerly-api/src/error.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_app::i18n::{sentence, stopped};

#[test]
fn a_reason_gets_one_full_stop() {
    assert_eq!(
        stopped("the workbook has no sheets"),
        "the workbook has no sheets."
    );
    assert_eq!(stopped("Save again to use it."), "Save again to use it.");
    assert_eq!(stopped("Import again?"), "Import again?");
    assert_eq!(stopped("फिर से सहेजें\u{964}"), "फिर से सहेजें\u{964}");
    assert_eq!(stopped(""), "");
}

#[test]
fn a_reason_as_a_sentence_starts_with_a_capital_and_has_one_full_stop() {
    assert_eq!(sentence("the file is gone"), "The file is gone.");
    assert_eq!(sentence("The file is gone."), "The file is gone.");
    assert_eq!(sentence(""), "");
}

/// No screen puts a full stop straight after an error or a reason by hand: the helpers do it.
#[test]
fn no_screen_adds_a_full_stop_to_a_reason_by_hand() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                // The helpers themselves are here.
                && !path.ends_with("i18n.rs")
            {
                let text = std::fs::read_to_string(&path).unwrap();
                for (n, line) in text.lines().enumerate() {
                    let by_hand = ["{e}.", "{why}.", "{reason}.", "{error}.", "{sentence}."]
                        .iter()
                        .any(|place| {
                            line.contains(&format!("{place}\""))
                                || line.contains(&format!("{place} "))
                        });
                    if by_hand && !line.trim_start().starts_with("//") {
                        found.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
    }
    assert_eq!(found, Vec::<String>::new());
}
