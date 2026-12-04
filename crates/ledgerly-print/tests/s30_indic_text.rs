//! S30: names written in Indian languages, accented letters and the rupee sign are printed.
//!
//! Provenance: `derived`. ISO 32000-1 section 14.9.4: `ActualText` holds the text a marked span
//! stands for, as UTF-16BE behind a byte order mark, so the expected bytes are the name's own code
//! points. Which glyphs join is tested in `src/shaped.rs`.
//!
//! Seen failing (2026-12-05): `push_text` refusing everything outside plain ASCII, as before.
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_print::pdf::{ReportPage, render_report};

fn utf16(text: &str) -> Vec<u8> {
    let mut out = vec![0xFE, 0xFF];
    out.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    out
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        write!(out, "{b:02X}").unwrap();
        out
    })
}

fn has(pdf: &[u8], want: &[u8]) -> bool {
    pdf.windows(want.len()).any(|w| w == want)
}

const NAMES: [&str; 4] = [
    "\u{0915}\u{094D}\u{0937}\u{093F}\u{0924}\u{093F}\u{091C} \u{091F}\u{094D}\u{0930}\u{0947}\u{0921}\u{0930}\u{094D}\u{0938} Pvt Ltd",
    "\u{0C36}\u{0C4D}\u{0C30}\u{0C40} \u{0C32}\u{0C15}\u{0C4D}\u{0C37}\u{0C4D}\u{0C2E}\u{0C40} \u{0C1F}\u{0C4D}\u{0C30}\u{0C47}\u{0C21}\u{0C30}\u{0C4D}\u{0C38}\u{0C4D}",
    "Caf\u{e9} Traders",
    "\u{20B9} in figures",
];

fn report() -> ReportPage {
    ReportPage {
        company: "\u{0915}\u{093E}\u{0935}\u{0947}\u{0930}\u{0940} Traders".to_owned(),
        title: "Trial Balance".to_owned(),
        period: "01-04-2026 to 31-03-2027".to_owned(),
        headings: vec!["Particulars".to_owned(), "Closing".to_owned()],
        rows: NAMES
            .iter()
            .map(|name| vec![(*name).to_owned(), "1,000.00 Dr".to_owned()])
            .collect(),
        notes: Vec::new(),
        aligns: Vec::new(),
        styles: Vec::new(),
    }
}

#[test]
fn a_report_prints_names_in_indian_languages() {
    let pdf = render_report(&report()).unwrap();
    for name in NAMES {
        let bytes = utf16(name);
        let as_hex = format!("<{}>", hex(&bytes));
        assert!(
            has(&pdf, &bytes) || has(&pdf, as_hex.as_bytes()),
            "{name} can be found in the printed page"
        );
    }
    for font in [
        "NotoSans-Regular",
        "NotoSansDevanagari-Regular",
        "NotoSansTelugu-Regular",
    ] {
        assert!(has(&pdf, font.as_bytes()), "{font} is embedded");
    }
    // To look at the page, name a file here.
    if let Some(path) = std::env::var_os("LEDGERLY_PRINT_LOOK") {
        std::fs::write(path, &pdf).unwrap();
    }
}
