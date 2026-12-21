//! The letters as files. A name is `<title> - <party> - <dates>.pdf`, for example
//! `Payment reminder - Asha Stores - 2026-12-21.pdf`.
//!
//! The party's name is made safe for Windows, macOS and Linux: the characters a file name cannot
//! hold, control characters and the marks that change the reading direction become `-`, and it is
//! cut to a length every file system takes. A name already in the folder, or already used in the
//! run (upper and lower case count as the same, as Windows and macOS have it), gets ` (2)`,
//! ` (3)` and so on: no file is ever replaced.
//!
//! A PDF is written whole to a temporary file in the folder and flushed; then the name is taken
//! with an empty file that must not exist, and the temporary file is renamed over that one.

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::{Error, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use ledgerly_core::Date;

use super::PartyDocRequest;

/// The most bytes of a party's name in a file name. With the title, the dates and a number it
/// stays under the 255 bytes most file systems allow.
const MAX_PARTY_BYTES: usize = 150;

/// The highest number a name gets before the write is given up.
const MAX_SAME_NAME: u32 = 9_999;

/// Tells the temporary files of this process apart.
static TEMP: AtomicU64 = AtomicU64::new(0);

/// The names a run has used, in lower case.
#[derive(Debug, Default)]
pub(super) struct Names(BTreeSet<String>);

fn iso(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

/// `name` as part of a file name.
fn safe(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = match c {
            // Not allowed in a name, or marks that reorder the text around them, so a name could
            // read as another one.
            '/'
            | '\\'
            | '<'
            | '>'
            | ':'
            | '"'
            | '|'
            | '?'
            | '*'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}' => '-',
            c if c.is_control() => '-',
            c => c,
        };
        if out.len().saturating_add(c.len_utf8()) > MAX_PARTY_BYTES {
            break;
        }
        out.push(c);
    }
    let trimmed = out.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        "party".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The file name for `party`, without a number and without the extension.
fn stem(party: &str, request: &PartyDocRequest) -> String {
    let dates = match request {
        PartyDocRequest::Statement(p) => format!("{} to {}", iso(p.from()), iso(p.to())),
        PartyDocRequest::Reminder(on) | PartyDocRequest::Confirmation(on) => iso(*on),
    };
    format!("{} - {} - {dates}", request.kind().title(), safe(party))
}

/// Writes `bytes` to a new temporary file in `folder`, flushed to the disk.
fn write_temp(folder: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let n = TEMP.fetch_add(1, Ordering::Relaxed);
    let path = folder.join(format!(".letter-{}-{n}.ledgerly-tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _removed = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

impl Names {
    /// Writes `pdf` as `party`'s letter into `folder` and returns its path.
    ///
    /// # Errors
    /// The system's error; nothing of the letter is left in the folder.
    pub(super) fn write(
        &mut self,
        folder: &Path,
        party: &str,
        request: &PartyDocRequest,
        pdf: &[u8],
    ) -> std::io::Result<PathBuf> {
        let stem = stem(party, request);
        let temp = write_temp(folder, pdf)?;
        let placed = self.place(folder, &stem, &temp);
        if placed.is_err() {
            let _removed = std::fs::remove_file(&temp);
        }
        placed
    }

    /// Renames `temp` to the first free name of `stem`.
    fn place(&mut self, folder: &Path, stem: &str, temp: &Path) -> std::io::Result<PathBuf> {
        for n in 1..=MAX_SAME_NAME {
            let name = if n == 1 {
                format!("{stem}.pdf")
            } else {
                format!("{stem} ({n}).pdf")
            };
            if !self.0.insert(name.to_lowercase()) {
                continue;
            }
            let path = folder.join(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(taken) => drop(taken),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
            if let Err(e) = std::fs::rename(temp, &path) {
                let _removed = std::fs::remove_file(&path);
                return Err(e);
            }
            return Ok(path);
        }
        Err(Error::new(
            ErrorKind::AlreadyExists,
            format!("the folder already has {MAX_SAME_NAME} files of this name"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    const ON: PartyDocRequest = PartyDocRequest::Reminder(date!(2026 - 12 - 21));

    // provenance: derived from the rule in the module docs, written out by hand.
    #[test]
    fn a_name_is_made_safe_for_every_system() {
        assert_eq!(safe("A/B: <C>"), "A-B- -C-");
        assert_eq!(safe(" . "), "party");
        assert_eq!(safe("x\u{202E}fdp"), "x-fdp");
        // Each letter is 3 bytes: 150 / 3 = 50 letters stay, never part of one.
        assert_eq!(safe(&"\u{0915}".repeat(80)), "\u{0915}".repeat(50));
    }

    // provenance: derived: the first letter takes the plain name; the second party's name differs
    // only in case, so it gets (2); a file already there with (3) pushes the next one to (4), and
    // that file keeps its own bytes.
    #[test]
    fn no_file_is_replaced_and_no_temporary_file_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let base = "Payment reminder - Asha Stores - 2026-12-21";
        std::fs::write(dir.path().join(format!("{base} (3).pdf")), b"old").unwrap();
        let mut names = Names::default();
        let mut write = |party: &str, bytes: &[u8]| {
            let path = names.write(dir.path(), party, &ON, bytes).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            path.file_name().unwrap().to_str().unwrap().to_owned()
        };
        assert_eq!(write("Asha Stores", b"one"), format!("{base}.pdf"));
        assert_eq!(
            write("ASHA STORES", b"two"),
            "Payment reminder - ASHA STORES - 2026-12-21 (2).pdf"
        );
        assert_eq!(write("Asha Stores", b"three"), format!("{base} (4).pdf"));
        assert_eq!(
            std::fs::read(dir.path().join(format!("{base} (3).pdf"))).unwrap(),
            b"old"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
    }
}
