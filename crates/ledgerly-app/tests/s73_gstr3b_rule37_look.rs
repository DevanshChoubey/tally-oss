//! S73: the GSTR-3B table's rows for table 4(B)(2), the Rule 37 reversal of the return, and for
//! 4(C) after it (`look::gstr3b_lines`). The screen computes nothing: each figure is the engine's
//! `ItcTable4` field; which row follows 4(B)(1) is the engine's `Outcome`.
//!
//! Provenance: derived. CBIC Circular 170/02/2022-GST para 4.3 C (read 2026-12-20,
//! gstcouncil.gov.in) puts the reversal "on account of rule 37 of CGST Rules (non-payment of
//! consideration to supplier within 180 days)" in Table 4(B)(2), and para 4.3 D has 4(C) =
//! 4(A) - 4(B). With 4(A)(5) of 10,000.00 IGST and nothing in 4(B)(1), 4(B)(2) of 3,000.00 gives
//! 4(C) of 7,000.00. The mock rows are those of `gst.gstr3b-rule37` and `gst.gstr3b-rule37-refused`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{
    Gstr3bTaxAmounts, Gstr3bWorking, InterIntra, InterStateRecipient, InterStateSupply,
    InwardExemptSupplies, InwardReverseCharge, ItcReverseCharge, ItcTable4,
};
use ledgerly_app::screens::gst::look::{self, Line3b};
use ledgerly_core::{Gstin, Outcome, Paise, Period, StateCode, gstin_check_character};
use time::macros::date;

fn gstin() -> Gstin {
    let first14 = "27ABCDE1234F1Z";
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn tax(i: i64, c: i64, s: i64, cess: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(i),
        central: Paise::new(c),
        state_ut: Paise::new(s),
        cess: Paise::new(cess),
    }
}

fn working_with_every_row() -> Gstr3bWorking {
    Gstr3bWorking {
        gstin: gstin(),
        period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
        pack_version: "2026.1".to_owned(),
        outward_taxable_value: Paise::new(15_000_000),
        outward_tax: tax(900_000, 450_000, 450_000, 0),
        outward_vouchers: Vec::new(),
        itc_all_other: tax(2_952_000, 0, 0, 1_000),
        itc_vouchers: Vec::new(),
        itc_not_claimable: tax(0, 9_000, 9_000, 0),
        itc_permanent_reversal: tax(0, 9_000, 9_000, 0),
        itc_available_all_other: tax(2_952_000, 9_000, 9_000, 1_000),
        itc_table_4: Outcome::Value(ItcTable4 {
            reverse_charge: tax(0, 45_000, 45_000, 0),
            all_other: tax(2_952_000, 9_000, 9_000, 1_000),
            reversed_permanently: tax(0, 9_000, 9_000, 0),
            net_before_4b2: tax(2_952_000, 45_000, 45_000, 1_000),
            reversed_other: Gstr3bTaxAmounts::default(),
            reclaimed: Gstr3bTaxAmounts::default(),
            ineligible_other: Gstr3bTaxAmounts::default(),
            reversed_rule_37: refused(),
            reclaimable: refused(),
        }),
        outward_nil_exempt_value: Paise::new(40_000),
        outward_non_gst_value: Paise::new(70_000),
        other_outward_vouchers: vec![],
        zero_rated_value: Paise::new(200_000),
        zero_rated_tax: tax(18_000, 0, 0, 500),
        zero_rated_vouchers: vec![],
        inter_state_supplies: Outcome::Value(vec![InterStateSupply {
            recipient: InterStateRecipient::Unregistered,
            place_of_supply: StateCode::new(24).unwrap(),
            taxable_value: Paise::new(30_000),
            igst: Paise::new(5_400),
        }]),
        inward_exempt: InwardExemptSupplies {
            exempt_nil_composition: InterIntra {
                inter_state: Paise::new(1_000),
                intra_state: Paise::new(2_000),
            },
            non_gst: InterIntra {
                inter_state: Paise::new(3_000),
                intra_state: Paise::new(4_000),
            },
        },
        reverse_charge_purchases: Vec::new(),
        inward_reverse_charge: Outcome::Value(InwardReverseCharge {
            taxable_value: Paise::new(500_000),
            tax: tax(0, 45_000, 45_000, 0),
            ..InwardReverseCharge::default()
        }),
        itc_reverse_charge: Outcome::Value(ItcReverseCharge {
            itc: tax(0, 45_000, 45_000, 0),
            ..ItcReverseCharge::default()
        }),
        ecommerce_pays: Outcome::Value(ledgerly_api::EcommercePays::default()),
        comparison: None,
    }
}

fn refused<T>() -> Outcome<T> {
    Outcome::unsupported("GSTR-3B table 4(B)(2)", "test")
}

/// The rows of table 4 after its "4 Eligible ITC" heading and before table 5.
fn table_4_lines(w: &Gstr3bWorking) -> Vec<Line3b> {
    look::gstr3b_lines(w)
        .into_iter()
        .skip_while(|l| *l != Line3b::Sub("4 Eligible ITC"))
        .skip(1)
        .take_while(|l| !matches!(l, Line3b::SubSourced { .. }))
        .collect()
}

fn row(label: &'static str, source: Option<&'static str>, t: Gstr3bTaxAmounts) -> Line3b {
    Line3b::Row {
        label,
        source,
        indent: true,
        taxable: None,
        tax: [t.integrated, t.central, t.state_ut, t.cess],
    }
}

fn with_table_4(reversed: Outcome<Gstr3bTaxAmounts>) -> Gstr3bWorking {
    let mut w = working_with_every_row();
    w.itc_table_4 = Outcome::Value(ItcTable4 {
        reverse_charge: Gstr3bTaxAmounts::default(),
        all_other: tax(1_000_000, 0, 0, 0),
        reversed_permanently: Gstr3bTaxAmounts::default(),
        net_before_4b2: tax(1_000_000, 0, 0, 0),
        reversed_other: Gstr3bTaxAmounts::default(),
        reclaimed: Gstr3bTaxAmounts::default(),
        ineligible_other: Gstr3bTaxAmounts::default(),
        reversed_rule_37: reversed,
        reclaimable: refused(),
    });
    w
}

#[test]
fn a_worked_out_reversal_is_a_row_and_4c_follows_it() {
    let rows = table_4_lines(&with_table_4(Outcome::Value(tax(300_000, 0, 0, 0))));
    assert_eq!(
        rows,
        vec![
            row(
                "Reverse charge, 4(A)(3)",
                Some("purchase vouchers"),
                tax(0, 0, 0, 0)
            ),
            row(
                "In your books",
                Some("purchase vouchers"),
                tax(1_000_000, 0, 0, 0)
            ),
            row(
                "4(B)(1) Reversed: s.17(5), rules 38, 42 and 43",
                Some("purchase vouchers"),
                tax(0, 0, 0, 0)
            ),
            row(
                "4(B)(2) Reversed: Rule 37, 180 days unpaid",
                Some("unpaid bills"),
                tax(300_000, 0, 0, 0)
            ),
            row("4(C) Net ITC", None, tax(700_000, 0, 0, 0)),
        ]
    );
}

#[test]
fn a_reversal_over_the_credit_leaves_4c_before_it() {
    // 4(B)(2) of 12,000.00 is more than the 10,000.00 of 4(A): 4(C) after it is not worked out.
    let rows = table_4_lines(&with_table_4(Outcome::Value(tax(1_200_000, 0, 0, 0))));
    assert_eq!(
        rows.last(),
        Some(&row(
            "4(C) Net ITC, before 4(B)(2)",
            None,
            tax(1_000_000, 0, 0, 0)
        ))
    );
    assert!(rows.contains(&row(
        "4(B)(2) Reversed: Rule 37, 180 days unpaid",
        Some("unpaid bills"),
        tax(1_200_000, 0, 0, 0)
    )));
}

#[test]
fn a_reversal_not_worked_out_has_no_row_and_4c_stays_before_it() {
    let rows = table_4_lines(&with_table_4(refused()));
    assert!(
        rows.iter()
            .all(|l| !matches!(l, Line3b::Row { label, .. } if label.starts_with("4(B)(2)"))),
        "{rows:?}"
    );
    assert_eq!(
        rows.last(),
        Some(&row(
            "4(C) Net ITC, before 4(B)(2)",
            None,
            tax(1_000_000, 0, 0, 0)
        ))
    );
}

#[test]
fn the_payment_says_when_its_credit_is_before_the_reversal() {
    // The engine takes 4(B)(2) off the credit only when it is worked out
    // (`Api::gstr3b_payment`, credit_for_set_off), so the payment says so when it is not.
    let tr = ledgerly_app::i18n::Tr::default();
    let refused = look::rule_37_payment_line(&with_table_4(refused()), &tr).unwrap();
    assert!(refused.contains("before any Rule 37 reversal"), "{refused}");
    let given = with_table_4(Outcome::Value(tax(300_000, 0, 0, 0)));
    assert_eq!(look::rule_37_payment_line(&given, &tr), None);
}
