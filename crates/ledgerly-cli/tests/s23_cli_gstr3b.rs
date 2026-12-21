//! S23: `ledgerly export gstr3b` writes the working as tab-separated text.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::process::Command;

use ledgerly_core::{Clock, OffsetDateTime};

#[test]
fn the_sample_novembers_working_is_written_with_every_table() {
    // provenance: derived. Output tax of the sample's November sales (SI/0401, 0405, 0412, 0415,
    // 0417, see crates/ledgerly-sample/tests/s16_payment.rs): IGST 16,020.00 + 4,350.00 =
    // 20,370.00; CGST = SGST = 11,707.65 + 241.00 + 3,375.00 = 15,323.65. 3.1(d) and 4(A)(3) are
    // nil: November's purchases PB/0141 and PB/0144 are from regular suppliers whose invoices
    // charge tax (mode "taxed" in assets/godavari.toml), and none is marked reverse charge.
    // 3.1(c) and 3.1(e) are nil: every GST classification in assets/godavari.toml is taxable
    // (two ledgers `taxability = "Taxable"`, items with a `gst_rate` only). 3.1(b) is nil: every
    // party in assets/godavari.toml is `registration = "Regular"` or `"Unregistered"`, none SEZ or
    // overseas, so no sale is zero rated (IGST Act s.16(1)).
    // Table 5 is nil: every purchase of the sample is a taxed purchase from a regular supplier.
    // Table 4: 4(A)(5) is the IGST of November's purchases, 29,520.00 (the mock's "In your books",
    // crates/ledgerly-sample/tests/sample.rs); no purchase line in assets/godavari.toml is marked
    // ineligible for input credit, so 4(B)(1) is nil and 4(C) = 4(A)(3) + 4(A)(5) - 4(B)(1) =
    // 29,520.00 (CBIC Circular 170/02/2022-GST paras 4.3 A, B and D, read 2026-11-28).
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    drop(ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap());
    // Round s110: exit code 3, as the sample records no filing frequency, so 4(B)(2) (Rule 37)
    // cannot be placed in a return and 4(C) is before it. The rest is written, and the part is
    // named on standard error. This test expected 0, which told a script the working was whole.
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "gstr3b",
            path.to_str().unwrap(),
            "--gstin",
            "27ZZZZZ0000Z1ZQ",
            "--from",
            "2026-11-01",
            "--to",
            "2026-11-30",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let named = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(named.contains("4(B)(2) is not given"), "{named}");
    let text = String::from_utf8(out.stdout).unwrap();
    for expected in [
        "3.1(a)\tintegrated tax\t20370.00",
        "3.1(a)\tcentral tax\t15323.65",
        "3.1(a)\tstate/UT tax\t15323.65",
        "3.1(d)\ttaxable value\t0.00",
        "3.1(d)\tcentral tax\t0.00",
        "4(A)(3)\tintegrated tax\t0.00",
        "4(A)(5)\tintegrated tax\t29520.00",
        "4(B)(1)\tintegrated tax\t0.00",
        "4(B)(1)\tcentral tax\t0.00",
        "4(C)\tintegrated tax\t29520.00",
        "4(C)\tcentral tax\t0.00",
        "3.1(c)\tnil rated and exempted value\t0.00",
        "3.1(e)\tnon-GST value\t0.00",
        "3.1(b)\tzero rated taxable value\t0.00",
        "3.1(b)\tintegrated tax\t0.00",
        "3.1(b)\tcess\t0.00",
        "5(a) inter-State\tcomposition, exempt and nil rated value\t0.00",
        "5(a) intra-State\tcomposition, exempt and nil rated value\t0.00",
        "5(b) inter-State\tnon-GST value\t0.00",
        "5(b) intra-State\tnon-GST value\t0.00",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "no line {expected:?} in\n{text}"
        );
    }
    // 3.2 has no row: the sample's only unregistered buyer is in Pune, intra-State.
    assert!(!text.lines().any(|l| l.starts_with("3.2")), "{text}");
    assert!(!text.contains("not worked out"), "{text}");
}

#[test]
fn a_working_with_every_part_exits_0() {
    // provenance: derived. The sample as a monthly filer: every bill of November 2026 is inside
    // its 180 days (the first, of 28 September 2026, runs to 27 March 2027), so 4(B)(2) is nil
    // and nothing is left out. The s.50 interest line stands in every working and is no missing
    // part of this month.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    let mut api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    api.set_gst_filing(ledgerly_api::GstFiling::Monthly)
        .unwrap()
        .value()
        .unwrap();
    drop(api);
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "gstr3b",
            path.to_str().unwrap(),
            "--gstin",
            "27ZZZZZ0000Z1ZQ",
            "--from",
            "2026-11-01",
            "--to",
            "2026-11-30",
        ])
        .output()
        .unwrap();
    let named = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{named}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.lines()
            .any(|l| l == "4(C) after 4(B)(2)\tintegrated tax\t29520.00"),
        "{text}"
    );
}

#[test]
fn a_bad_gstin_exits_2_before_the_file_is_opened() {
    // provenance: derived — the CLI checks its arguments first (exit code 2, module docs).
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerly"))
        .args([
            "export",
            "gstr3b",
            "missing.ledgerly",
            "--gstin",
            "BAD",
            "--from",
            "2026-11-01",
            "--to",
            "2026-11-30",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("GSTIN"));
}
