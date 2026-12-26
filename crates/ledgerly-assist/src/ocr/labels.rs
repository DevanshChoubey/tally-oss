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

/// Label words (lower case, without punctuation) to field. The longest match wins, so
/// `total tax` beats `total`.
const LABELS: &[(&str, Field)] = &[
    ("invoice no", Field::InvoiceNumber),
    ("invoice number", Field::InvoiceNumber),
    ("tax invoice no", Field::InvoiceNumber),
    ("tax invoice number", Field::InvoiceNumber),
    ("inv no", Field::InvoiceNumber),
    ("bill no", Field::InvoiceNumber),
    ("bill number", Field::InvoiceNumber),
    ("bill of supply no", Field::InvoiceNumber),
    ("invoice serial no", Field::InvoiceNumber),
    ("चालान संख्या", Field::InvoiceNumber),
    ("बिल संख्या", Field::InvoiceNumber),
    ("बीजक संख्या", Field::InvoiceNumber),
    ("invoice date", Field::InvoiceDate),
    ("date of invoice", Field::InvoiceDate),
    ("date of issue", Field::InvoiceDate),
    ("bill date", Field::InvoiceDate),
    ("inv date", Field::InvoiceDate),
    ("dated", Field::PlainDate),
    ("date", Field::PlainDate),
    ("दिनांक", Field::PlainDate),
    ("तारीख", Field::PlainDate),
    ("gstin", Field::PlainGstin),
    ("gstin/uin", Field::PlainGstin),
    ("gstin no", Field::PlainGstin),
    ("gstin number", Field::PlainGstin),
    ("gst no", Field::PlainGstin),
    ("gst number", Field::PlainGstin),
    ("gst in", Field::PlainGstin),
    ("supplier gstin", Field::SupplierGstin),
    ("supplier's gstin", Field::SupplierGstin),
    ("gstin of supplier", Field::SupplierGstin),
    ("seller gstin", Field::SupplierGstin),
    ("company's gstin", Field::SupplierGstin),
    ("our gstin", Field::SupplierGstin),
    ("supplier", Field::Party),
    ("supplier name", Field::Party),
    ("name of supplier", Field::Party),
    ("sold by", Field::Party),
    ("seller", Field::Party),
    ("vendor", Field::Party),
    ("विक्रेता", Field::Party),
    ("place of supply", Field::PlaceOfSupply),
    ("pos", Field::PlaceOfSupply),
    ("आपूर्ति का स्थान", Field::PlaceOfSupply),
    ("taxable value", Field::Taxable),
    ("taxable amount", Field::Taxable),
    ("total taxable value", Field::Taxable),
    ("total taxable amount", Field::Taxable),
    ("total before tax", Field::Taxable),
    ("total amount before tax", Field::Taxable),
    ("amount before tax", Field::Taxable),
    ("value before tax", Field::Taxable),
    ("कर योग्य मूल्य", Field::Taxable),
    ("taxable amt", Field::Taxable),
    ("sub total", Field::SubTotal),
    ("amount", Field::SubTotal),
    ("gross amount", Field::SubTotal),
    ("gross amt", Field::SubTotal),
    ("subtotal", Field::SubTotal),
    ("sub-total", Field::SubTotal),
    ("cgst", Field::Tax(TaxLedgerKind::Cgst)),
    ("central tax", Field::Tax(TaxLedgerKind::Cgst)),
    ("central gst", Field::Tax(TaxLedgerKind::Cgst)),
    ("sgst", Field::Tax(TaxLedgerKind::Sgst)),
    ("state tax", Field::Tax(TaxLedgerKind::Sgst)),
    ("state gst", Field::Tax(TaxLedgerKind::Sgst)),
    ("utgst", Field::Tax(TaxLedgerKind::Utgst)),
    ("union territory tax", Field::Tax(TaxLedgerKind::Utgst)),
    ("sgst/utgst", Field::StateOrUnionTax),
    ("state/ut tax", Field::StateOrUnionTax),
    ("igst", Field::Tax(TaxLedgerKind::Igst)),
    ("integrated tax", Field::Tax(TaxLedgerKind::Igst)),
    ("integrated gst", Field::Tax(TaxLedgerKind::Igst)),
    ("cess", Field::Tax(TaxLedgerKind::Cess)),
    ("total tax", Field::TotalTax),
    ("total tax amount", Field::TotalTax),
    ("total gst", Field::TotalTax),
    ("total gst amount", Field::TotalTax),
    ("total", Field::PlainTotal),
    ("total amount", Field::PlainTotal),
    ("total value", Field::PlainTotal),
    ("net amount", Field::PlainTotal),
    ("net amt", Field::PlainTotal),
    ("total amt", Field::PlainTotal),
    ("कुल", Field::PlainTotal),
    ("कुल राशि", Field::PlainTotal),
    ("grand total", Field::GrandTotal),
    ("invoice total", Field::GrandTotal),
    ("total invoice value", Field::GrandTotal),
    ("total invoice amount", Field::GrandTotal),
    ("invoice value", Field::GrandTotal),
    ("invoice amount", Field::GrandTotal),
    ("bill amount", Field::GrandTotal),
    ("bill amt", Field::GrandTotal),
    ("bill total", Field::GrandTotal),
    ("total amount after tax", Field::GrandTotal),
    ("total after tax", Field::GrandTotal),
    ("amount payable", Field::GrandTotal),
    ("total payable", Field::GrandTotal),
    ("net payable", Field::GrandTotal),
    ("net amount payable", Field::GrandTotal),
    ("कुल योग", Field::GrandTotal),
    ("round off", Field::RoundOff),
    ("round-off", Field::RoundOff),
    ("roundoff", Field::RoundOff),
    ("rounded off", Field::RoundOff),
    ("rounding off", Field::RoundOff),
    ("rounding", Field::RoundOff),
    ("discount", Field::Adjustment),
    ("total discount", Field::Adjustment),
    ("trade discount", Field::Adjustment),
    ("cash discount", Field::Adjustment),
    ("gst", Field::AnyGst),
    ("freight", Field::Adjustment),
    ("freight charges", Field::Adjustment),
    ("transport charges", Field::Adjustment),
    ("packing", Field::Adjustment),
    ("packing charges", Field::Adjustment),
    ("packing and forwarding", Field::Adjustment),
    ("other charges", Field::Adjustment),
    ("insurance", Field::Adjustment),
    ("tcs", Field::Adjustment),
    ("bill to", Field::Buyer),
    ("billed to", Field::Buyer),
    ("billing address", Field::Buyer),
    ("ship to", Field::Buyer),
    ("shipped to", Field::Buyer),
    ("shipping address", Field::Buyer),
    ("deliver to", Field::Buyer),
    ("delivery address", Field::Buyer),
    ("buyer", Field::Buyer),
    ("buyer details", Field::Buyer),
    ("buyer name", Field::Buyer),
    ("buyer's name", Field::Buyer),
    ("buyer bill to", Field::Buyer),
    ("consignee", Field::Buyer),
    ("consignee ship to", Field::Buyer),
    ("recipient", Field::Buyer),
    ("receiver", Field::Buyer),
    ("details of receiver", Field::Buyer),
    ("details of recipient", Field::Buyer),
    ("details of buyer", Field::Buyer),
    ("details of consignee", Field::Buyer),
    ("customer", Field::Buyer),
    ("customer name", Field::Buyer),
    ("customer details", Field::Buyer),
    ("invoice to", Field::Buyer),
    ("sold to", Field::Buyer),
    ("party name", Field::Buyer),
    ("party details", Field::Buyer),
    ("क्रेता", Field::Buyer),
    ("ग्राहक", Field::Buyer),
    ("order no", Field::OtherDocument),
    ("order number", Field::OtherDocument),
    ("buyer's order no", Field::OtherDocument),
    ("buyers order no", Field::OtherDocument),
    ("purchase order", Field::OtherDocument),
    ("purchase order no", Field::OtherDocument),
    ("po no", Field::OtherDocument),
    ("p.o. no", Field::OtherDocument),
    ("po number", Field::OtherDocument),
    ("challan no", Field::OtherDocument),
    ("delivery challan no", Field::OtherDocument),
    ("delivery note", Field::OtherDocument),
    ("delivery note no", Field::OtherDocument),
    ("dispatch doc no", Field::OtherDocument),
    ("despatch document no", Field::OtherDocument),
    ("e-way bill no", Field::OtherDocument),
    ("eway bill no", Field::OtherDocument),
    ("lr no", Field::OtherDocument),
    ("lr-rr no", Field::OtherDocument),
    ("bill of lading/lr-rr no", Field::OtherDocument),
    ("ack no", Field::OtherDocument),
    ("reference no", Field::OtherDocument),
    ("ref no", Field::OtherDocument),
    ("contract no", Field::OtherDocument),
    ("against invoice no", Field::OtherDocument),
    ("original invoice no", Field::OtherDocument),
    ("due date", Field::Other),
    ("date of supply", Field::Other),
    ("date and time of supply", Field::Other),
    ("date of removal", Field::Other),
    ("ack date", Field::Other),
    ("order date", Field::Other),
    ("po date", Field::Other),
    ("delivery note date", Field::Other),
    ("buyer gstin", Field::BuyerGstin),
    ("buyer's gstin", Field::BuyerGstin),
    ("buyer's gstin/uin", Field::BuyerGstin),
    ("customer gstin", Field::BuyerGstin),
    ("recipient gstin", Field::BuyerGstin),
    ("consignee gstin", Field::BuyerGstin),
    ("party gstin", Field::BuyerGstin),
    ("your gstin", Field::BuyerGstin),
    ("transporter gstin", Field::Other),
    ("supplier's ref", Field::Other),
    ("supplier ref", Field::Other),
    ("other references", Field::Other),
    ("irn", Field::Other),
    ("state", Field::Other),
    ("state name", Field::Other),
    ("state code", Field::Other),
    ("code", Field::Other),
    ("address", Field::Other),
    ("phone", Field::Other),
    ("phone no", Field::Other),
    ("ph", Field::Other),
    ("tel", Field::Other),
    ("mobile", Field::Other),
    ("mob", Field::Other),
    ("contact", Field::Other),
    ("email", Field::Other),
    ("e-mail", Field::Other),
    ("website", Field::Other),
    ("pan", Field::Other),
    ("pan no", Field::Other),
    ("cin", Field::Other),
    ("fssai no", Field::Other),
    ("vehicle no", Field::Other),
    ("transport", Field::Other),
    ("transporter", Field::Other),
    ("destination", Field::Other),
    ("terms of delivery", Field::Other),
    ("terms of payment", Field::Other),
    ("mode of payment", Field::Other),
    ("mode/terms of payment", Field::Other),
    ("mode/terms of", Field::Other),
    ("payment", Field::Other),
    ("terms", Field::Other),
    ("terms and conditions", Field::Other),
    ("payment terms", Field::Other),
    ("reverse charge", Field::Other),
    ("tax payable on reverse charge", Field::Other),
    ("whether tax is payable on reverse charge", Field::Other),
    ("bank", Field::Other),
    ("bank name", Field::Other),
    ("bank details", Field::Other),
    ("a/c no", Field::Other),
    ("account no", Field::Other),
    ("ifsc", Field::Other),
    ("ifsc code", Field::Other),
    ("branch", Field::Other),
    ("amount in words", Field::Other),
    ("amount chargeable", Field::Other),
    ("amount chargeable in words", Field::Other),
    ("tax amount in words", Field::Other),
    ("total in words", Field::Other),
    ("total amount in words", Field::Other),
    ("total invoice value in words", Field::Other),
    ("total qty", Field::Other),
    ("total quantity", Field::Other),
    ("total items", Field::Other),
    ("total weight", Field::Other),
    ("total pieces", Field::Other),
    ("balance due", Field::Other),
    ("previous balance", Field::Other),
    ("amount received", Field::Other),
    ("declaration", Field::Other),
    ("remarks", Field::Other),
    ("narration", Field::Other),
    ("page", Field::Other),
    ("page no", Field::Other),
];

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

/// The label that starts at word `at`: its field and how many words it takes. Words with nothing
/// but punctuation inside a label are skipped (`Buyer ( Bill to )`).
fn label_at(words: &[Word<'_>], at: usize) -> Option<(Field, usize)> {
    let mut best = words
        .get(at)
        .and_then(|w| head_with_rate(&w.plain))
        .map(|field| (field, 1));
    let mut joined = String::new();
    for (n, word) in words.iter().skip(at).take(LONGEST).enumerate() {
        if word.plain.is_empty() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(&word.plain);
        if let Some(field) = SHAPES.get(&shape(&joined)) {
            best = Some((*field, n + 1));
        }
        if word.text.ends_with(':') {
            break;
        }
    }
    best
}

/// Words that may stand before a label and carry nothing: `Add: CGST`, `Output CGST`, and the
/// same label in Hindi before a stroke (`कुल / Total`).
fn lead(words: &[Word<'_>]) -> usize {
    let mut skip = 0;
    for word in words {
        let nothing = matches!(
            word.plain.as_str(),
            "add" | "less" | "output" | "input" | "/" | "-" | ""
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
    let mut found: Vec<(usize, Field, usize)> = first_label(&words).into_iter().collect();
    let mut at = found.first().map_or(1, |(at, _, len)| at + len);
    while at < words.len() {
        match label_at(&words, at) {
            Some((field, len)) if may_follow(&words, at, field, len) => {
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
