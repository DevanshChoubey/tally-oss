//! `ledgerly export rule42`: the Rule 42 working of a tax period, or of the financial year with
//! `--year`, as tab-separated text (round s95): step, tax head, amount in rupees. The figures are
//! the engine's ([`ledgerly_api::Api::rule42_month`], [`ledgerly_api::Api::rule42_year`]), the
//! same as the Rule 42 screen shows. A working the engine cannot give is an error line, never a
//! figure. Not a filing format.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::Args;
use ledgerly_api::{Gstr3bTaxAmounts, Rule42Month, Rule42Note, Rule42Year};
use ledgerly_core::{FinancialYear, Gstin, Outcome, Paise, Period};

/// Arguments of `export rule42`.
#[derive(Debug, Args)]
pub(crate) struct Rule42Args {
    /// The company file.
    file: PathBuf,
    /// GSTIN of the taxpayer.
    #[arg(long)]
    gstin: String,
    /// First day of the tax period (YYYY-MM-DD); with `--year`, any day of the financial year.
    #[arg(long)]
    from: String,
    /// Last day of the tax period (YYYY-MM-DD); not read with `--year`.
    #[arg(long)]
    to: String,
    /// Work out Rule 42(2) for the financial year that holds `--from`, not one period.
    #[arg(long)]
    year: bool,
    /// Write the text to this file (atomically) instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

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
fn note_line(n: Rule42Note) -> String {
    let text = match n {
        Rule42Note::NothingMarked => {
            "no credit is marked as used for one purpose only: all credit except blocked credit is common credit, and capital goods credit is not set apart".to_owned()
        }
        Rule42Note::ExclusiveCreditLeftOut => {
            "credit marked as T1 or T2 is left out of C1 but is not in the amount to reverse".to_owned()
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
    };
    format!("# {text}\n")
}

/// The month's working as text.
pub(crate) fn month_text(m: &Rule42Month) -> String {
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
    heads(&mut out, "to reverse D1+D2", m.steps.reversal);
    heads(&mut out, "reversed by journals", m.entered);
    heads(&mut out, "still to reverse", m.still_to_enter);
    heads(&mut out, "reversed above the working", m.entered_over);
    for n in &m.notes {
        out.push_str(&note_line(*n));
    }
    out
}

/// The year's working as text.
pub(crate) fn year_text(y: &Rule42Year) -> String {
    let mut out = String::new();
    let c = &y.annual.final_credit;
    line(
        &mut out,
        "E exempt supplies",
        "value",
        y.inputs.exempt_turnover,
    );
    line(
        &mut out,
        "F total turnover",
        "value",
        y.inputs.total_turnover,
    );
    heads(&mut out, "T", y.inputs.total);
    heads(&mut out, "T1", y.inputs.non_business);
    heads(&mut out, "T2", y.inputs.exempt);
    heads(&mut out, "T3", y.inputs.blocked);
    heads(&mut out, "T4", y.inputs.taxable_only);
    heads(&mut out, "C1", c.c1);
    heads(&mut out, "C2", c.c2);
    heads(&mut out, "D1", c.d1);
    heads(&mut out, "D2", c.d2);
    heads(&mut out, "C3", c.c3);
    heads(&mut out, "final D1+D2", c.reversal);
    heads(
        &mut out,
        "reversed by journals in the months",
        y.reversed_in_months,
    );
    heads(&mut out, "more to reverse", y.annual.additional_reversal);
    heads(&mut out, "too much reversed", y.annual.credit_to_reclaim);
    heads(&mut out, "entered as more reversed", y.entered_additional);
    heads(&mut out, "entered as claimed again", y.entered_reclaim);
    heads(&mut out, "still to reverse", y.additional_left);
    heads(&mut out, "still to claim again", y.reclaim_left);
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
    for n in &y.notes {
        out.push_str(&note_line(*n));
    }
    out
}

/// Runs `export rule42`.
pub(crate) fn run(args: &Rule42Args) -> anyhow::Result<ExitCode> {
    let gstin = Gstin::parse(&args.gstin)
        .map_err(|e| anyhow!("the GSTIN is not valid ({e}); check it against the GSTIN card"))?;
    let from = crate::parse_date("--from", &args.from)?;
    let api = crate::open_company(&args.file)?;
    let outcome = if args.year {
        let fy = FinancialYear::containing(from)
            .map_err(|e| anyhow!("--from is outside the supported calendar ({e})"))?;
        api.rule42_year(&gstin, fy)
            .context("the Rule 42 working failed")?
            .map(|y| year_text(&y))
    } else {
        let period = Period::new(from, crate::parse_date("--to", &args.to)?)
            .map_err(|e| anyhow!("the period is not valid ({e}); --from must not be after --to"))?;
        api.rule42_month(&gstin, period)
            .context("the Rule 42 working failed")?
            .map(|m| month_text(&m))
    };
    match outcome {
        Outcome::Value(text) => {
            match &args.out {
                Some(path) => crate::write_atomic(path, text.as_bytes())?,
                None => print!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Ok(ExitCode::from(crate::EXIT_COULD_NOT_RUN))
        }
    }
}
