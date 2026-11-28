//! s23 tests: the requests and responses the migration check reads.
//!
//! Provenance.
//! * The Trial Balance response is the help's own "Gathering Reports" sample response, copied
//!   tag for tag (<https://help.tallysolutions.com/sample-xml/>, read 2026-11-28). Every expected
//!   value is `derived` from that text: an empty `DSPCLDRAMTA` or `DSPCLCRAMTA` is nothing on that
//!   side, and a debit is written negative ("-43092.00" under Current Assets).
//! * The closing-balance request is `derived` from the documented envelope (the same page's
//!   collection requests, and its "Common Variables" `SVFROMDATE` / `SVTODATE`) and from the
//!   `ClosingBalance` method of the Ledger and Stock Item objects (TDL reference appendix,
//!   <https://help.tallysolutions.com/developer-reference/tally-definition-language/appendix/>,
//!   read 2026-11-28).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{Date, Month, Paise};
use ledgerly_tally_xml::TallyXmlError;
use ledgerly_tally_xml::reports::{TReportAmount, TallyReportKind, parse_report_xml};
use ledgerly_tally_xml::request::{ClosingObject, closing_balances_request};

fn d(y: i32, m: Month, day: u8) -> Date {
    Date::from_calendar_date(y, m, day).unwrap()
}

/// The help's sample response to the Trial Balance request, as published.
const HELP_TRIAL_BALANCE: &str = "<ENVELOPE>
<DSPACCNAME>
  <DSPDISPNAME>Current Liabilities</DSPDISPNAME>
</DSPACCNAME>
<DSPACCINFO>
<DSPCLDRAMT>
<DSPCLDRAMTA>
</DSPCLDRAMTA>
</DSPCLDRAMT>
  <DSPCLCRAMT>
  <DSPCLCRAMTA>1526292.00</DSPCLCRAMTA>
  </DSPCLCRAMT>
  </DSPACCINFO>
  <DSPACCNAME>
      <DSPDISPNAME>Current Assets</DSPDISPNAME>
  </DSPACCNAME>
  <DSPACCINFO>
  <DSPCLDRAMT>
     <DSPCLDRAMTA>-43092.00</DSPCLDRAMTA>
  </DSPCLDRAMT>
  <DSPCLCRAMT>
     <DSPCLCRAMTA></DSPCLCRAMTA>
  </DSPCLCRAMT>
  </DSPACCINFO>
  <DSPACCNAME>
     <DSPDISPNAME>Sales Accounts</DSPDISPNAME>
  </DSPACCNAME>
  <DSPACCINFO>
  <DSPCLDRAMT>
      <DSPCLDRAMTA></DSPCLDRAMTA>
  </DSPCLDRAMT>
  <DSPCLCRAMT>
      <DSPCLCRAMTA>36000.00</DSPCLCRAMTA>
  </DSPCLCRAMT>
</DSPACCINFO>
  <DSPACCNAME>
      <DSPDISPNAME>Purchase Accounts</DSPDISPNAME>
  </DSPACCNAME>
  <DSPACCINFO>
  <DSPCLDRAMT>
      <DSPCLDRAMTA>-1521000.00</DSPCLDRAMTA>
  </DSPCLDRAMT>
  <DSPCLCRAMT>
      <DSPCLCRAMTA></DSPCLCRAMTA>
  </DSPCLCRAMT>
  </DSPACCINFO>
  <DSPACCNAME>
  <DSPDISPNAME>Indirect Expenses</DSPDISPNAME>
  </DSPACCNAME>
  <DSPACCINFO>
     <DSPCLDRAMT>
          <DSPCLDRAMTA></DSPCLDRAMTA>
     </DSPCLDRAMT>
     <DSPCLCRAMT>
          <DSPCLCRAMTA>1800.00</DSPCLCRAMTA>
     </DSPCLCRAMT>
</DSPACCINFO>
</ENVELOPE>";

#[test]
fn the_helps_trial_balance_sample_reads_as_five_group_rows_with_their_sides() {
    let (rows, warnings) =
        parse_report_xml(HELP_TRIAL_BALANCE, TallyReportKind::TrialBalance).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let got: Vec<(&str, TReportAmount)> =
        rows.iter().map(|r| (r.label.as_str(), r.amount)).collect();
    let cols = |debit: i64, credit: i64| TReportAmount::Columns {
        debit: Paise::new(debit),
        credit: Paise::new(credit),
    };
    // derived from the sample text: "-43092.00" in the debit column is Dr 43092.00, and so on.
    assert_eq!(
        got,
        vec![
            ("Current Liabilities", cols(0, 152_629_200)),
            ("Current Assets", cols(4_309_200, 0)),
            ("Sales Accounts", cols(0, 3_600_000)),
            ("Purchase Accounts", cols(152_100_000, 0)),
            ("Indirect Expenses", cols(0, 180_000)),
        ]
    );
    assert!(rows.iter().all(|r| !r.is_total && r.guid.is_none()));
}

#[test]
fn a_closing_balance_request_names_the_object_the_fields_and_the_period() {
    let xml = closing_balances_request(
        "Ghosh & Sons",
        ClosingObject::Ledger,
        d(2026, Month::April, 1),
        d(2027, Month::March, 31),
    )
    .unwrap();
    // derived: the documented export envelope with an inline collection of Ledger objects.
    for part in [
        "<TALLYREQUEST>Export</TALLYREQUEST>",
        "<TYPE>Collection</TYPE>",
        "<ID>LedgerlyLedgerClosing</ID>",
        "<SVCURRENTCOMPANY>Ghosh &amp; Sons</SVCURRENTCOMPANY>",
        "<SVFROMDATE>20260401</SVFROMDATE>",
        "<SVTODATE>20270331</SVTODATE>",
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        "<COLLECTION NAME=\"LedgerlyLedgerClosing\">",
        "<TYPE>Ledger</TYPE>",
        "<FETCH>GUID, AlterID, Name, Parent, ClosingBalance</FETCH>",
    ] {
        assert!(xml.contains(part), "{part} missing from {xml}");
    }
    let items = closing_balances_request(
        "Ghosh & Sons",
        ClosingObject::StockItem,
        d(2026, Month::April, 1),
        d(2027, Month::March, 31),
    )
    .unwrap();
    assert!(
        items.contains("<ID>LedgerlyStockItemClosing</ID>"),
        "{items}"
    );
    assert!(items.contains("<TYPE>Stock Item</TYPE>"), "{items}");
}

#[test]
fn a_closing_balance_request_with_a_reversed_period_or_a_blank_company_is_refused() {
    let reversed = closing_balances_request(
        "Ghosh & Sons",
        ClosingObject::Ledger,
        d(2027, Month::March, 31),
        d(2026, Month::April, 1),
    );
    assert!(
        matches!(reversed, Err(TallyXmlError::Value { .. })),
        "{reversed:?}"
    );
    let blank = closing_balances_request(
        " ",
        ClosingObject::StockItem,
        d(2026, Month::April, 1),
        d(2027, Month::March, 31),
    );
    assert!(blank.is_err(), "{blank:?}");
}
