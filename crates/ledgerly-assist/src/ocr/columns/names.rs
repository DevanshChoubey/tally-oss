//! The words of a table's headings: what each says its column holds.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use ledgerly_model::TaxLedgerKind;

use super::super::labels::shape;
use super::Kind;

/// A heading, lower case, without punctuation, currency words and Hindi.
pub(super) fn plain(heading: &str) -> String {
    let mut out = String::new();
    let spaced = heading.replace('%', " % ").replace('/', " / ");
    for word in spaced.split_whitespace() {
        let word = word
            .trim_matches(|c: char| !(c.is_alphanumeric() || c == '%' || c == '/' || c == '#'))
            .to_lowercase();
        let empty = matches!(
            word.as_str(),
            "" | "rs" | "inr" | "in" | "of" | "the" | "&" | "and"
        ) || word.chars().any(|c| matches!(c, '\u{0900}'..='\u{097F}'));
        if empty || (word == "/" && out.is_empty()) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&word);
    }
    out.trim_end_matches([' ', '/']).to_owned()
}

pub(super) const HEADINGS: &[(Kind, &[&str])] = &[
    (
        Kind::Serial,
        &[
            "sl",
            "sr",
            "sl no",
            "sr no",
            "s no",
            "s / n",
            "sno",
            "no",
            "#",
            "serial no",
            "si no",
            "sn",
            "s.n",
        ],
    ),
    (
        Kind::Description,
        &[
            "quality",
            "commodity",
            "item description",
            "medicine",
            "medicine name",
            "product / service",
            "goods description",
            "details",
            "work description",
            "article",
            "description",
            "product full name",
            "sku description",
            "description goods",
            "description goods services",
            "description services",
            "description service",
            "description goods / services",
            "description goods or services",
            "particulars",
            "item",
            "item name",
            "item description",
            "items",
            "product",
            "product name",
            "product description",
            "name product",
            "name product / service",
            "name item",
            "goods",
            "service",
            "services",
            "service description",
        ],
    ),
    (
        Kind::Hsn,
        &[
            "sac / hsn",
            "hsn / sac no",
            "hsn code no",
            "hsn",
            "sac",
            "hsn / sac",
            "hsn code",
            "sac code",
            "hsn / sac code",
            "hsn no",
            "hsn sac",
            "service code",
        ],
    ),
    (
        Kind::Quantity,
        &[
            "quantity unit",
            "weight",
            "wt",
            "quantity supplied",
            "qty",
            "quantity",
            "qty / unit",
            "qty unit",
            "billed qty",
            "total qty",
            "inv qty",
            "invoice qty",
            "billed quantity",
        ],
    ),
    (
        Kind::Free,
        &["free", "free qty", "free quantity", "qty free", "free pcs"],
    ),
    (
        Kind::Part,
        &[
            "cs", "case", "cases", "ctn", "ctns", "cartons", "case qty", "cs qty", "qty cs", "doz",
            "dozen", "dz", "doz qty", "ea", "ip", "ea / ip",
        ],
    ),
    (Kind::PackSize, &["upc", "units / case", "pcs / case"]),
    (
        Kind::PricePer,
        &[
            "rate / doz",
            "rate / dozen",
            "rate / dz",
            "rate / cs",
            "rate / case",
            "rate per doz",
            "rate per dozen",
            "rate per case",
            "price / doz",
        ],
    ),
    (Kind::Unit, &["unit", "uom", "per", "units", "uqc"]),
    (
        Kind::Price,
        &[
            "rate",
            "price",
            "unit price",
            "unit rate",
            "rate / unit",
            "price / unit",
            "rate per unit",
            "rate / item",
            "basic rate",
            "base rate",
            "base price",
            "rate excl",
            "rate excl gst",
            "rate excl tax",
            "rate excluding gst",
            "rate exclusive gst",
        ],
    ),
    (
        Kind::WithTax,
        &[
            "price incl gst",
            "rate incl gst",
            "rate with tax",
            "price with tax",
            "rate incl tax",
            "rate incl",
            "price incl tax",
            "mrp",
            "rate inclusive tax",
            "rate including gst",
            "rate inclusive gst",
            "rate including tax",
            "price including gst",
            "old mrp",
            "new mrp",
        ],
    ),
    (
        Kind::DiscountPercent,
        &[
            "disc %",
            "discount %",
            "dis %",
            "% disc",
            "% discount",
            "sch %",
            "spl %",
            "sch disc %",
        ],
    ),
    (
        Kind::DiscountAmount,
        &[
            "disc amt",
            "discount amt",
            "discount amount",
            "disc amount",
            "dis amt",
            "sch amt",
            "sche amt",
            "less discount amount",
        ],
    ),
    (
        Kind::Discount,
        &[
            "disc",
            "discount",
            "less discount",
            "dis",
            "sch disc",
            "stk disc",
            "spl disc",
            "scheme disc",
        ],
    ),
    (
        Kind::Taxable,
        &[
            "taxable value",
            "taxable amount",
            "taxable",
            "taxable amt",
            "assessable value",
            "value before tax",
        ],
    ),
    (Kind::Amount, &["amount", "value", "amt", "gross amount"]),
    (
        Kind::LineTotal,
        &[
            "net amt",
            "netamt",
            "net value",
            "amount incl gst",
            "total incl gst",
            "total with tax",
            "total",
            "line total",
            "total amount",
            "net amount",
            "amount incl tax",
            "total value",
            "total amt",
            "amount with tax",
        ],
    ),
    (
        Kind::GstRate,
        &[
            "gst %",
            "gst rate",
            "gst",
            "tax %",
            "tax rate",
            "rate tax",
            "igst %",
            "igst rate",
            "integrated tax rate",
            "gst rate %",
            "tax rate %",
            "igst rate %",
        ],
    ),
    (
        Kind::HeadRate,
        &[
            "cgst %",
            "sgst %",
            "utgst %",
            "cgst rate",
            "sgst rate",
            "utgst rate",
            "cess %",
            "cess rate",
            "central tax rate",
            "state tax rate",
            "sgst / utgst rate",
            "sgst / utgst %",
            "cgst rate %",
            "sgst rate %",
            "s / utgst %",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Cgst),
        &[
            "cgst",
            "cgst amt",
            "cgst amount",
            "central tax",
            "central tax amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Sgst),
        &[
            "sgst",
            "sgst amt",
            "sgst amount",
            "state tax",
            "state tax amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Utgst),
        &["utgst", "utgst amt", "utgst amount"],
    ),
    (
        Kind::StateTax,
        &[
            "sgst / utgst",
            "sgst / utgst amt",
            "sgst / utgst amount",
            "s / utgst",
            "s / utgst amt",
            "s / utgst amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Igst),
        &[
            "igst",
            "igst amt",
            "igst amount",
            "integrated tax",
            "integrated tax amount",
        ],
    ),
    (
        Kind::HeadTax(TaxLedgerKind::Cess),
        &["cess", "cess amt", "cess amount"],
    ),
    (
        Kind::TotalTax,
        &[
            "total tax",
            "total tax amount",
            "tax amount",
            "gst amount",
            "gst amt",
            "tax amt",
            "total gst",
        ],
    ),
];

/// Words for one of a unit, as a heading names it.
fn is_unit(word: &str) -> bool {
    matches!(
        word,
        "kg" | "kgs"
            | "qtl"
            | "qtls"
            | "ton"
            | "tons"
            | "mt"
            | "ltr"
            | "ltrs"
            | "mtr"
            | "mtrs"
            | "metres"
            | "meters"
            | "pcs"
            | "pieces"
            | "nos"
            | "bag"
            | "bags"
            | "box"
            | "boxes"
            | "unit"
            | "piece"
            | "pc"
            | "copies"
            | "hours"
            | "hrs"
            | "days"
            | "sqft"
    )
}

/// The unit a quantity's heading names: `Quantity (Kgs)`, `Mtrs`.
pub(in super::super) fn unit_named(heading: &str) -> Option<String> {
    let last = heading
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | '(' | ')'))
        .rfind(|w| !w.is_empty())?
        .trim_matches('.');
    (is_unit(&last.to_lowercase()) && !matches!(last.to_lowercase().as_str(), "unit" | "copies"))
        .then(|| last.to_owned())
}

/// Whether a heading's word is one of these, letters that look alike allowed for.
pub(super) fn says(word: &str, any: &[&str]) -> bool {
    any.iter().any(|a| shape(a) == shape(word))
}

/// A heading known by its first words: `Particulars of printing`, `Quantity (Kgs)`, `Rate per kg`.
fn begins_with(heading: &str) -> Option<Kind> {
    let words = plain(heading);
    let mut words: Vec<&str> = words.split(' ').collect();
    // `Rate (Inclusive of all taxes)`: whatever else it says, such a price holds the tax.
    let with_tax = ["inc", "incl", "including", "inclusive"];
    let priced = matches!(words.first(), Some(&("rate" | "price")));
    if priced && words.iter().any(|w| says(w, &with_tax)) {
        return Some(Kind::WithTax);
    }
    match words.as_slice() {
        ["description" | "particulars", _, ..] => return Some(Kind::Description),
        ["qty" | "quantity" | "wt" | "weight" | "oty", unit] if is_unit(unit) => {
            return Some(Kind::Quantity);
        }
        [unit] if is_unit(unit) => return Some(Kind::Quantity),
        _ => {}
    }
    words.retain(|w| !matches!(*w, "per" | "/" | "price" | "rate"));
    let priced = plain(heading).starts_with("rate") || plain(heading).starts_with("price");
    match words.as_slice() {
        [unit] if priced && is_unit(unit) => Some(Kind::Price),
        _ => None,
    }
}

/// The headings by their [`shape`].
static NAMED: LazyLock<BTreeMap<String, Kind>> = LazyLock::new(|| {
    let mut out = BTreeMap::new();
    for (kind, names) in HEADINGS {
        for name in *names {
            out.entry(shape(name)).or_insert(*kind);
        }
    }
    out
});

/// Short headings as an engine returns them, too short or too far gone to be matched by a letter.
const MISREAD: [(&str, &str); 3] = [("qtv", "qty"), ("a / ty", "qty"), ("produu", "product")];

/// Whether `read` is `word` with one letter lost or misread.
fn one_letter_off(read: &str, word: &str) -> bool {
    let (read, word): (Vec<char>, Vec<char>) = (read.chars().collect(), word.chars().collect());
    let same = read.iter().zip(&word).take_while(|(a, b)| a == b).count();
    let after = |of: &[char], skip: usize| of.get(same + skip..).map(<[char]>::to_vec);
    let letter = word.get(same).is_some_and(|c| c.is_alphanumeric());
    let lost = word.len() == read.len() + 1 && after(&read, 0) == after(&word, 1);
    let misread = word.len() == read.len()
        && read.get(same).is_some_and(|c| c.is_alphanumeric())
        && after(&read, 1) == after(&word, 1);
    letter && (lost || misread)
}

/// The known heading a heading was misread from: one of the short forms met, or, for five letters
/// or more, the only known heading that is one letter off. It is used only on a heading with
/// enough words read right to show that it is one.
pub(in super::super) fn repaired(heading: &str) -> Option<&'static str> {
    let read = plain(heading);
    if let Some((_, meant)) = MISREAD.iter().find(|(seen, _)| *seen == read) {
        return Some(meant);
    }
    let read = shape(&read);
    if read.chars().filter(|c| c.is_alphanumeric()).count() < 5 {
        return None;
    }
    let mut near = HEADINGS
        .iter()
        .flat_map(|(_, names)| names.iter())
        .filter(|name| one_letter_off(&read, &shape(name)));
    let first = *near.next()?;
    near.all(|name| shape(name) == shape(first))
        .then_some(first)
}

/// What a heading's words say the column holds. A heading in two languages with a stroke between
/// them is known by the one that is known, when the other says nothing.
pub(in super::super) fn kind_of(heading: &str) -> Option<Kind> {
    let kind = kind_by_name(heading)?;
    // `Discount (Rs.)` says an amount.
    // `RS Disc`, the letters first, names a scheme.
    let rupees = heading
        .split(|c: char| !(c.is_alphanumeric() || c == '\u{20b9}'))
        .filter(|w| !w.is_empty())
        .enumerate()
        .any(|(n, w)| (n > 0 && w.eq_ignore_ascii_case("rs")) || w == "\u{20b9}");
    if kind == Kind::Discount && rupees {
        return Some(Kind::DiscountAmount);
    }
    Some(kind)
}

fn kind_by_name(heading: &str) -> Option<Kind> {
    let named = |heading: &str| NAMED.get(&shape(&plain(heading))).copied();
    named(heading)
        .or_else(|| {
            let (first, second) = heading.split_once(" / ")?;
            match (named(first), named(second)) {
                (Some(kind), None) | (None, Some(kind)) => Some(kind),
                (Some(_), Some(_)) | (None, None) => None,
            }
        })
        .or_else(|| begins_with(heading))
}

/// Words that only finish a heading begun on the row above.
pub(super) fn finishes(text: &str) -> bool {
    let words = plain(text);
    is_unit(&words)
        || matches!(
            words.as_str(),
            "" | "no"
                | "code"
                | "value"
                | "amount"
                | "amt"
                | "rate"
                | "%"
                | "per"
                | "unit"
                | "tax"
                | "goods"
                | "services"
                | "goods services"
                | "goods / services"
                | "price"
                | "sac"
                | "goods or services"
                | "name"
                | "full name"
                | "description"
                | "disc"
                | "qty"
                | "exp"
                | "mrp"
                | "gst"
                | "inc"
                | "incl"
                | "including"
                | "inclusive"
                | "excl"
                | "excluding"
                | "exclusive"
                | "o"
        )
}

/// Words that only begin a heading finished on the row below (`Old` over `MRP`).
pub(super) fn opens(text: &str) -> bool {
    matches!(
        plain(text).as_str(),
        "" | "old"
            | "new"
            | "inv"
            | "batch"
            | "product"
            | "product full"
            | "sku"
            | "taxable"
            | "base"
            | "sch"
            | "spl"
            | "stk"
            | "net"
            | "gross"
            | "sr"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_in_their_ordinary_words() {
        for (text, kind) in [
            ("Description of Goods", Kind::Description),
            ("HSN/SAC", Kind::Hsn),
            ("Rate (Rs.)", Kind::Price),
            ("Taxable Value (\u{20b9})", Kind::Taxable),
            ("Disc. %", Kind::DiscountPercent),
            ("GST%", Kind::GstRate),
            ("विवरण / Particulars", Kind::Description),
            ("Sl. No.", Kind::Serial),
        ] {
            assert_eq!(kind_of(text), Some(kind), "{text}");
        }
        assert_eq!(kind_of("Batch"), None);
        assert_eq!(kind_of("Oty"), Some(Kind::Quantity));
        for (kind, names) in HEADINGS {
            for name in *names {
                assert_eq!(kind_of(name), Some(*kind), "{name}");
            }
        }
    }
}
