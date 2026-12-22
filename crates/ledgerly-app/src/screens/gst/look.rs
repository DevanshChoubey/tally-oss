//! What the GST screen draws, as plain values the tests can read: the GSTR-3B table laid out as
//! the mock lays it out (`design/mock-v2/index.html:1679-1686`) and the words of the 2B and IMS
//! tab before anything is imported (index.html:1692).
//!
//! Every amount is one the engine's working already holds (rule C4). A mock row the engine has
//! no figure for, such as the credit accepted in IMS or the cash payable after set-off, is not
//! drawn; `design/PARITY-GAPS.md` lists them.

use ledgerly_api::{
    Gstr3bPayment, Gstr3bTaxAmounts, Gstr3bWorking, InterIntra, InterStateRecipient, ItcTable4,
    Rule86bException, Rule86bStatus, TaxableAgreement,
};
use ledgerly_core::Outcome;
use ledgerly_core::format::format_inr;
use ledgerly_core::{Paise, StateCode};

use crate::i18n::Tr;

/// The English words of the GSTR-3B table, its figure headings and its sources, with the key of
/// each one's translation. The words are the ones [`gstr3b_lines`] and [`GSTR3B_COLUMNS`] build
/// the table from; the form names and tax heads (IGST, CGST, SGST, Cess) stay in Latin letters.
const TABLE_WORDS: [(&str, &str); 39] = [
    ("Table", "gst.3b.table"),
    ("Taxable", "gst.3b.taxable"),
    ("3.1(a) Outward taxable supplies", "gst.3b.outward"),
    ("3.1(b) Zero rated (exports, SEZ)", "gst.3b.zero_rated"),
    ("3.1(c) Nil rated and exempted", "gst.3b.nil_exempt"),
    (
        "3.1(d) Inward supplies liable to reverse charge",
        "gst.3b.inward_rc",
    ),
    ("3.1(e) Non-GST outward supplies", "gst.3b.non_gst"),
    (
        "3.1.1(ii) Supplies on which the e-commerce operator pays the tax",
        "gst.3b.ecommerce_pays",
    ),
    (
        "3.2 Inter-State supplies to unregistered, composition and UIN holders",
        "gst.3b.inter_state",
    ),
    ("Unregistered persons", "gst.3b.to_unregistered"),
    ("Composition taxpayers", "gst.3b.to_composition"),
    ("UIN holders", "gst.3b.to_uin"),
    ("None in this period", "gst.3b.none"),
    (
        "5 Exempt, nil and non-GST inward supplies",
        "gst.3b.inward_exempt",
    ),
    (
        "Composition, exempt and nil rated, inter-State",
        "gst.3b.exempt_inter",
    ),
    (
        "Composition, exempt and nil rated, intra-State",
        "gst.3b.exempt_intra",
    ),
    ("Non-GST, inter-State", "gst.3b.non_gst_inter"),
    ("Non-GST, intra-State", "gst.3b.non_gst_intra"),
    ("Reverse charge, 4(A)(3)", "gst.3b.itc_rc"),
    ("4 Eligible ITC", "gst.3b.eligible_itc"),
    ("In your books", "gst.3b.in_books"),
    ("Blocked or ineligible, not claimed", "gst.3b.blocked"),
    (
        "4(B)(1) Reversed: s.17(5), rules 38, 42 and 43",
        "gst.3b.reversed",
    ),
    ("4(C) Net ITC, before 4(B)(2)", "gst.3b.net_itc"),
    (
        "4(B)(2) Reversed: Rule 37, 180 days unpaid",
        "gst.3b.reversed_rule37",
    ),
    ("4(C) Net ITC", "gst.3b.net_itc_after"),
    (
        "4(D)(2) Not available: time limit or place of supply",
        "gst.3b.ineligible_other",
    ),
    ("unpaid bills", "gst.3b.src_unpaid"),
    ("sales vouchers", "gst.3b.src_sales"),
    ("purchase vouchers", "gst.3b.src_purchase"),
    ("Credit ledger at the start of the month", "gst.3b.opening"),
    ("Credit ledger left after this set-off", "gst.3b.closing"),
    ("your answer", "gst.3b.src_answer"),
    ("From the return", "gst.figures.from_return"),
    ("Amount", "gst.figures.amount"),
    (
        "4(B)(2) Reversed: not received, supplier unpaid or other",
        "gst.3b.reversed_journal",
    ),
    ("4(A)(5) Reclaimed credit", "gst.3b.reclaimed_5"),
    ("4(D)(1) Reclaimed credit", "gst.3b.reclaimed_d1"),
    ("journals", "gst.3b.src_journals"),
];

/// A GSTR-3B table word in the words of `tr`. A word with no key in the table of words is shown
/// as it is, so a new table row is never blank.
#[must_use]
pub fn text_in(text: &str, tr: &Tr) -> String {
    TABLE_WORDS
        .iter()
        .find(|(en, _)| *en == text)
        .map_or_else(|| tr.lit(text), |(_, key)| tr.t(key))
}

/// The column headings of the GSTR-3B table. The mock has Table, Taxable, IGST, CGST and SGST;
/// Cess is added because the engine works it out and a figure is never dropped.
pub const GSTR3B_COLUMNS: [&str; 6] = ["Table", "Taxable", "IGST", "CGST", "SGST", "Cess"];

/// One line of the GSTR-3B table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line3b {
    /// A sub-heading across the table, such as "4 Eligible ITC" (the mock's `tr.sub`).
    Sub(&'static str),
    /// A sub-heading with a provenance chip after it (the mock's `tr.sub` with a `prov`).
    SubSourced {
        /// The heading.
        label: &'static str,
        /// Where the rows below come from.
        source: &'static str,
    },
    /// The closing line of the table, drawn bold (the mock's `tr.total`): a figure in the
    /// Taxable column and the four tax heads.
    Total {
        /// What the line is.
        label: &'static str,
        /// The figure in the Taxable column (here the four heads added).
        taxable: Paise,
        /// IGST, CGST, SGST and cess, in that order.
        tax: [Paise; 4],
    },
    /// A row of figures.
    Row {
        /// What the row is.
        label: &'static str,
        /// Where the figures come from, drawn as a provenance chip (the mock's `prov`).
        source: Option<&'static str>,
        /// Indented under the sub-heading above it (the mock's `ind1`).
        indent: bool,
        /// The taxable value, when the table has one.
        taxable: Option<Paise>,
        /// IGST, CGST, SGST and cess, in that order.
        tax: [Paise; 4],
    },
    /// A row with a value in the Taxable column and blank tax cells: tables 3.1(c) and 3.1(e),
    /// which the form fills with a value only (GSTN GSTR-3B manual,
    /// <https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>, read 2026-11-28).
    ValueOnly {
        /// What the row is.
        label: &'static str,
        /// Where the value comes from, drawn as a provenance chip.
        source: Option<&'static str>,
        /// The value.
        value: Paise,
    },
    /// Table 3.1(b), zero-rated supplies: a value, the integrated tax and cess paid on them, and
    /// blank CGST and SGST cells, since a zero-rated supply is inter-State (IGST Act s.7(5)(a) and
    /// (b), <https://cbic-gst.gov.in/hindi/IGST-bill-e.html>, read 2026-11-28).
    ZeroRated {
        /// What the row is.
        label: &'static str,
        /// Where the figures come from, drawn as a provenance chip.
        source: Option<&'static str>,
        /// The taxable value.
        value: Paise,
        /// The integrated tax paid (nil for a supply under bond or LUT).
        igst: Paise,
        /// The cess paid.
        cess: Paise,
    },
    /// A row of table 3.2: one recipient kind and place of supply, with the taxable value and
    /// the IGST (the form's only columns there, CBIC Circular 170/02/2022-GST para 3.2).
    Place {
        /// Who the supplies were made to, such as "Unregistered persons".
        recipient: &'static str,
        /// The place of supply, drawn as its code and name.
        place: StateCode,
        /// The taxable value.
        value: Paise,
        /// The integrated tax.
        igst: Paise,
    },
    /// An indented row with a value in the Taxable column and blank tax cells: the rows of
    /// table 5, which has values only.
    ValueIndented {
        /// What the row is.
        label: &'static str,
        /// The value.
        value: Paise,
    },
    /// An indented muted line saying a table has no rows, such as "None in this period".
    Empty(&'static str),
}

/// The words of a table 3.2 recipient kind.
fn recipient_words(r: InterStateRecipient) -> &'static str {
    match r {
        InterStateRecipient::Unregistered => "Unregistered persons",
        InterStateRecipient::Composition => "Composition taxpayers",
        InterStateRecipient::Uin => "UIN holders",
    }
}

/// The inter-State and intra-State rows of one row of table 5.
fn inter_intra(lines: &mut Vec<Line3b>, labels: [&'static str; 2], row: InterIntra) {
    lines.push(Line3b::ValueIndented {
        label: labels[0],
        value: row.inter_state,
    });
    lines.push(Line3b::ValueIndented {
        label: labels[1],
        value: row.intra_state,
    });
}

/// The four tax heads in the order of [`GSTR3B_COLUMNS`].
fn heads(t: Gstr3bTaxAmounts) -> [Paise; 4] {
    [t.integrated, t.central, t.state_ut, t.cess]
}

/// The GSTR-3B table for `w`, in the mock's order: tables 3.1(a), 3.1(b), 3.1(c), 3.1(d),
/// 3.1(e) and 3.2 (left out when the engine could not work it out),
/// then under "4 Eligible ITC" the reverse-charge credit (table 4(A)(3)), the credit in the books
/// (table 4(A)(5)), both with their ineligible credit, the credit reversed for good (4(B)(1)) and
/// the Rule 37 reversal 4(B)(2) when the engine worked it out and the net credit (4(C), before
/// 4(B)(2) when it did not), as CBIC Circular 170/02/2022-GST para 4.3 asks. When the
/// engine could not work table 4 out, the rows are the claimable credit in the books and the
/// credit not claimed, with no 4(A) numbers. Then table 5 with its two rows, each inter-State and intra-State. A reverse-charge table the engine could not work out (`Unsupported`) is left out; its reason is
/// a note under the table.
#[must_use]
pub fn gstr3b_lines(w: &Gstr3bWorking) -> Vec<Line3b> {
    let mut lines = vec![
        Line3b::Row {
            label: "3.1(a) Outward taxable supplies",
            source: Some("sales vouchers"),
            indent: false,
            taxable: Some(w.outward_taxable_value),
            tax: heads(w.outward_tax),
        },
        Line3b::ZeroRated {
            label: "3.1(b) Zero rated (exports, SEZ)",
            source: Some("sales vouchers"),
            value: w.zero_rated_value,
            igst: w.zero_rated_tax.integrated,
            cess: w.zero_rated_tax.cess,
        },
        Line3b::ValueOnly {
            label: "3.1(c) Nil rated and exempted",
            source: Some("sales vouchers"),
            value: w.outward_nil_exempt_value,
        },
    ];
    match &w.inward_reverse_charge {
        Outcome::Value(d) => lines.push(Line3b::Row {
            label: "3.1(d) Inward supplies liable to reverse charge",
            source: Some("purchase vouchers"),
            indent: false,
            taxable: Some(d.taxable_value),
            tax: heads(d.tax),
        }),
        Outcome::Unsupported(_) => {}
    }
    lines.push(Line3b::ValueOnly {
        label: "3.1(e) Non-GST outward supplies",
        source: Some("sales vouchers"),
        value: w.outward_non_gst_value,
    });
    table_3_1_1(&mut lines, w);
    table_3_2(&mut lines, w);
    lines.push(Line3b::Sub("4 Eligible ITC"));
    table_4(&mut lines, w);
    table_5(&mut lines, w);
    lines
}

/// Table 3.1.1(ii), only when the books have a sale through an operator that pays the tax; left
/// out when the engine could not work it out (its reason is a note under the table).
fn table_3_1_1(lines: &mut Vec<Line3b>, w: &Gstr3bWorking) {
    if let Outcome::Value(p) = &w.ecommerce_pays
        && !p.vouchers.is_empty()
    {
        lines.push(Line3b::Row {
            label: "3.1.1(ii) Supplies on which the e-commerce operator pays the tax",
            source: Some("sales vouchers"),
            indent: false,
            taxable: Some(p.taxable_value),
            tax: heads(p.tax),
        });
    }
}

/// Table 3.2, one row per recipient kind and place of supply; nothing when the engine could not
/// work it out (`Unsupported`).
fn table_3_2(lines: &mut Vec<Line3b>, w: &Gstr3bWorking) {
    match &w.inter_state_supplies {
        Outcome::Value(rows) => {
            lines.push(Line3b::SubSourced {
                label: "3.2 Inter-State supplies to unregistered, composition and UIN holders",
                source: "sales vouchers",
            });
            if rows.is_empty() {
                lines.push(Line3b::Empty("None in this period"));
            }
            lines.extend(rows.iter().map(|r| Line3b::Place {
                recipient: recipient_words(r.recipient),
                place: r.place_of_supply,
                value: r.taxable_value,
                igst: r.igst,
            }));
        }
        Outcome::Unsupported(_) => {}
    }
}

/// Table 4's rows (see [`gstr3b_lines`]).
fn table_4(lines: &mut Vec<Line3b>, w: &Gstr3bWorking) {
    let row =
        |label: &'static str, source: Option<&'static str>, t: Gstr3bTaxAmounts| Line3b::Row {
            label,
            source,
            indent: true,
            taxable: None,
            tax: heads(t),
        };
    let purchases = Some("purchase vouchers");
    match &w.itc_table_4 {
        Outcome::Value(t) => {
            lines.extend([
                row("Reverse charge, 4(A)(3)", purchases, t.reverse_charge),
                row(BOOKS_ROW, purchases, t.all_other),
                row(
                    "4(B)(1) Reversed: s.17(5), rules 38, 42 and 43",
                    purchases,
                    t.reversed_permanently,
                ),
            ]);
            lines.extend(adjustment_rows(t, &row));
            lines.extend(rule_37_rows(t, &row));
            // 4(D)(2) comes after 4(C), and only when the books have such credit
            if t.ineligible_other != Gstr3bTaxAmounts::default() {
                lines.push(row(
                    "4(D)(2) Not available: time limit or place of supply",
                    purchases,
                    t.ineligible_other,
                ));
            }
        }
        // "In your books" is 4(A)(5) in both cases: the credit before any reversal.
        Outcome::Unsupported(_) => lines.extend([
            row(BOOKS_ROW, purchases, w.itc_available_all_other),
            row(
                "Blocked or ineligible, not claimed",
                None,
                w.itc_not_claimable,
            ),
        ]),
    }
}

/// The rows for credit reversed and reclaimed by journals (round s93): 4(B)(2) from the reversals
/// dated in the period, and the reclaims in 4(A)(5) and again in 4(D)(1). No row while there is
/// none.
fn adjustment_rows(
    t: &ItcTable4,
    row: &dyn Fn(&'static str, Option<&'static str>, Gstr3bTaxAmounts) -> Line3b,
) -> Vec<Line3b> {
    let journals = Some("journals");
    let mut rows = Vec::new();
    if t.reclaimed != Gstr3bTaxAmounts::default() {
        rows.push(row("4(A)(5) Reclaimed credit", journals, t.reclaimed));
        rows.push(row("4(D)(1) Reclaimed credit", journals, t.reclaimed));
    }
    if t.reversed_other != Gstr3bTaxAmounts::default() {
        rows.push(row(
            "4(B)(2) Reversed: not received, supplier unpaid or other",
            journals,
            t.reversed_other,
        ));
    }
    rows
}

/// The rows after 4(B)(1): the Rule 37 reversal 4(B)(2) and 4(C) after it when the engine worked
/// them out, else 4(C) before 4(B)(2) (round s73). The Rule 37 reclaim is a note under the table,
/// not a row: Rule 37(2) names no return. A reclaim entered by journal is in
/// [`adjustment_rows`].
fn rule_37_rows(
    t: &ItcTable4,
    row: &dyn Fn(&'static str, Option<&'static str>, Gstr3bTaxAmounts) -> Line3b,
) -> Vec<Line3b> {
    let before = row("4(C) Net ITC, before 4(B)(2)", None, t.net_before_4b2);
    let Outcome::Value(reversed) = &t.reversed_rule_37 else {
        return vec![before];
    };
    let reversed_row = row(
        "4(B)(2) Reversed: Rule 37, 180 days unpaid",
        Some("unpaid bills"),
        *reversed,
    );
    match t.net() {
        Ok(Outcome::Value(net)) => vec![reversed_row, row("4(C) Net ITC", None, net)],
        Ok(Outcome::Unsupported(_)) | Err(_) => vec![reversed_row, before],
    }
}

/// Table 5, its two rows each inter-State and intra-State.
fn table_5(lines: &mut Vec<Line3b>, w: &Gstr3bWorking) {
    lines.push(Line3b::SubSourced {
        label: "5 Exempt, nil and non-GST inward supplies",
        source: "purchase vouchers",
    });
    inter_intra(
        lines,
        [
            "Composition, exempt and nil rated, inter-State",
            "Composition, exempt and nil rated, intra-State",
        ],
        w.inward_exempt.exempt_nil_composition,
    );
    inter_intra(
        lines,
        ["Non-GST, inter-State", "Non-GST, intra-State"],
        w.inward_exempt.non_gst,
    );
}

/// The label of the row with the credit ledger's opening balance the user typed (round s70).
const OPENING_ROW: &str = "Credit ledger at the start of the month";

/// The label of the row with the balance the set-off leaves in the credit ledger (round s70).
const CLOSING_ROW: &str = "Credit ledger left after this set-off";

/// The label of the 4(A)(5) row, after which the IMS rows go.
const BOOKS_ROW: &str = "In your books";

/// The table with the payment of tax (table 6.1) the engine worked out: under "4 Eligible ITC"
/// the credit accepted in IMS and the credit with no action yet (shown apart, not used), then
/// "6.1 Payment of tax" with what is left after the accepted and reverse-charge (4(A)(3)) credit,
/// the reverse-charge tax of 3.1(d) (cash only) and the cash payable, both rows added. When
/// the engine has no payment (`Unsupported`), the table is the working's own rows alone; the
/// reason is [`payment_note`].
#[must_use]
pub fn gstr3b_lines_with_payment(
    w: &Gstr3bWorking,
    payment: &Outcome<Gstr3bPayment>,
) -> Vec<Line3b> {
    let mut lines = gstr3b_lines(w);
    let Outcome::Value(p) = payment else {
        return lines;
    };
    let ind =
        |label: &'static str, source: Option<&'static str>, t: Gstr3bTaxAmounts| Line3b::Row {
            label,
            source,
            indent: true,
            taxable: None,
            tax: heads(t),
        };
    // After "In your books", before 4(B)(1) or the blocked row.
    let after_books = lines
        .iter()
        .position(|l| matches!(l, Line3b::Row { label, .. } if *label == BOOKS_ROW))
        .map_or(lines.len(), |i| i + 1);
    lines.insert(
        after_books,
        ind("Accepted in IMS", Some("your actions"), p.credit_accepted),
    );
    lines.insert(
        after_books + 1,
        ind(
            "No action yet: deemed accepted when 2B is generated",
            None,
            p.credit_no_action,
        ),
    );
    lines.push(Line3b::SubSourced {
        label: "6.1 Payment of tax",
        source: "engine set-off",
    });
    // Round s70: the ledger's opening balance the user typed, and what the set-off leaves of it.
    if let Some(opening) = p.opening_credit {
        lines.push(ind(OPENING_ROW, Some("your answer"), opening));
    }
    lines.push(ind(
        "Left after using accepted and reverse-charge credit",
        None,
        p.set_off.left_to_pay,
    ));
    if let Some(closing) = p.credit_closing {
        lines.push(ind(CLOSING_ROW, None, closing));
    }
    // Round s66: the 3.1(d) tax is paid in cash only (s.49(4) with s.2(82)), its own row.
    lines.push(ind(
        "Reverse charge 3.1(d), in cash only",
        Some("purchase vouchers"),
        p.reverse_charge_cash,
    ));
    // The cash total is every head of both rows added; an overflow leaves the line out (no
    // wrong number).
    let by_head = sum_heads(p.set_off.cash_payable, p.reverse_charge_cash);
    if let (Ok(total), Some(by_head)) = (p.cash_total(), by_head) {
        lines.push(Line3b::Total {
            label: "Payable in cash, rounded to rupees",
            taxable: total,
            tax: heads(by_head),
        });
    }
    lines
}

/// The heads of `a` and `b` added, `None` on overflow.
fn sum_heads(a: Gstr3bTaxAmounts, b: Gstr3bTaxAmounts) -> Option<Gstr3bTaxAmounts> {
    Some(Gstr3bTaxAmounts {
        integrated: a.integrated.checked_add(b.integrated).ok()?,
        central: a.central.checked_add(b.central).ok()?,
        state_ut: a.state_ut.checked_add(b.state_ut).ok()?,
        cess: a.cess.checked_add(b.cess).ok()?,
    })
}

/// The line under the table when the engine has no payment of tax to show, `None` when it has.
#[must_use]
pub fn payment_note(payment: &Outcome<Gstr3bPayment>) -> Option<String> {
    match payment {
        Outcome::Value(_) => None,
        Outcome::Unsupported(u) => Some(format!(
            "Payment of tax not worked out: {}: {}.",
            u.what,
            crate::i18n::unstopped(&u.reason)
        )),
    }
}

/// The line saying the payment's credit is before any Rule 37 reversal, `None` when the engine
/// worked table 4(B)(2) out and took it off.
#[must_use]
pub fn rule_37_payment_line(working: &Gstr3bWorking, tr: &Tr) -> Option<String> {
    match &working.itc_table_4 {
        Outcome::Value(ItcTable4 {
            reversed_rule_37: Outcome::Value(_),
            ..
        }) => None,
        Outcome::Value(_) | Outcome::Unsupported(_) => Some(tr.t("gst.3b.before_rule37")),
    }
}

/// The line saying how Rule 86B stood for the month, `None` when the rule did not apply (the
/// period is before it began, or the month's taxable sales are not over fifty lakh rupees).
#[must_use]
pub fn rule_86b_line(status: Rule86bStatus, tr: &Tr) -> Option<String> {
    match status {
        Rule86bStatus::NotInForce | Rule86bStatus::TurnoverNotOverLimit => None,
        Rule86bStatus::CreditUseWithinNinetyNinePercent => Some(tr.t("gst.3b.r86b.within")),
        Rule86bStatus::Exempt(exception) => Some(tr.tf(
            "gst.3b.r86b.exempt",
            &[("why", &tr.t(exception_key(exception)))],
        )),
        Rule86bStatus::Capped => Some(tr.t("gst.3b.r86b.capped")),
    }
}

/// The key of the words naming the exception that took Rule 86B off a month.
fn exception_key(exception: Rule86bException) -> &'static str {
    match exception {
        Rule86bException::IncomeTaxPaid => "gst.3b.r86b.why_a",
        Rule86bException::RefundClauseI => "gst.3b.r86b.why_b",
        Rule86bException::RefundClauseIi => "gst.3b.r86b.why_c",
        Rule86bException::CashPaidOverOnePercent => "gst.3b.r86b.why_d",
        Rule86bException::PublicBody => "gst.3b.r86b.why_e",
        Rule86bException::RemovedByCommissioner => "gst.3b.r86b.why_order",
    }
}

/// The line that says which key opens the payment answers, when the engine refused the payment
/// because an answer to Rule 86B is missing; `None` for any other refusal or a payment.
#[must_use]
pub fn payment_answer_hint(payment: &Outcome<Gstr3bPayment>, tr: &Tr) -> Option<String> {
    match payment {
        Outcome::Value(_) => None,
        Outcome::Unsupported(u) => (u.what.contains("Rule 86B")
            && u.reason.contains("not answered"))
        .then(|| tr.t("gst.3b.answers_hint")),
    }
}

/// The month word of a period label such as `November 2026`.
#[must_use]
pub fn month_word(period_label: &str) -> &str {
    period_label
        .split_whitespace()
        .next()
        .unwrap_or(period_label)
}

/// The title and sentence of the 2B and IMS tab when no 2B file has been imported for
/// `period_label` (the mock's `recon-empty`, index.html:1692). The mock's "Drop it here" is
/// left out: the screen takes no dropped files.
#[must_use]
pub fn recon_empty(period_label: &str) -> (String, String) {
    let month = month_word(period_label);
    (
        format!("No 2B file for {month} yet"),
        format!(
            "On the GST portal, open Returns, then GSTR-2B, choose {period_label} and download \
             the JSON. Press Ctrl+O to choose it. The engine matches it to your purchase \
             vouchers; nothing is sent anywhere."
        ),
    )
}

/// The words of the lock bar of a period whose GSTR-3B was marked filed (the mock's
/// `recon-locked`, index.html:1702): the bold lead and the rest. The mock's closing sentence
/// about an amendment in a later month is left out: no published GST source for it was found.
#[must_use]
pub fn lock_words(period_label: &str, filed_on: &str) -> (String, String) {
    let month = month_word(period_label);
    (
        format!("{month} is final."),
        format!(
            "You marked GSTR-3B for {month} filed on {filed_on}, so these IMS actions are read-only."
        ),
    )
}

/// The first line of the refusal note for a 2B file the engine did not take.
#[must_use]
pub fn import_refusal(reason: &str) -> String {
    format!("Not imported: {}.", crate::i18n::unstopped(reason))
}

/// The line under the GSTR-1 section table (the mock's "Taxable value agrees with GSTR-3B table
/// 3.1(a): ..."), from the engine's comparison. When the two figures differ it says both and never
/// says they agree.
#[must_use]
pub fn agreement_text(a: &TaxableAgreement) -> String {
    if a.agrees() {
        crate::i18n::tf("gst.agreement.agrees", &[("amount", &format_inr(a.gstr1))])
    } else {
        crate::i18n::tf(
            "gst.agreement.differs",
            &[
                ("gstr1", &format_inr(a.gstr1)),
                ("gstr3b", &format_inr(a.gstr3b)),
            ],
        )
    }
}

/// The note under the 2B and IMS tab's decisions (the mock's 2B side note). The last sentence is
/// GSTN's rule: a record with no IMS action is deemed accepted when GSTR-2B is generated (IMS FAQ
/// 10, <https://tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm>, read 2026-12-06).
pub const IMS_NOTE: &str = "IMS actions are yours. Ledgerly records them and lists them for you to \
                            apply on the portal. A record with no action by 2B generation is \
                            deemed accepted.";
