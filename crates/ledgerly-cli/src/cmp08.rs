//! `ledgerly export cmp08`: the CMP-08 working of a quarter as tab-separated text (round s23).

use ledgerly_api::{Cmp08Amounts, Cmp08Working};
use ledgerly_core::{Outcome, Paise};

/// The working as `row<TAB>column<TAB>rupees` lines, then the due date. A row the engine did not
/// work out is a `#` line with the reason, never a figure.
pub(crate) fn cmp08_text(w: &Cmp08Working) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut skipped = Vec::new();
    let mut line = |row: &str, column: &str, amount: Paise| {
        let _ = writeln!(out, "{row}\t{column}\t{}", amount.to_rupees());
    };
    let amounts = |line: &mut dyn FnMut(&str, &str, Paise), row: &str, a: &Cmp08Amounts| {
        line(row, "value", a.value);
        line(row, "integrated tax", a.integrated);
        line(row, "central tax", a.central);
        line(row, "state/UT tax", a.state_ut);
        line(row, "cess", a.cess);
    };
    match &w.outward {
        Outcome::Value(r) => {
            line("1", "value", r.value);
            line("1", "integrated tax", r.integrated);
            for (column, o) in [
                ("central tax", &r.central),
                ("state/UT tax", &r.state_ut),
                ("cess", &r.cess),
            ] {
                match o {
                    Outcome::Value(p) => line("1", column, *p),
                    Outcome::Unsupported(u) => skipped.push(format!(
                        "# 1 {column} not worked out: {}: {}",
                        u.what, u.reason
                    )),
                }
            }
        }
        Outcome::Unsupported(u) => {
            skipped.push(format!("# 1 not worked out: {}: {}", u.what, u.reason));
        }
    }
    for (row, o) in [("1(a)", &w.services), ("1(b)", &w.services_eco)] {
        match o {
            None => {}
            Some(Outcome::Value(a)) => amounts(&mut line, row, a),
            Some(Outcome::Unsupported(u)) => {
                skipped.push(format!("# {row} not worked out: {}: {}", u.what, u.reason));
            }
        }
    }
    for (row, o) in [("2", &w.inward_reverse_charge), ("3", &w.tax_payable)] {
        match o {
            Outcome::Value(a) => amounts(&mut line, row, a),
            Outcome::Unsupported(u) => {
                skipped.push(format!("# {row} not worked out: {}: {}", u.what, u.reason));
            }
        }
    }
    match &w.due {
        Outcome::Value(d) => {
            let _ = writeln!(out, "due\t\t{d}");
        }
        Outcome::Unsupported(u) => {
            skipped.push(format!(
                "# due date not worked out: {}: {}",
                u.what, u.reason
            ));
        }
    }
    skipped.push(
        "# rows 4 (interest) and 5 (tax and interest paid) are not in this working: the books record neither".to_owned(),
    );
    for s in skipped {
        out.push_str(&s);
        out.push('\n');
    }
    out
}
