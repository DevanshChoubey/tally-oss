//! Round s110: a bank match recorded before matches named their bank ledger still loads.
#![allow(clippy::unwrap_used, reason = "test code: rule B2 lets tests unwrap")]

use ledgerly_core::{BankStatementId, LedgerId, VoucherId};
use ledgerly_model::{BankMatch, MatchKind};
use time::macros::date;

// provenance: derived - the fields the older record type had; it had no `ledger`.
#[test]
fn a_match_without_a_ledger_reads_as_none_and_is_written_without_one() {
    let mut matched = BankMatch {
        statement: BankStatementId(1),
        statement_lines: vec![4],
        vouchers: vec![VoucherId(2)],
        kind: MatchKind::Exact,
        bank_date: date!(2026 - 04 - 15),
        ledger: None,
    };
    let old = serde_json::to_string(&matched).unwrap();
    assert!(!old.contains("ledger"), "{old}");
    assert_eq!(serde_json::from_str::<BankMatch>(&old).unwrap(), matched);
    matched.ledger = Some(LedgerId(10));
    let new = serde_json::to_string(&matched).unwrap();
    assert_eq!(serde_json::from_str::<BankMatch>(&new).unwrap(), matched);
}
