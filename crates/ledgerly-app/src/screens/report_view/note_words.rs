//! The notes under a report in the language chosen (round s110).
//!
//! The reports write their notes in English, some with a date or a name in them. A note without
//! one is looked up as it is; one with a value is told by the words around it. A note this does
//! not know is shown as the report wrote it.

/// The words around the value of a note, and the string that says the same.
const PATTERNS: [(&[&str], &[&str], &str); 17] = [
    (
        &[
            "Ageing counts whole days from the bill date to ",
            "; a bill of that date is 0 days old.",
        ],
        &["date"],
        "s111.say.ageing_bill",
    ),
    (
        &["Scenario: Actual plus the provisional vouchers of ", "."],
        &["names"],
        "s111.say.scenario_types",
    ),
    (
        &["Scenario: Actual. Balances as of ", "."],
        &["date"],
        "s110.say.actual_as_of",
    ),
    (
        &[
            "Ageing counts whole days past the due date as of ",
            "; a bill due on that date is 0 days overdue.",
        ],
        &["date"],
        "s110.say.ageing",
    ),
    (
        &["Not listed because bill-wise tracking is off: ", "."],
        &["names"],
        "s110.say.not_bill_wise",
    ),
    (
        &[
            "Opening is the balance at ",
            "; Debit and Credit are posted from then to ",
            ".",
        ],
        &["from", "to"],
        "s110.say.opening_at",
    ),
    (
        &[
            "Amounts are in ",
            ", converted at ",
            " for one. Each amount is converted by itself to the nearest ",
            ", so a total can differ from the sum of its rows.",
        ],
        &["currency", "rate", "unit"],
        "in_currency.note.rate",
    ),
    (
        &[
            "Deducted from their head because the balance is on the other side: ",
            ".",
        ],
        &["names"],
        "schedule3.say.on_other_side",
    ),
    (
        &[
            "The part due within twelve months, which belongs under Short-term borrowings, has not been stated for: ",
            ".",
        ],
        &["names"],
        "schedule3.say.maturity",
    ),
    (
        &[
            "The figures of the previous reporting period are not shown: ",
            ".",
        ],
        &["why"],
        "schedule3.say.previous",
    ),
    (
        &[
            "The books begin on ",
            "; nothing before that day is in these figures.",
        ],
        &["date"],
        "schedule3.say.begin",
    ),
    (
        &[
            "The two columns cover periods of different lengths, ",
            " and the whole year ",
            ", so they cannot be compared like for like.",
        ],
        &["this", "last"],
        "schedule3.say.lengths",
    ),
    (
        &[
            "Projected from ",
            ": the balance on that day, and the bills as they fall due.",
        ],
        &["date"],
        "projection.say.from",
    ),
    (
        &["Left out, overdue bills: receivable ", ", payable ", "."],
        &["in", "out"],
        "projection.say.overdue",
    ),
    (
        &[
            "Left out, bills without a due date: receivable ",
            ", payable ",
            ".",
        ],
        &["in", "out"],
        "projection.say.no_due",
    ),
    (
        &[
            "Left out, amounts on account: receivable ",
            ", payable ",
            ".",
        ],
        &["in", "out"],
        "projection.say.on_account",
    ),
    (
        &[
            "Left out, bills due after this financial year: receivable ",
            ", payable ",
            ".",
        ],
        &["in", "out"],
        "projection.say.after",
    ),
];

/// `line`, a note of a report, in the screen's language.
pub(super) fn note_words(line: &str) -> String {
    let whole = crate::i18n::lit(line);
    if whole != line {
        return whole;
    }
    for (around, names, key) in PATTERNS {
        if let Some(values) = values_in(line, around) {
            let args: Vec<(&str, &str)> = names.iter().copied().zip(values).collect();
            return crate::i18n::tf(key, &args);
        }
    }
    whole
}

/// The texts of `line` between the pieces of `around`, when it is written with exactly those.
fn values_in<'a>(line: &'a str, around: &[&str]) -> Option<Vec<&'a str>> {
    let (first, rest) = around.split_first()?;
    let (last, middle) = rest.split_last()?;
    let mut text = line.strip_prefix(first)?.strip_suffix(last)?;
    let mut out = Vec::with_capacity(rest.len());
    for piece in middle {
        let (value, after) = text.split_once(piece)?;
        out.push(value);
        text = after;
    }
    out.push(text);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{PATTERNS, note_words};
    use crate::i18n::{Catalog, Tr, set_current};

    // derived: in English every note reads exactly as the report wrote it, so translating one
    // never changes the words of the other language's reader.
    #[test]
    fn an_english_note_is_unchanged() {
        for (around, _, _) in PATTERNS {
            let line = around.join("2026-11-20");
            assert_eq!(note_words(&line), line);
        }
        assert_eq!(note_words("Nothing known."), "Nothing known.");
    }

    // derived: the words are those of `assets/i18n/hi.toml`; the two dates keep their places.
    #[test]
    fn a_hindi_note_keeps_its_values() {
        let hi = Catalog::builtin().map(|c| c.tr("hi"));
        assert!(hi.is_ok());
        set_current(&hi.unwrap_or_default());
        let said = note_words(
            "Opening is the balance at 2026-04-01; Debit and Credit are posted from then to 2026-11-20.",
        );
        set_current(&Tr::default());
        let (from, to) = (said.find("2026-04-01"), said.find("2026-11-20"));
        assert!(from.is_some() && from < to, "{said}");
        assert!(!said.contains("Opening"), "{said}");
    }

    // derived: Schedule III beside a whole year says in Hindi too which period each column has.
    #[test]
    fn the_note_on_unlike_periods_is_in_hindi() {
        let hi = Catalog::builtin().map(|c| c.tr("hi"));
        assert!(hi.is_ok());
        set_current(&hi.unwrap_or_default());
        let (this, last) = ("01-Apr-2027 to 30-Sep-2027", "01-Apr-2026 to 31-Mar-2027");
        let said = note_words(&format!(
            "The two columns cover periods of different lengths, {this} and the whole year {last}, \
             so they cannot be compared like for like."
        ));
        set_current(&Tr::default());
        let (first, second) = (said.find(this), said.find(last));
        assert!(first.is_some() && first < second, "{said}");
        assert!(!said.contains("columns"), "{said}");
    }
}
