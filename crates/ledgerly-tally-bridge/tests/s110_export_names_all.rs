//! Round s110: the XML export names everything it does not write.
//!
//! Provenance: `derived`. The import form read by [`ledgerly_tally_bridge::file_import`] has no
//! field for the details below, so a company made from the files lacks them; each has to be in the
//! list the export shows. The books are fictional.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and index"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use ledgerly_core::{GroupId, SignedAmount};
use ledgerly_model::{CreditTerms, Group, Nature, OpeningBill, OpeningBills};
use ledgerly_tally_bridge::file_export::{LeftOut, export_books};
use s26_fixture::{BANK, T_JOURNAL, USD_BANK, books_with_usd, line, paise, voucher, with_voucher};
use time::macros::date;

/// The reasons given for the objects whose name holds `object`, as one text.
fn reasons(left_out: &[LeftOut], object: &str) -> String {
    left_out
        .iter()
        .filter(|l| l.object.contains(object))
        .map(|l| l.reason.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

// derived: each detail set below is one the form lacks, so each is in the list, under the object
// that holds it.
#[test]
fn what_the_form_has_no_field_for_is_listed() {
    let mut b = books_with_usd(Vec::new());
    let bank = b.masters.ledgers[&BANK].name.clone();
    b.masters.opening_bills.insert(
        BANK,
        OpeningBills {
            ledger: BANK,
            bills: vec![OpeningBill {
                name: "OLD-1".to_owned(),
                date: date!(2021 - 03 - 01),
                due_date: None,
                amount: SignedAmount::dr(paise(50_000)),
                forex: None,
            }],
        },
    );
    b.masters.credit_terms.insert(
        BANK,
        CreditTerms {
            ledger: BANK,
            limit: Some(paise(100_000)),
            check_overdue: false,
        },
    );
    b.masters.groups.insert(
        GroupId(900),
        Group {
            id: GroupId(900),
            name: "Own Funds".to_owned(),
            aliases: Vec::new(),
            parent: None,
            reserved: None,
            nature: Some(Nature::Liability),
            affects_gross_profit: false,
            ineligible_itc: None,
            tally: None,
        },
    );
    b.masters
        .voucher_types
        .get_mut(&T_JOURNAL)
        .unwrap()
        .numbering
        .prefix = "J/".to_owned();
    let journal = b.masters.voucher_types[&T_JOURNAL].name.clone();
    let mut v = voucher(
        1,
        T_JOURNAL,
        date!(2021 - 05 - 01),
        vec![
            line(USD_BANK, SignedAmount::dr(paise(10_000)), Vec::new()),
            line(BANK, SignedAmount::cr(paise(10_000)), Vec::new()),
        ],
    );
    v.ledger_lines[0].rare.ineligible_itc = Some(true);
    v.rare.price_level = Some("Wholesale".into());
    for key in ["tds.working", "CONSIGNEENAME", "ISOPTIONAL"] {
        v.rare.extra.insert(key.to_owned(), "x".to_owned());
    }
    let out = export_books(&with_voucher(b, v)).left_out;
    let ledger = reasons(&out, &format!("ledger '{bank}'"));
    assert!(ledger.contains("opening balance is made of"), "{ledger}");
    assert!(ledger.contains("credit limit"), "{ledger}");
    assert!(reasons(&out, "group 'Own Funds'").contains("primary group"));
    assert!(reasons(&out, &format!("type of voucher '{journal}'")).contains("numbering"));
    let voucher = reasons(&out, "2021-05-01");
    for lost in ["input credit marks", "price level", "TDS"] {
        assert!(voucher.contains(lost), "{lost}: {voucher}");
    }
    // The voucher's status flag is written, and the working is said with the voucher.
    assert_eq!(
        reasons(&out, "kept from an import on 1 voucher(s)"),
        "not exported: CONSIGNEENAME"
    );
}
