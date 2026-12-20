//! The Rule 42 working of a tax period or a financial year as plain text (round s95): step, tax
//! head, amount in rupees, tab-separated, with the notes as `#` lines. The screen's Ctrl+E and
//! `ledgerly export rule42` both write it, so they agree. Every figure is the engine's
//! ([`crate::rule42_report`]). Not a filing format.

use std::fmt::Write as _;

use ledgerly_core::Paise;

use crate::gstr3b::Gstr3bTaxAmounts;
use crate::rule42_report::{Rule42Month, Rule42Note, Rule42Year};

fn line(out: &mut String, step: &str, column: &str, amount: Paise) {
    let _ = writeln!(out, "{step}\t{column}\t{}", amount.to_rupees());
}

fn heads(out: &mut String, step: &str, a: Gstr3bTaxAmounts) {
    line(out, step, "integrated tax", a.integrated);
    line(out, step, "central tax", a.central);
    line(out, step, "state/UT tax", a.state_ut);
    line(out, step, "cess", a.cess);
}

/// The words of a note, as a `#` line.
fn note_line(n: &Rule42Note, left_out: &[ledgerly_core::Period]) -> String {
    let text = match n {
        Rule42Note::NothingMarked => {
            "no credit is marked as used for one purpose only: all credit except blocked credit is common credit, and capital goods credit is not set apart".to_owned()
        }
        Rule42Note::ExclusiveCreditReversed => {
            "credit marked as T1 or T2 is out of C1 and is reversed in full, with D1 and D2".to_owned()
        }
        Rule42Note::EarlierTurnover(p) => format!(
            "no turnover in the period: E and F are those of the last period with turnover, {} to {}",
            p.from(),
            p.to()
        ),
        Rule42Note::NoExemptSupply => "no exempt supply in the period".to_owned(),
        Rule42Note::NothingToReverse => "nothing to reverse".to_owned(),
        Rule42Note::SpecialSuppliesNotSeparated => {
            "sales of land, buildings and securities, and construction services under para 5(b) of Schedule II, are not told apart".to_owned()
        }
        Rule42Note::YearNotOver => {
            "the year has not ended: these figures are so far, and nothing is to be entered for the year yet".to_owned()
        }
        Rule42Note::PeriodsLeftOut => {
            let periods: Vec<String> = left_out
                .iter()
                .map(|p| format!("{} to {}", p.from(), p.to()))
                .collect();
            format!(
                "left out, as they end before the registration takes effect or the books begin: {}",
                periods.join("; ")
            )
        }
    };
    format!("# {text}\n")
}

/// The month's working as text.
#[must_use]
pub fn rule42_month_text(m: &Rule42Month) -> String {
    let mut out = String::new();
    line(&mut out, "E exempt supplies", "value", m.exempt_turnover);
    line(&mut out, "F total turnover", "value", m.total_turnover);
    heads(&mut out, "T", m.total);
    heads(&mut out, "T1", m.marks.non_business);
    heads(&mut out, "T2", m.marks.exempt_only);
    heads(&mut out, "T3", m.blocked);
    heads(&mut out, "T4", m.marks.taxable_only);
    heads(&mut out, "C1", m.steps.c1);
    heads(&mut out, "C2", m.steps.c2);
    heads(&mut out, "D1", m.steps.d1);
    heads(&mut out, "D2", m.steps.d2);
    heads(&mut out, "C3", m.steps.c3);
    heads(&mut out, "to reverse T1+T2+D1+D2", m.to_reverse);
    heads(&mut out, "reversed by journals", m.entered);
    heads(&mut out, "still to reverse", m.still_to_enter);
    heads(&mut out, "reversed above the working", m.entered_over);
    for n in &m.notes {
        out.push_str(&note_line(n, &[]));
    }
    out
}

/// The year's figures down to the final reversal, as text.
fn year_steps(out: &mut String, y: &Rule42Year) {
    let c = &y.annual.final_credit;
    line(out, "E exempt supplies", "value", y.inputs.exempt_turnover);
    line(out, "F total turnover", "value", y.inputs.total_turnover);
    heads(out, "T", y.inputs.total);
    heads(out, "T1", y.inputs.non_business);
    heads(out, "T2", y.inputs.exempt);
    heads(out, "T3", y.inputs.blocked);
    heads(out, "T4", y.inputs.taxable_only);
    heads(out, "C1", c.c1);
    heads(out, "C2", c.c2);
    heads(out, "D1", c.d1);
    heads(out, "D2", c.d2);
    heads(out, "C3", c.c3);
    heads(out, "final D1+D2", c.reversal);
}

/// The year's working as text.
#[must_use]
pub fn rule42_year_text(y: &Rule42Year) -> String {
    let mut out = String::new();
    year_steps(&mut out, y);
    heads(
        &mut out,
        "reversed by journals in the months",
        y.reversed_in_months,
    );
    heads(&mut out, "T1+T2 to reverse", y.exclusive_credit);
    heads(&mut out, "T1+T2 not yet reversed", y.exclusive_left);
    heads(
        &mut out,
        "compared with final D1+D2",
        y.annual.monthly_reversals,
    );
    if y.in_progress {
        out.push_str(&note_line(&Rule42Note::YearNotOver, &[]));
    } else {
        heads(&mut out, "more to reverse", y.annual.additional_reversal);
        heads(&mut out, "too much reversed", y.annual.credit_to_reclaim);
        heads(&mut out, "entered as more reversed", y.entered_additional);
        heads(&mut out, "entered as claimed again", y.entered_reclaim);
        heads(&mut out, "still to reverse", y.additional_left);
        heads(&mut out, "still to claim again", y.reclaim_left);
        heads(&mut out, "reversed above the extra", y.additional_over);
        heads(&mut out, "claimed above the difference", y.reclaim_over);
        let _ = writeln!(
            out,
            "# enter the difference in a journal dated on or before {}",
            y.annual.last_return_period.to()
        );
        if let Some(from) = y.annual.interest_from {
            let _ = writeln!(
                out,
                "# interest is due on the extra reversal from {from} to the day of payment; the amount is not worked out"
            );
        }
    }
    for n in &y.notes {
        if *n != Rule42Note::YearNotOver {
            out.push_str(&note_line(n, &y.left_out));
        }
    }
    out
}
