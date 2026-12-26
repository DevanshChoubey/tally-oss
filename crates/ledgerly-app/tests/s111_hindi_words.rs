//! Round s111: words the app wrote in English while it was in Hindi.
//!
//! provenance: derived. The English words are the ones the screens show; the Hindi catalogue must
//! have its own for each, with the same places to fill. The names of the GSTR-1 tables are the
//! engine's (`ledgerly-api/src/gstr1_sections.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Context, Pos2, RawInput, Rect, Shape, vec2};
use ledgerly_api::{Bucket, Gstr1Section};
use ledgerly_app::i18n::Catalog;
use ledgerly_app::screens::gst::{Feed, GstScreen, GstTab};
use ledgerly_app::shell::Shell;

#[test]
fn every_word_of_this_round_has_hindi_of_its_own() {
    let catalog = Catalog::builtin().unwrap();
    let (en, hi) = (catalog.tr("en"), catalog.tr("hi"));
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/i18n/en.toml");
    let table: toml::Table = std::fs::read_to_string(file).unwrap().parse().unwrap();
    let keys: Vec<&String> = table["strings"]
        .as_table()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with("s111."))
        .collect();
    assert!(keys.len() > 50, "the round's words are in the catalogue");
    for key in keys {
        let (english, hindi) = (en.t(key), hi.t(key));
        assert_ne!(english, hindi, "{key}");
        let places = |text: &str| {
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned()))
                .collect();
            found.sort();
            found
        };
        assert_eq!(places(&english), places(&hindi), "{key}");
    }
}

fn walk(shape: &Shape, out: &mut Vec<String>) {
    if let Shape::Vec(items) = shape {
        for s in items {
            walk(s, out);
        }
    } else if let Shape::Text(t) = shape {
        out.push(t.galley.text().to_owned());
    }
}

#[test]
fn the_tables_of_gstr1_are_named_in_hindi() {
    let names = [
        ("4A", "B2B invoices"),
        ("5", "B2C large (inter-state)"),
        ("7", "B2C others"),
        ("9B", "Credit and debit notes"),
        ("6A", "Exports"),
        ("8", "Nil-rated, exempt and non-GST"),
        ("12", "HSN summary, B2B supplies"),
        ("13", "Documents issued"),
        ("held", "Vouchers held back"),
    ];
    let mut screen = GstScreen::new("November 2026", None);
    screen.switch_tab(GstTab::Gstr1);
    screen.set_sections(
        names
            .iter()
            .map(|&(code, name)| Gstr1Section {
                code,
                name,
                records: 1,
                taxable: None,
                tax: None,
                status: Bucket::Ready,
                note: None,
            })
            .collect(),
    );
    screen.set_gstr1(Feed::Loaded(Vec::new()));
    let ctx = Context::default();
    let mut shell = Shell::new(Box::new(screen));
    shell.set_language("hi");
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 1000.0))),
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| shell.show(ui));
        texts.clear();
        for clipped in &out.shapes {
            walk(&clipped.shape, &mut texts);
        }
        out.drop_without_applying_deltas();
    }
    let hi = Catalog::builtin().unwrap().tr("hi");
    for (_, name) in names {
        assert!(
            !texts.iter().any(|t| t.contains(name)),
            "{name} is in English"
        );
        assert!(texts.iter().any(|t| t.contains(&hi.lit(name))), "{name}");
    }
}
