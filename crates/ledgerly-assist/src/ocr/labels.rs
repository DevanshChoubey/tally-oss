//! The labels printed on ordinary Indian bills, and finding them in a text.
//!
//! What a tax invoice must state is rule 46 of the CGST Rules, 2017 (as amended to 1 June 2021,
//! <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-26):
//!
//! > (a) name, address and Goods and Services Tax Identification Number of the supplier;
//! > (b) a consecutive serial number not exceeding sixteen characters, in one or multiple series,
//! > containing alphabets or numerals or special characters- hyphen or dash and slash symbolised
//! > as "-" and "/" respectively, and any combination thereof, unique for a financial year;
//! > (c) date of its issue;
//! > (d) name, address and Goods and Services Tax Identification Number or Unique Identity
//! > Number, if registered, of the recipient; (...)
//! > (g) Harmonised System of Nomenclature code for goods or services;
//! > (h) description of goods or services;
//! > (i) quantity in case of goods and unit or Unique Quantity Code thereof;
//! > (j) total value of supply of goods or services or both;
//! > (k) taxable value of the supply of goods or services or both taking into account discount or
//! > abatement, if any;
//! > (l) rate of tax (central tax, State tax, integrated tax, Union territory tax or cess);
//! > (m) amount of tax charged in respect of taxable goods or services (central tax, State tax,
//! > integrated tax, Union territory tax or cess);
//! > (n) place of supply along with the name of the State, in the case of a supply in the course
//! > of inter-State trade or commerce; (...)
//!
//! The rule names the particulars, not the words printed before them. The words below are the
//! ordinary ones; a label that is not here is not read, and its value is left to the person.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use ledgerly_model::TaxLedgerKind;

use super::label_words::LABELS;

/// What a label stands before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    InvoiceNumber,
    /// The invoice's own date, by name (`Invoice Date`).
    InvoiceDate,
    /// A bare `Date`: the invoice's, unless it stands with another document's number.
    PlainDate,
    /// A GSTIN said to be the supplier's.
    SupplierGstin,
    /// A bare `GSTIN`: whose it is depends on the block it stands in.
    PlainGstin,
    Party,
    PlaceOfSupply,
    Taxable,
    /// `Sub Total`: the taxable value only when the tax follows it directly.
    SubTotal,
    Tax(TaxLedgerKind),
    /// `SGST/UTGST`: which of the two depends on the supplier's State.
    StateOrUnionTax,
    TotalTax,
    /// `GST` with no head: tax was added here, but which head or how much of it is not said.
    AnyGst,
    /// The invoice's whole value, by name (`Grand Total`).
    GrandTotal,
    /// A bare `Total`: the whole value only when nothing is added after it.
    PlainTotal,
    RoundOff,
    /// Something added to or taken off the bill that a draft has no field for.
    Adjustment,
    /// A GSTIN said to be the buyer's.
    BuyerGstin,
    /// The head of the block that says who buys or receives.
    Buyer,
    /// Another document's number or date (`Order No`): a date beside it is that document's.
    OtherDocument,
    /// Another label, known only so that what follows it is not taken for something else.
    Other,
}

impl Field {
    /// Whether the label stands before a figure in the bill's totals.
    pub(super) fn is_amount(self) -> bool {
        match self {
            Field::Taxable
            | Field::SubTotal
            | Field::Tax(_)
            | Field::StateOrUnionTax
            | Field::TotalTax
            | Field::AnyGst
            | Field::GrandTotal
            | Field::PlainTotal
            | Field::RoundOff
            | Field::Adjustment => true,
            Field::InvoiceNumber
            | Field::InvoiceDate
            | Field::PlainDate
            | Field::SupplierGstin
            | Field::PlainGstin
            | Field::Party
            | Field::PlaceOfSupply
            | Field::Buyer
            | Field::BuyerGstin
            | Field::OtherDocument
            | Field::Other => false,
        }
    }
}

/// Words that head a block when they stand alone, and say nothing with words after them
/// (`For Kaveri Stationers`, `From Mysuru to Hassan`).
const ALONE: &[(&str, Field)] = &[
    ("from", Field::Party),
    ("for", Field::Buyer),
    ("to", Field::Buyer),
];

/// Whether a label is one of the words that head a block only when alone.
pub(super) fn heads_alone(printed: &str) -> bool {
    let word = plain_word(printed);
    ALONE.iter().any(|(alone, _)| *alone == word)
}

/// A tax head with its rate run into its name (`IGST18 (18%)`), as some programs print it.
fn head_with_rate(word: &str) -> Option<Field> {
    [
        ("cgst", TaxLedgerKind::Cgst),
        ("sgst", TaxLedgerKind::Sgst),
        ("utgst", TaxLedgerKind::Utgst),
        ("igst", TaxLedgerKind::Igst),
    ]
    .into_iter()
    .find(|(head, _)| {
        word.strip_prefix(head).is_some_and(|rate| {
            (1..=4).contains(&rate.len()) && rate.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
    })
    .map(|(_, kind)| Field::Tax(kind))
}

/// Words before `Date` that make it some other date: a licence's, a delivery's, a printing.
const OTHER_DATES: &[&str] = &[
    "exp", "expiry", "fssai", "licence", "license", "lic", "mfg", "mfd", "due", "delivery",
    "order", "ack", "printed",
];

/// Whether one of the last two words of a text says that a date after them is not the bill's.
pub(super) fn ends_qualified(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || c == '.')
        .filter(|w| !w.is_empty())
        .rev()
        .take(2)
        .any(|w| OTHER_DATES.contains(&plain_word(w).as_str()))
}

/// The most words a label has.
const LONGEST: usize = 8;

/// A word with letters that look alike made one: `Oty` for `Qty`, `Buver` for `Buyer`. Only known
/// words are compared so, never a value, and no two labels of different fields fall together (a
/// test holds that).
pub(super) fn shape(word: &str) -> String {
    word.chars()
        .map(|c| match c {
            '0' | 'q' => 'o',
            '1' | 'i' | '|' => 'l',
            'v' => 'y',
            '5' => 's',
            c => c,
        })
        .collect()
}

/// The labels by their [`shape`].
static SHAPES: LazyLock<BTreeMap<String, Field>> = LazyLock::new(|| {
    LABELS
        .iter()
        .map(|(label, field)| (shape(label), *field))
        .collect()
});

/// The fields whose labels are known with their spaces lost (`Druglicno`, `BillNo`). No label of
/// an amount is among them: it would make a figure read where none was.
fn may_run_together(field: Field) -> bool {
    matches!(
        field,
        Field::InvoiceNumber
            | Field::InvoiceDate
            | Field::PlainGstin
            | Field::SupplierGstin
            | Field::Buyer
            | Field::OtherDocument
            | Field::Other
    )
}

/// A label's words run together, by their [`shape`].
static RUN_TOGETHER: LazyLock<BTreeMap<String, Field>> = LazyLock::new(|| {
    LABELS
        .iter()
        .filter(|(_, field)| may_run_together(*field))
        .map(|(label, field)| (shape(&label.replace(' ', "")), *field))
        .filter(|(label, _)| label.len() >= 6)
        .collect()
});

/// A label of two words or more without the first letter of its first, as an engine returns one
/// at the edge of a picture (`nvoice No`). Only exactly that is known.
fn short_of_a_letter(words: &[Word<'_>]) -> Option<(usize, Field, usize)> {
    let mut joined = String::new();
    let mut best = None;
    for (n, word) in words.iter().take(LONGEST).enumerate() {
        if word.plain.is_empty() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(&word.plain);
        let known = LABELS.iter().find(|(label, _)| {
            let first = label.split(' ').next().unwrap_or("");
            let mut rest = label.chars();
            rest.next();
            first.len() >= 5 && label.contains(' ') && rest.as_str() == joined
        });
        if let Some((_, field)) = known {
            best = Some((0, *field, n + 1));
        }
        if word.text.ends_with(':') {
            break;
        }
    }
    best
}

/// A label found in a text, with where it is and where its value starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Label<'a> {
    pub field: Field,
    /// The label as printed.
    pub printed: &'a str,
    /// The text after it up to the next label, separators removed. A minus sign is never
    /// removed: a negative amount must reach the amount parser and be rejected there.
    pub tail: &'a str,
}

/// A word of a text, with its byte range.
#[derive(Debug, Clone)]
struct Word<'a> {
    start: usize,
    end: usize,
    /// The word in lower case without the punctuation around it.
    plain: String,
    text: &'a str,
}

/// Cuts a text into words at spaces, after a colon, before `@`, and before a minus sign that
/// stands between a letter and a digit (`Total-500`).
fn words(text: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut push = |from: usize, to: usize| {
        if let Some(word) = text.get(from..to) {
            out.push(Word {
                start: from,
                end: to,
                plain: plain_word(word),
                text: word,
            });
        }
    };
    let mut before: Option<char> = None;
    let mut rest = text.char_indices().peekable();
    while let Some((i, c)) = rest.next() {
        let next = rest.peek().map(|(_, n)| *n);
        let glued_minus = c == '-'
            && before.is_some_and(char::is_alphabetic)
            && next.is_some_and(|n| n.is_ascii_digit());
        if c.is_whitespace() || c == '@' || glued_minus {
            if let Some(from) = start.take() {
                push(from, i);
            }
            if !c.is_whitespace() {
                start = Some(i);
            }
        } else {
            let from = *start.get_or_insert(i);
            if c == ':' {
                push(from, i + c.len_utf8());
                start = None;
            }
        }
        before = Some(c);
    }
    if let Some(from) = start {
        push(from, text.len());
    }
    out
}

/// A word in lower case without the punctuation around it (`No.` and `(No)` are `no`).
fn plain_word(word: &str) -> String {
    word.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ':' | '(' | ')' | '[' | ']' | '#' | ',' | '*' | '|' | '&'
        )
    })
    .to_lowercase()
}

/// Whether a character belongs to a word written in Devanagari.
fn is_devanagari(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{097F}')
}

/// `Invoice #`: the sign says number.
fn number_after_hash(words: &[Word<'_>], at: usize) -> Option<(Field, usize)> {
    let (word, sign) = (words.get(at)?, words.get(at + 1)?);
    if !matches!(sign.text, "#" | "#:") {
        return None;
    }
    let field = match word.plain.as_str() {
        "invoice" | "inv" | "bill" => Field::InvoiceNumber,
        "challan" | "order" | "po" | "p.o" | "dc" => Field::OtherDocument,
        _ => return None,
    };
    Some((field, 2))
}

/// The label that starts at word `at`: its field and how many words it takes. Words with nothing
/// but punctuation inside a label are skipped (`Buyer ( Bill to )`).
fn label_at(words: &[Word<'_>], at: usize) -> Option<(Field, usize)> {
    let mut best = words
        .get(at)
        .and_then(|w| head_with_rate(&w.plain))
        .map(|field| (field, 1));
    if best.is_none() {
        best = number_after_hash(words, at);
    }
    let mut joined = String::new();
    for (n, word) in words.iter().skip(at).take(LONGEST).enumerate() {
        if word.plain.is_empty() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(&word.plain);
        // `Inv.No` is written without the space.
        let known = SHAPES
            .get(&shape(&joined))
            .or_else(|| SHAPES.get(&shape(&joined.replace('.', " "))))
            .or_else(|| RUN_TOGETHER.get(&shape(&joined.replace([' ', '.'], ""))));
        if let Some(field) = known {
            best = Some((*field, n + 1));
        }
        if word.text.ends_with(':') {
            break;
        }
    }
    best
}

/// Words that may stand before a label and carry nothing: `Add: CGST`, `Out Put CGST`, and the
/// same label in Hindi before a stroke (`कुल / Total`).
fn lead(words: &[Word<'_>]) -> usize {
    let mut skip = 0;
    for word in words {
        let nothing = matches!(
            word.plain.as_str(),
            "add" | "less" | "output" | "input" | "out" | "in" | "put" | "/" | "-" | ""
        );
        let hindi = word.plain.chars().any(is_devanagari);
        if !(nothing || hindi) {
            break;
        }
        skip += 1;
    }
    skip
}

/// The label a text starts with.
fn first_label(words: &[Word<'_>]) -> Option<(usize, Field, usize)> {
    let skip = lead(words);
    // The label in English after its Hindi name is the longer known one; a Hindi label alone is
    // looked up where it stands.
    let stroke = words
        .iter()
        .take(LONGEST)
        .position(|w| w.text == "/")
        .filter(|at| {
            let before = words.iter().take(*at);
            before
                .flat_map(|w| w.plain.chars())
                .all(|c| !c.is_ascii_digit())
        });
    // An OCR engine for Latin letters makes nonsense of the Hindi name before the stroke.
    [Some(skip), Some(0), stroke.map(|at| at + 1)]
        .into_iter()
        .flatten()
        .find_map(|at| label_at(words, at).map(|(field, len)| (at, field, len)))
}

/// Whether the label of `len` words at `at` may stand in the middle of a text: it ends in a
/// colon, or it is a word that only stands before its value there.
fn may_follow(words: &[Word<'_>], at: usize, field: Field, len: usize) -> bool {
    let last = at + len.saturating_sub(1);
    let colon = words.get(last).is_some_and(|w| w.text.ends_with(':'))
        || words.get(last + 1).is_some_and(|w| w.text == ":");
    let next_is_long = words
        .get(last + 1)
        .is_some_and(|w| w.text.len() == 15 && w.text.chars().all(|c| c.is_ascii_alphanumeric()));
    let next_is_digit = words
        .get(last + 1)
        .is_some_and(|w| w.text.starts_with(|c: char| c.is_ascii_digit()));
    let dated = field == Field::PlainDate && next_is_digit;
    let gstin = matches!(field, Field::PlainGstin | Field::SupplierGstin) && next_is_long;
    colon || dated || gstin
}

/// The labels in a text, in order, each with the text up to the next.
pub(super) fn labels_in(text: &str) -> Vec<Label<'_>> {
    let words = words(text);
    if let [only] = words.as_slice()
        && let Some((_, field)) = ALONE.iter().find(|(word, _)| *word == only.plain)
    {
        return vec![Label {
            field: *field,
            printed: text.trim(),
            tail: "",
        }];
    }
    if let [to, rest @ ..] = words.as_slice()
        && to.plain == "to"
        && (to.text.ends_with(':') || rest.first().is_some_and(|w| w.text == ":"))
    {
        return vec![Label {
            field: Field::Buyer,
            printed: text
                .get(to.start..to.end)
                .unwrap_or(text)
                .trim_end_matches(':'),
            tail: text
                .get(to.end..)
                .unwrap_or("")
                .trim_start_matches([' ', ':'])
                .trim_end(),
        }];
    }
    let first = first_label(&words).or_else(|| short_of_a_letter(&words));
    let mut found: Vec<(usize, Field, usize)> = first.into_iter().collect();
    let mut at = found.first().map_or(1, |(at, _, len)| at + len);
    while at < words.len() {
        match label_at(&words, at) {
            // `... BUYER'S NAME: KAVERI STORES INVOICE NO.`: the value is in the next piece.
            Some((field, len))
                if may_follow(&words, at, field, len)
                    || (field == Field::InvoiceNumber
                        && len > 1
                        && at + len == words.len()
                        && !found.is_empty()) =>
            {
                found.push((at, field, len));
                at += len;
            }
            _ => at += 1,
        }
    }
    let ends: Vec<usize> = found
        .iter()
        .skip(1)
        .filter_map(|(at, _, _)| words.get(*at).map(|w| w.start))
        .chain(std::iter::once(text.len()))
        .collect();
    for (at, field, _) in &mut found {
        let before = words.get(..*at).unwrap_or_default();
        let start = before.len().saturating_sub(2);
        let near: Vec<&str> = before.iter().skip(start).map(|w| w.text).collect();
        if *field == Field::PlainDate && ends_qualified(&near.join(" ")) {
            *field = Field::Other;
        }
    }
    found
        .iter()
        .zip(ends)
        .filter_map(|((at, field, len), end)| {
            let first = words.get(*at)?;
            let last = words.get(at + len.saturating_sub(1))?;
            Some(Label {
                field: *field,
                printed: text
                    .get(first.start..last.end)?
                    .trim_end_matches([':', '.', ' ']),
                tail: tidy(text.get(last.end..end)?),
            })
        })
        .collect()
}

/// The text a value is read from: separators and closing brackets after the label removed, and
/// the label repeated in Hindi after a stroke (`Total / कुल`).
fn tidy(tail: &str) -> &str {
    let separators = |c: char| c.is_whitespace() || matches!(c, ':' | '.' | '#' | ')');
    let tail = tail.trim_start_matches(separators).trim_end();
    if let Some(rest) = tail.strip_prefix('/') {
        let rest = rest.trim_start();
        if rest.starts_with(is_devanagari) {
            return rest
                .trim_start_matches(|c| is_devanagari(c) || separators(c))
                .trim_end();
        }
    }
    tail
}

/// Titles printed on a bill that name nothing on it.
pub(super) fn is_title(text: &str) -> bool {
    let bare = text.trim().to_lowercase();
    // `Invoice #` heads a number; `Subject to Erode Jurisdiction` names a court.
    if bare.trim_end_matches([' ', ':']).ends_with('#') {
        return false;
    }
    bare.starts_with("subject to") && bare.ends_with("jurisdiction") || is_known_title(text)
}

fn is_known_title(text: &str) -> bool {
    const TITLES: &[&str] = &[
        "tax invoice",
        "gst invoice",
        "gst tax invoice",
        "invoice",
        "bill",
        "bill of supply",
        "cash memo",
        "cash bill",
        "retail invoice",
        "credit memo",
        "service invoice",
        "tax invoice/bill of supply",
        "tax invoice cum bill of supply",
        "original",
        "duplicate",
        "triplicate",
        "original for recipient",
        "original copy",
        "duplicate for transporter",
        "duplicate for supplier",
        "triplicate for supplier",
        "customer copy",
        "computer generated invoice",
        "composition taxable person not eligible to collect tax on supplies",
    ];
    const HINDI: &[&str] = &["कर बीजक", "बीजक", "जीएसटी बीजक", "कर चालान"];
    let mut plain = String::new();
    let mut hindi = String::new();
    for word in text.split_whitespace() {
        let word = plain_word(word);
        if word.is_empty() || word == "/" {
            continue;
        }
        let to = if word.chars().any(is_devanagari) {
            &mut hindi
        } else {
            &mut plain
        };
        if !to.is_empty() {
            to.push(' ');
        }
        to.push_str(&word);
    }
    // `|| Shree Ganesh ||`: an invocation, set between strokes.
    let strokes = |c: char| matches!(c, '|' | '\u{0964}' | '\u{0965}');
    let bare = text.trim();
    if bare.starts_with(strokes) && bare.ends_with(strokes) {
        return true;
    }
    // `GST INVOICE - CREDIT`, `Tax Invoice (Original)`: nothing but a title's own words.
    let own = |w: &str| {
        matches!(
            w,
            "tax"
                | "gst"
                | "invoice"
                | "bill"
                | "credit"
                | "cash"
                | "memo"
                | "original"
                | "duplicate"
                | "triplicate"
                | "copy"
                | "retail"
                | "-"
        )
    };
    if plain.contains("invoice") && plain.split(' ').all(own) {
        return true;
    }
    if plain.is_empty() {
        return hindi.is_empty() || HINDI.contains(&hindi.as_str());
    }
    TITLES.contains(&plain.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<(Field, &str, &str)> {
        labels_in(text)
            .into_iter()
            .map(|l| (l.field, l.printed, l.tail))
            .collect()
    }

    #[test]
    fn labels_of_different_fields_never_look_alike() {
        for (label, field) in LABELS {
            assert_eq!(SHAPES.get(&shape(label)), Some(field), "{label}");
        }
        for (label, field) in LABELS {
            let joined = shape(&label.replace(' ', ""));
            if may_run_together(*field) && joined.len() >= 6 {
                assert_eq!(RUN_TOGETHER.get(&joined), Some(field), "{label}");
            }
        }
        assert_eq!(
            found("Buver (Bill to)"),
            [(Field::Buyer, "Buver (Bill to)", "")]
        );
    }

    #[test]
    fn the_longest_label_wins_and_punctuation_does_not_matter() {
        assert_eq!(
            found("Invoice No. : KS/42"),
            [(Field::InvoiceNumber, "Invoice No", "KS/42")]
        );
        assert_eq!(
            found("Total Tax 2,700.00"),
            [(Field::TotalTax, "Total Tax", "2,700.00")]
        );
        assert_eq!(
            found("Buyer (Bill to)"),
            [(Field::Buyer, "Buyer (Bill to)", "")]
        );
    }

    #[test]
    fn a_minus_sign_stays_with_the_figure() {
        assert_eq!(
            found("Total-500.00"),
            [(Field::PlainTotal, "Total", "-500.00")]
        );
        assert_eq!(found("Total: - 5"), [(Field::PlainTotal, "Total", "- 5")]);
    }

    #[test]
    fn a_label_in_two_languages_is_one_label() {
        assert_eq!(
            found("कुल योग / Grand Total: 5.00"),
            [(Field::GrandTotal, "Grand Total", "5.00")]
        );
        assert_eq!(
            found("Grand Total / कुल योग 5.00"),
            [(Field::GrandTotal, "Grand Total", "5.00")]
        );
        assert_eq!(
            found("दिनांक: 15/03/2026"),
            [(Field::PlainDate, "दिनांक", "15/03/2026")]
        );
    }

    #[test]
    fn a_word_that_heads_a_block_alone_and_a_head_with_its_rate() {
        assert_eq!(found("From"), [(Field::Party, "From", "")]);
        assert_eq!(found("From Mysuru to Hassan"), []);
        assert_eq!(
            found("IGST18 (18%) 90.00"),
            [(Field::Tax(TaxLedgerKind::Igst), "IGST18", "(18%) 90.00")]
        );
        assert!(is_title("GST INVOICE - CREDIT") && is_title("|| Shree ||"));
        assert!(!is_title("Credit Traders"));
    }

    #[test]
    fn a_word_inside_a_name_is_not_a_label() {
        assert_eq!(
            found("Supplier: Total Date Traders"),
            [(Field::Party, "Supplier", "Total Date Traders")]
        );
        assert_eq!(found("Totality Traders"), []);
        assert_eq!(found("12 / Total 5.00"), []);
    }

    #[test]
    fn nonsense_for_a_hindi_name_does_not_hide_the_label_after_the_stroke() {
        assert_eq!(
            found("uTq RT / Grand Total 5.00"),
            [(Field::GrandTotal, "Grand Total", "5.00")]
        );
    }
}
