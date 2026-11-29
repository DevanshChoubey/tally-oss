//! S26: a currency master in an import file is not read (the help pages read give no XML layout
//! for currencies or foreign-currency amounts: <https://help.tallysolutions.com/sample-xml/> and
//! the currency FAQ, read 2026-11-30), so the reader says so by name instead of a generic skip.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_tally_xml::masters::parse_import_masters_bytes;

const FILE: &str = r#"<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER>
<BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME></REQUESTDESC><REQUESTDATA>
<TALLYMESSAGE xmlns:UDF="TallyUDF">
 <CURRENCY NAME="$" ACTION="Create"><NAME>$</NAME></CURRENCY>
</TALLYMESSAGE>
<TALLYMESSAGE xmlns:UDF="TallyUDF">
 <LEDGER NAME="Kumar Textiles" ACTION="Create"><NAME>Kumar Textiles</NAME><PARENT>Sundry Debtors</PARENT></LEDGER>
</TALLYMESSAGE>
</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"#;

#[test]
fn a_currency_master_is_named_as_not_read() {
    let parsed = parse_import_masters_bytes(FILE.as_bytes()).unwrap();
    assert_eq!(parsed.masters.len(), 1);
    let said: Vec<&str> = parsed.warnings.iter().map(|w| w.message.as_str()).collect();
    assert!(
        said.iter()
            .any(|m| m.contains("currency master") && m.contains("not read")),
        "{said:?}"
    );
}
