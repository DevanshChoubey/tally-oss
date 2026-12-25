//! Round s111: mechanical rules every string of `hi.toml` keeps against its English, and the words
//! this round settled.
//!
//! provenance: derived. The rules compare the two files with each other. The words come from the
//! official texts named at the head of `assets/i18n/hi.toml` (read 2026-12-25); a word marked there
//! as the file's own choice is checked only for being used throughout. No native reader has
//! approved any of them.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use egui::epaint::Shape;
use egui::{Pos2, RawInput, Rect, vec2};
use ledgerly_app::i18n::{self, Catalog};
use ledgerly_app::screens::item_invoice::BillRow;
use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, FinancialYear, Outcome};
use ledgerly_model::{BaseVoucherKind, Books};
use time::OffsetDateTime;
use time::macros::date;

fn strings(text: &str) -> BTreeMap<String, String> {
    let table: toml::Table = text.parse().unwrap();
    table["strings"]
        .as_table()
        .unwrap()
        .iter()
        .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_owned()))
        .collect()
}

/// Every key with its English and its Hindi. The two files must have the same keys.
fn pairs() -> Vec<(String, String, String)> {
    let en = strings(include_str!("../assets/i18n/en.toml"));
    let hi = strings(include_str!("../assets/i18n/hi.toml"));
    let keys = |m: &BTreeMap<String, String>| m.keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&en), keys(&hi), "the two files have the same keys");
    en.into_iter()
        .map(|(key, english)| {
            let hindi = hi[&key].clone();
            (key, english, hindi)
        })
        .collect()
}

/// The pairs `same` says differ, as lines to read.
fn differing(what: impl Fn(&str) -> Vec<String>) -> Vec<String> {
    pairs()
        .into_iter()
        .filter(|(_, en, hi)| what(en) != what(hi))
        .map(|(key, en, hi)| format!("{key}: {en} | {hi}"))
        .collect()
}

/// The `{name}` places of `text`, sorted; one named twice counts twice.
fn places(text: &str) -> Vec<String> {
    let mut found: Vec<String> = text
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned()))
        .collect();
    found.sort();
    found
}

/// `text` without its `{name}` places.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in text.split('{').enumerate() {
        out.push_str(if i == 0 {
            part
        } else {
            part.split_once('}').map_or(part, |(_, rest)| rest)
        });
    }
    out
}

/// The numbers written in `text`, sorted: rates, limits, sections, table names and form numbers.
fn numbers(text: &str) -> Vec<String> {
    let mut found: Vec<String> = plain(text)
        .split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .collect();
    found.sort();
    found
}

/// The key names in `text` that a user must press: `Ctrl+E`, `Alt+F2`, `F11`.
fn keys_named(text: &str) -> Vec<String> {
    let mut found: Vec<String> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '+'))
        .filter(|word| {
            word.starts_with("Ctrl+")
                || word.starts_with("Alt+")
                || word.starts_with("Shift+")
                || word
                    .strip_prefix('F')
                    .is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)))
        })
        .map(str::to_owned)
        .collect();
    found.sort();
    found
}

fn is_devanagari(c: char) -> bool {
    ('\u{900}'..='\u{97F}').contains(&c)
}

#[test]
fn the_places_for_values_are_the_same() {
    // A place lost or misnamed drops a value, or shows `{amount}` to the user.
    assert_eq!(differing(places), Vec::<String>::new());
}

#[test]
fn the_numbers_are_the_same() {
    // 1.5% must not become 15%, nor section 206AB section 206; digits stay Latin (hi.toml's head).
    assert_eq!(differing(numbers), Vec::<String>::new());
    let own_digits: Vec<_> = pairs()
        .into_iter()
        .filter(|(_, _, hi)| hi.chars().any(|c| ('\u{966}'..='\u{96F}').contains(&c)))
        .collect();
    assert_eq!(own_digits, Vec::new());
}

#[test]
fn the_keys_to_press_are_the_same() {
    // `Alt+Left` is drawn as `Alt+` and the Hindi word, so only its `Alt+` is looked at here.
    let known = "lit.alt_left_right";
    let wrong: Vec<String> = differing(keys_named)
        .into_iter()
        .filter(|line| !line.starts_with(known))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn the_ends_and_the_line_breaks_are_the_same() {
    // The screens join some strings to others; a lost space runs two words together.
    let ends = |text: &str| {
        vec![
            text.starts_with(' ').to_string(),
            text.ends_with(' ').to_string(),
            text.matches('\n').count().to_string(),
            text.ends_with('?').to_string(),
            text.contains('%').to_string(),
            text.contains('\u{20B9}').to_string(),
        ]
    };
    assert_eq!(differing(ends), Vec::<String>::new());
}

#[test]
fn a_hindi_sentence_ends_with_a_danda() {
    // Abbreviations keep the Latin stop: number (सं. क्र. नं.) and year (वि.).
    const SHORT: [&str; 4] = ["सं", "क्र", "नं", "वि"];
    let wrong: Vec<String> = pairs()
        .into_iter()
        .filter(|(_, _, hi)| {
            hi.match_indices('.').any(|(at, _)| {
                let before = &hi[..at];
                let next = hi[at + 1..].chars().next();
                let word = before.rsplit([' ', '(']).next().unwrap_or(before);
                before
                    .chars()
                    .next_back()
                    .is_some_and(|c| is_devanagari(c) || c == '}')
                    && next.is_none_or(|c| c == ' ')
                    && !SHORT.contains(&word)
            })
        })
        .map(|(key, _, hi)| format!("{key}: {hi}"))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_no_in_english_is_a_no_in_hindi() {
    // The strings whose English says no by a word the Hindi says another way, read one by one.
    const READ: [&str; 2] = [
        "ai.gate.off",         // {cannot} carries the no.
        "s110.docs.cancelled", // "Parties not reached" is बाकी रही पार्टियाँ, those left.
    ];
    let no = [
        "not", "never", "nothing", "cannot", "without", "neither", "nor",
    ];
    let hindi_no = [
        "नहीं",
        "कभी",
        "बिना",
        "न ",
        "न,",
        "जब तक",
        "केवल",
        "तभी",
        "अलावा",
        "अलग",
    ];
    let wrong: Vec<String> = pairs()
        .into_iter()
        .filter(|(key, en, hi)| {
            !READ.contains(&key.as_str())
                && en
                    .to_lowercase()
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .any(|w| no.contains(&w))
                && !hindi_no.iter().any(|w| hi.contains(w))
                // A word that carries its own no: अमान्य, अपात्र, गैर-GST, असमर्थित ...
                && !hi.split([' ', '/']).any(|w| w.starts_with('अ') || w.starts_with("गैर"))
        })
        .map(|(key, en, hi)| format!("{key}: {en} | {hi}"))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn one_thing_has_one_word() {
    // Each word on the left was used beside the one on the right for the same English word, or
    // means something else. The sources are at the head of hi.toml.
    const REPLACED: &[(&str, &str)] = &[
        ("ई-चालान", "ई-बीजक: a चालान is a challan"),
        (
            "कार्यकर्ता",
            "वर्कर: कार्यकर्ता is a person who works or campaigns",
        ),
        ("निर्गत कर", "आउटपुट कर"),
        ("करयोग्य", "कर योग्य"),
        ("कर-योग्य", "कर योग्य"),
        ("कंपोज़िशन", "कंपोजिशन"),
        ("आरंभिक शेष", "प्रारंभिक शेष"),
        ("तारीख़", "तारीख"),
        ("इम्पोर्ट", "आयात"),
        ("एक्सपोर्ट", "निर्यात"),
        ("ड्राफ़्ट", "मसौदा"),
        ("रसीद नोट", "प्राप्ति नोट"),
        ("स्टैट", "वैधानिक"),
        ("कटौतीग्रहिता", "कटौतीग्राही"),
        ("संग्रहग्रहिता", "संग्रहग्राही"),
        ("चिट्ठा", "तुलन पत्र"),
        ("बैलेंस शीट", "तुलन पत्र"),
        ("दिन पुस्तिका", "दैनिक बही"),
        ("बंद स्टॉक", "अंतिम स्टॉक"),
        ("आंकड़", "आँकड़"),
    ];
    let wrong: Vec<String> = pairs()
        .into_iter()
        .flat_map(|(key, _, hi)| {
            REPLACED
                .iter()
                .filter(|(word, _)| hi.contains(word))
                .map(|(word, why)| format!("{key}: {word}, use {why}"))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn opposite_words_are_not_swapped() {
    let hi = Catalog::builtin().unwrap().tr("hi");
    // A report's two amount columns are one pair: नामे is debit, जमा is credit.
    assert_eq!(hi.lit("Debit"), "नामे");
    assert_eq!(hi.lit("Credit"), "जमा");
    // Inward is आवक and outward जावक on every return (CBIC, CGST forms in Hindi, Part 2).
    for (key, en, hindi) in pairs() {
        let en = en.to_lowercase();
        for (english, own, other) in [
            ("inward suppl", "आवक", "जावक"),
            ("outward suppl", "जावक", "आवक"),
            ("outward taxable suppl", "जावक", "आवक"),
        ] {
            if en.contains(english) {
                assert!(hindi.contains(own), "{key}: {hindi}");
                assert!(!hindi.contains(other), "{key}: {hindi}");
            }
        }
    }
    // Credit reversed is given back (वापस किया), not taken (वापस लिया). CBIC's Hindi FORM GSTR-2B:
    // "आईटीसी की वापसी", "4(ख)(2) के अंतर्गत वापस करना"; its reclaim is "पुनः दावा".
    for key in [
        "gst.3b.reversed",
        "gst.3b.reversed_rule37",
        "gst.3b.reversed_journal",
    ] {
        assert!(hi.t(key).contains("वापस किया गया"), "{key}: {}", hi.t(key));
    }
    // The lines of a voucher are its विवरण (particulars); its narration is not, on the same form.
    assert_eq!(hi.lit("Particulars"), "विवरण");
    assert_eq!(hi.lit("Narration"), "टिप्पणी");
    // Money owed to the company is प्राप्य; प्राप्तियाँ are receipts.
    assert_eq!(hi.t("ask.report.receivables"), "बकाया प्राप्य राशियाँ");
}

#[test]
fn discard_cancel_and_delete_ask_three_different_questions() {
    // A cancelled voucher stays in the books with its number and a deleted one leaves them; one
    // that is discarded was never saved.
    let hi = Catalog::builtin().unwrap().tr("hi");
    let discard = hi.t("voucher.confirm_discard");
    assert_eq!(discard, "यह वाउचर छोड़ दें?");
    assert_ne!(discard, hi.t("voucher.ask.cancel_title"));
    assert_ne!(discard, hi.t("voucher.ask.delete_title"));
    assert!(!hi.t("invoice.confirm_discard").contains("रद्द"));
}

#[test]
fn the_bill_type_help_names_the_words_the_box_reads() {
    // The box reads the start of the four English names only, so the help must give those.
    let hi = Catalog::builtin().unwrap().tr("hi");
    let help = hi.t("invoice.bill_refs_help");
    for word in ["New Ref", "Agst Ref", "Advance", "On Account"] {
        assert!(BillRow::parse_kind(word).is_some(), "{word}");
        assert!(help.contains(word), "{word}: {help}");
    }
}

fn sample() -> (tempfile::TempDir, Books) {
    let dir = tempfile::tempdir().unwrap();
    let api = ledgerly_sample::create(
        &dir.path().join("s.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    match api.books().unwrap() {
        Outcome::Value(b) => (dir, b),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn texts(shape: &Shape, out: &mut Vec<String>) {
    if let Shape::Vec(shapes) = shape {
        for s in shapes {
            texts(s, out);
        }
    } else if let Shape::Text(t) = shape {
        out.push(t.galley.text().to_owned());
    }
}

#[test]
fn the_mode_of_a_payment_is_not_a_means_of_transport() {
    // "Mode" is two things: how a payment is made (NEFT, UPI, cheque) and how goods travel on an
    // e-way bill (road, rail). The payment form showed the e-way bill's Hindi word.
    let (_dir, books) = sample();
    let payment = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment && t.active)
        .unwrap()
        .id;
    let fy = FinancialYear::april(2026).unwrap();
    let Outcome::Value(mut screen) =
        VoucherEntryScreen::open(&books, payment, fy, date!(2026 - 11 - 21)).unwrap()
    else {
        panic!("the payment form opens")
    };
    let hi = Catalog::builtin().unwrap().tr("hi");
    let mut app = AppCtx {
        tr: hi.clone(),
        books: Some(books),
        api: None,
        lock_date: None,
        ai_tier: None,
        signed_in: None,
        company_file: None,
        recent_dir: None,
        reset_to_home: false,
        books_serial: 0,
        books_at: None,
        opening: None,
        shared: None,
        joined: None,
    };
    i18n::set_current(&hi);
    let ctx = egui::Context::default();
    let mut shown = Vec::new();
    for _ in 0..3 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _action = screen.ui(ui, &mut app);
        });
        shown.clear();
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut shown));
        out.drop_without_applying_deltas();
    }
    i18n::set_current(&i18n::Tr::default());
    let transport = hi.t("edoc.f.mode");
    assert_eq!(transport, "परिवहन का साधन");
    assert!(!shown.contains(&transport), "{shown:?}");
    assert!(shown.contains(&hi.t("lit.mode")), "{shown:?}");
}
