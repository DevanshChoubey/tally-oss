//! The GST returns screen drawn to the mock (`design/mock-v2/index.html`, `SCREENS.gst` at lines
//! 1665-1724): the page head, the tabs with their keys, the key bars of each tab, the GSTR-3B table
//! and the 2B and IMS tab before anything is imported.
//!
//! Only the look follows the mock. Every figure comes from the engine (rule C4), and a mock row
//! the engine has no figure for is left out and listed in `design/PARITY-GAPS.md`, never drawn
//! with a made-up number.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Gstr3bTaxAmounts, Gstr3bWorking, InterIntra, InterStateRecipient, InterStateSupply,
    InwardExemptSupplies, InwardReverseCharge, ItcReverseCharge, ItcTable4,
};
use ledgerly_app::screens::gst::look::{self, Line3b};
use ledgerly_app::screens::gst::{Bucket, ExceptionItem, Feed, GstScreen, GstTab};
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{Gstin, Outcome, Paise, Period, StateCode, VoucherId, gstin_check_character};
use time::macros::date;

/// 4(B)(2) and the reclaim as `build_gstr3b` (no filing frequency given) leaves them.
fn no_frequency<T>() -> Outcome<T> {
    Outcome::unsupported(
        "the return that carries the reversal",
        "the filing frequency (monthly or quarterly) is not recorded for the company; choose it \
         in Setup",
    )
}

fn gstin() -> Gstin {
    let first14 = "27ABCDE1234F1Z";
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn pairs(s: &GstScreen) -> Vec<(String, String)> {
    s.keys(&ledgerly_app::i18n::Tr::default())
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect()
}

fn owned(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, l)| ((*k).to_owned(), (*l).to_owned()))
        .collect()
}

// ---- the page head ------------------------------------------------------------------------------

#[test]
fn the_tabs_read_like_the_mocks() {
    // provenance: index.html:1665: "GSTR-1 [1]", "GSTR-3B [2]", "2B and IMS [3]", each with its
    // key as a keycap. Catches "2B and IMS reconciliation (3)".
    let labels: Vec<&str> = GstTab::ALL.iter().map(|t| t.label()).collect();
    assert_eq!(labels, ["GSTR-1", "GSTR-3B", "2B and IMS"]);
    let keys: Vec<&str> = GstTab::ALL.iter().map(|t| t.key_hint()).collect();
    assert_eq!(keys, ["1", "2", "3"]);
}

#[test]
fn the_subtitle_names_the_gstin_the_state_the_period_and_the_frequency() {
    // provenance: index.html:1670: `${CO.gstin} · Maharashtra · ${per} · monthly`. The state is
    // the registration's own state (ledgerly-model `GstRegistration::state`); the return is
    // monthly because the shell opens one calendar month (`gst_return_period`). Derived: a
    // part with no source is left out, never guessed. Catches "Return period November 2026.
    // GSTIN ...".
    let g = gstin();
    let s =
        GstScreen::new("November 2026", Some(g.clone())).with_state(StateCode::new(27).unwrap());
    assert_eq!(
        s.subtitle(&ledgerly_app::i18n::Tr::default()),
        format!("{g} \u{00B7} Maharashtra \u{00B7} November 2026 \u{00B7} monthly")
    );
    let s = GstScreen::new("November 2026", Some(g.clone()));
    assert_eq!(
        s.subtitle(&ledgerly_app::i18n::Tr::default()),
        format!("{g} \u{00B7} November 2026 \u{00B7} monthly")
    );
    let s = GstScreen::new("November 2026", None);
    assert_eq!(
        s.subtitle(&ledgerly_app::i18n::Tr::default()),
        "November 2026 \u{00B7} monthly"
    );
}

// ---- keys ---------------------------------------------------------------------------------------

#[test]
fn the_return_tabs_key_bar_reads_like_the_mocks() {
    // provenance: index.html:1721: on GSTR-1 and GSTR-3B the keys are "1 2 3" Tabs, "J / K" Move,
    // Enter Open, Ctrl+E Export JSON, Esc Back. Catches "Open voucher". Spec change 2026-11-23
    // (derived, same rule as the 2B tab): the GSTR-3B tab has no rows to move through or open
    // and exports nothing, so it offers only the tabs and Esc (design/PARITY-GAPS.md).
    let mut s = GstScreen::new("November 2026", None);
    s.switch_tab(GstTab::Gstr1);
    assert_eq!(
        pairs(&s),
        owned(&[
            ("1 2 3", "Tabs"),
            ("J / K", "Move"),
            ("Enter", "Open"),
            ("Ctrl+E", "Export JSON"),
            ("Esc", "Back"),
        ])
    );
    s.switch_tab(GstTab::Gstr3b);
    assert_eq!(pairs(&s), owned(&[("1 2 3", "Tabs"), ("Esc", "Back")]));
}

#[test]
fn the_2b_tab_offers_the_ims_keys_only_when_there_are_rows_to_act_on() {
    // provenance: index.html:1721: on the 2B and IMS tab the keys are "J / K" Move, A Accept,
    // R Reject, P Pending, Y Take suggestion, X Explain, Esc Back. Y and X need the engine's
    // match and explanation (engine item E-3), so they are not offered (design/PARITY-GAPS.md).
    // Derived: with nothing imported there is no row, so A, R and P would do nothing and are not
    // offered either, as Ctrl+I is not offered in the day book; 1 2 3 still change the tab.
    let mut s = GstScreen::new("November 2026", None);
    s.switch_tab(GstTab::Reconciliation);
    assert_eq!(pairs(&s), owned(&[("1 2 3", "Tabs"), ("Esc", "Back")]));
    s.set_recon(Feed::Loaded(Vec::new()));
    assert_eq!(
        pairs(&s),
        owned(&[
            ("J / K", "Move"),
            ("A", "Accept"),
            ("R", "Reject"),
            ("P", "Pending"),
            ("Esc", "Back"),
        ])
    );
}

// ---- the GSTR-3B table --------------------------------------------------------------------------

fn tax(i: i64, c: i64, s: i64, cess: i64) -> Gstr3bTaxAmounts {
    Gstr3bTaxAmounts {
        integrated: Paise::new(i),
        central: Paise::new(c),
        state_ut: Paise::new(s),
        cess: Paise::new(cess),
    }
}

/// The working of the 3B table test: every row has its own figure.
fn working_with_every_row() -> Gstr3bWorking {
    Gstr3bWorking {
        gstin: gstin(),
        period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
        pack_version: "2026.1".to_owned(),
        outward_taxable_value: Paise::new(15_000_000),
        outward_tax: tax(900_000, 450_000, 450_000, 0),
        outward_vouchers: Vec::new(),
        itc_all_other: tax(2_952_000, 0, 0, 1_000),
        itc_vouchers: Vec::new(),
        itc_not_claimable: tax(0, 9_000, 9_000, 0),
        itc_permanent_reversal: tax(0, 9_000, 9_000, 0),
        itc_available_all_other: tax(2_952_000, 9_000, 9_000, 1_000),
        itc_table_4: Outcome::Value(ItcTable4 {
            reverse_charge: tax(0, 45_000, 45_000, 0),
            all_other: tax(2_952_000, 9_000, 9_000, 1_000),
            reversed_permanently: tax(0, 9_000, 9_000, 0),
            net_before_4b2: tax(2_952_000, 45_000, 45_000, 1_000),
            reversed_other: Gstr3bTaxAmounts::default(),
            reclaimed: Gstr3bTaxAmounts::default(),
            ineligible_other: Gstr3bTaxAmounts::default(),
            reversed_rule_37: no_frequency(),
            reclaimable: no_frequency(),
        }),
        outward_nil_exempt_value: Paise::new(40_000),
        outward_non_gst_value: Paise::new(70_000),
        other_outward_vouchers: vec![],
        zero_rated_value: Paise::new(200_000),
        zero_rated_tax: tax(18_000, 0, 0, 500),
        zero_rated_vouchers: vec![],
        inter_state_supplies: Outcome::Value(vec![InterStateSupply {
            recipient: InterStateRecipient::Unregistered,
            place_of_supply: StateCode::new(24).unwrap(),
            taxable_value: Paise::new(30_000),
            igst: Paise::new(5_400),
        }]),
        inward_exempt: InwardExemptSupplies {
            exempt_nil_composition: InterIntra {
                inter_state: Paise::new(1_000),
                intra_state: Paise::new(2_000),
            },
            non_gst: InterIntra {
                inter_state: Paise::new(3_000),
                intra_state: Paise::new(4_000),
            },
        },
        reverse_charge_purchases: Vec::new(),
        inward_reverse_charge: Outcome::Value(InwardReverseCharge {
            taxable_value: Paise::new(500_000),
            tax: tax(0, 45_000, 45_000, 0),
            ..InwardReverseCharge::default()
        }),
        itc_reverse_charge: Outcome::Value(ItcReverseCharge {
            itc: tax(0, 45_000, 45_000, 0),
            ..ItcReverseCharge::default()
        }),
        ecommerce_pays: Outcome::Value(ledgerly_api::EcommercePays::default()),
        comparison: None,
    }
}

#[test]
#[allow(clippy::too_many_lines, reason = "the whole table, row by row")]
fn the_3b_table_places_the_engines_figures_in_the_mocks_rows() {
    // provenance: index.html, state gst.gstr3b: the 3.1(a) row with its taxable value and tax
    // heads and the provenance chip "sales vouchers"; 3.1(c) and 3.1(e) with a value and blank tax
    // cells (the GSTR-3B form has no tax columns there, GSTN GSTR-3B manual
    // https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm, read 2026-11-28); 3.1(d) with
    // value and tax; 3.1(b) "Zero rated (exports, SEZ)" with the chip "sales vouchers", a value
    // and IGST and blank CGST and SGST cells (the mock's row; a zero-rated supply is inter-State,
    // IGST Act s.7(5)(a)/(b), https://cbic-gst.gov.in/hindi/IGST-bill-e.html, read 2026-11-28, so
    // it has no central or state tax; the engine's cess is drawn); 3.2 as a sub-heading with the
    // chip "sales vouchers" and one indented row per recipient kind and place of supply, the
    // place written as its code and name, with value and IGST (FORM GSTR-3B table 3.2 columns,
    // CBIC Circular 170/02/2022-GST para 3.2, read 2026-11-28); then the "4 Eligible ITC" sub-heading, the indented 4(A)(3) row and the
    // indented "In your books" row (4(A)(5)) with the chip "purchase vouchers", both with the
    // ineligible credit in them, then 4(B)(1) with the chip "purchase vouchers" and 4(C) "before
    // 4(B)(2)" (the mock's rows; CBIC Circular 170/02/2022-GST paras 4.3 A, B and D, read
    // 2026-11-28: 4(A) holds ineligible credit, s.17(5) credit is reversed in 4(B)(1), 4(C) =
    // 4(A) - 4(B)). The figures are the engine's `itc_table_4`. The mock's IMS, deemed, 6.1 and cash rows have no engine
    // figure (engine items E-1 and E-3) and are not drawn. Cess stays as a column because the
    // engine has a figure for it. Table 5 follows the credit as a sub-heading with the chip
    // "purchase vouchers" and four indented value rows, row (a) and row (b) each inter-State and
    // intra-State (GSTN manual "Create and Submit GSTR-3B", read 2026-11-28; the mock's rows).
    // Every amount is the working's own; nothing is added.
    let w = working_with_every_row();
    assert_eq!(
        look::gstr3b_lines(&w),
        vec![
            Line3b::Row {
                label: "3.1(a) Outward taxable supplies",
                source: Some("sales vouchers"),
                indent: false,
                taxable: Some(Paise::new(15_000_000)),
                tax: [
                    Paise::new(900_000),
                    Paise::new(450_000),
                    Paise::new(450_000),
                    Paise::ZERO
                ],
            },
            Line3b::ZeroRated {
                label: "3.1(b) Zero rated (exports, SEZ)",
                source: Some("sales vouchers"),
                value: Paise::new(200_000),
                igst: Paise::new(18_000),
                cess: Paise::new(500),
            },
            Line3b::ValueOnly {
                label: "3.1(c) Nil rated and exempted",
                source: Some("sales vouchers"),
                value: Paise::new(40_000),
            },
            Line3b::Row {
                label: "3.1(d) Inward supplies liable to reverse charge",
                source: Some("purchase vouchers"),
                indent: false,
                taxable: Some(Paise::new(500_000)),
                tax: [
                    Paise::ZERO,
                    Paise::new(45_000),
                    Paise::new(45_000),
                    Paise::ZERO
                ],
            },
            Line3b::ValueOnly {
                label: "3.1(e) Non-GST outward supplies",
                source: Some("sales vouchers"),
                value: Paise::new(70_000),
            },
            Line3b::SubSourced {
                label: "3.2 Inter-State supplies to unregistered, composition and UIN holders",
                source: "sales vouchers",
            },
            Line3b::Place {
                recipient: "Unregistered persons",
                place: StateCode::new(24).unwrap(),
                value: Paise::new(30_000),
                igst: Paise::new(5_400),
            },
            Line3b::Sub("4 Eligible ITC"),
            Line3b::Row {
                label: "Reverse charge, 4(A)(3)",
                source: Some("purchase vouchers"),
                indent: true,
                taxable: None,
                tax: [
                    Paise::ZERO,
                    Paise::new(45_000),
                    Paise::new(45_000),
                    Paise::ZERO
                ],
            },
            Line3b::Row {
                label: "In your books",
                source: Some("purchase vouchers"),
                indent: true,
                taxable: None,
                tax: [
                    Paise::new(2_952_000),
                    Paise::new(9_000),
                    Paise::new(9_000),
                    Paise::new(1_000)
                ],
            },
            Line3b::Row {
                label: "4(B)(1) Reversed: s.17(5), rules 38, 42 and 43",
                source: Some("purchase vouchers"),
                indent: true,
                taxable: None,
                tax: [
                    Paise::ZERO,
                    Paise::new(9_000),
                    Paise::new(9_000),
                    Paise::ZERO
                ],
            },
            Line3b::Row {
                label: "4(C) Net ITC, before 4(B)(2)",
                source: None,
                indent: true,
                taxable: None,
                tax: [
                    Paise::new(2_952_000),
                    Paise::new(45_000),
                    Paise::new(45_000),
                    Paise::new(1_000)
                ],
            },
            Line3b::SubSourced {
                label: "5 Exempt, nil and non-GST inward supplies",
                source: "purchase vouchers",
            },
            Line3b::ValueIndented {
                label: "Composition, exempt and nil rated, inter-State",
                value: Paise::new(1_000),
            },
            Line3b::ValueIndented {
                label: "Composition, exempt and nil rated, intra-State",
                value: Paise::new(2_000),
            },
            Line3b::ValueIndented {
                label: "Non-GST, inter-State",
                value: Paise::new(3_000),
            },
            Line3b::ValueIndented {
                label: "Non-GST, intra-State",
                value: Paise::new(4_000),
            },
        ]
    );
}

#[test]
fn a_reverse_charge_table_the_engine_cannot_work_out_is_left_out_of_the_table() {
    // provenance: derived (rule "never a wrong number"): an `Unsupported` 3.1(d) or 4(A)(3) has no
    // figure to draw, so the row is not drawn; the reason is a note under the table (worker.rs,
    // `reverse_charge_figures`). A blank row would read as nil. Table 4 is then `Unsupported` too
    // (4(C) adds 4(A)(3)), so 4(B)(1) and 4(C) are not drawn either, and the credit rows are the
    // claimable credit in the books and the credit not claimed, which carry no 4(A) number.
    let w = Gstr3bWorking {
        gstin: gstin(),
        period: Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap(),
        pack_version: "2026.1".to_owned(),
        outward_taxable_value: Paise::ZERO,
        outward_tax: tax(0, 0, 0, 0),
        outward_vouchers: Vec::new(),
        itc_all_other: tax(0, 0, 0, 0),
        itc_vouchers: Vec::new(),
        itc_not_claimable: tax(0, 0, 0, 0),
        itc_permanent_reversal: tax(0, 0, 0, 0),
        itc_available_all_other: tax(0, 0, 0, 0),
        itc_table_4: Outcome::unsupported("reverse charge", "test"),
        outward_nil_exempt_value: Paise::ZERO,
        outward_non_gst_value: Paise::ZERO,
        other_outward_vouchers: vec![],
        zero_rated_value: Paise::ZERO,
        zero_rated_tax: Gstr3bTaxAmounts::default(),
        zero_rated_vouchers: vec![],
        inter_state_supplies: Outcome::Value(vec![]),
        inward_exempt: InwardExemptSupplies::default(),
        reverse_charge_purchases: Vec::new(),
        inward_reverse_charge: Outcome::unsupported("reverse charge", "test"),
        itc_reverse_charge: Outcome::unsupported("reverse charge", "test"),
        ecommerce_pays: Outcome::Value(ledgerly_api::EcommercePays::default()),
        comparison: None,
    };
    let labels: Vec<&str> = look::gstr3b_lines(&w)
        .iter()
        .map(|l| match l {
            Line3b::Sub(label)
            | Line3b::SubSourced { label, .. }
            | Line3b::Row { label, .. }
            | Line3b::ValueOnly { label, .. }
            | Line3b::ZeroRated { label, .. }
            | Line3b::ValueIndented { label, .. }
            | Line3b::Empty(label)
            | Line3b::Total { label, .. } => *label,
            Line3b::Place { recipient, .. } => *recipient,
        })
        .collect();
    assert_eq!(
        labels,
        vec![
            "3.1(a) Outward taxable supplies",
            "3.1(b) Zero rated (exports, SEZ)",
            "3.1(c) Nil rated and exempted",
            "3.1(e) Non-GST outward supplies",
            "3.2 Inter-State supplies to unregistered, composition and UIN holders",
            "None in this period",
            "4 Eligible ITC",
            "In your books",
            "Blocked or ineligible, not claimed",
            "5 Exempt, nil and non-GST inward supplies",
            "Composition, exempt and nil rated, inter-State",
            "Composition, exempt and nil rated, intra-State",
            "Non-GST, inter-State",
            "Non-GST, intra-State",
        ]
    );
}

#[test]
fn a_table_3_2_the_engine_cannot_work_out_is_left_out_of_the_table() {
    // provenance: derived (rule "never a wrong number"): an `Unsupported` 3.2 has no rows to
    // draw, and "None in this period" would read as nil, so neither its heading nor a row is
    // drawn; the reason is a note under the table (worker.rs).
    let mut w = working_with_every_row();
    w.inter_state_supplies = Outcome::unsupported("GSTR-3B table 3.2", "test");
    let lines = look::gstr3b_lines(&w);
    assert!(
        !lines.iter().any(|l| matches!(
            l,
            Line3b::SubSourced { label, .. } if label.starts_with("3.2")
        ) || matches!(l, Line3b::Place { .. } | Line3b::Empty(_))),
        "{lines:?}"
    );
}

#[test]
fn the_3b_table_has_the_mocks_columns_and_cess() {
    // provenance: index.html:1679: Table, Taxable, IGST, CGST, SGST. Derived: Cess is added
    // because the engine works it out (`Gstr3bTaxAmounts::cess`) and a figure is never dropped.
    assert_eq!(
        look::GSTR3B_COLUMNS,
        ["Table", "Taxable", "IGST", "CGST", "SGST", "Cess"]
    );
}

// ---- the 2B and IMS tab before anything is imported ---------------------------------------------

#[test]
fn the_empty_2b_tab_says_what_to_download_and_offers_the_import() {
    // provenance: index.html:1692 (the mock's recon-empty): the title is "No 2B file for
    // November yet", the sentence names Returns, GSTR-2B and the period, and says the file is
    // chosen with Ctrl+O and that nothing is sent anywhere. The "Drop it here" words are left
    // out because the screen takes no dropped files (design/PARITY-GAPS.md).
    let (title, sentence) = look::recon_empty("November 2026");
    assert_eq!(title, "No 2B file for November yet");
    assert!(sentence.contains("GSTR-2B"), "{sentence}");
    assert!(sentence.contains("November 2026"), "{sentence}");
    assert!(sentence.contains("Ctrl+O"), "{sentence}");
    assert!(sentence.contains("nothing is sent anywhere"), "{sentence}");
    assert!(!sentence.contains("E-3"), "{sentence}");
}

// ---- Enter opens the voucher --------------------------------------------------------------------

fn enter() -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        ..RawInput::default()
    }
}

#[test]
fn enter_on_a_gstr1_row_opens_its_voucher() {
    // provenance: index.html:1720-1721: Enter on a GSTR-1 row opens it (`go(r.dataset.go)`), and
    // the key bar says "Enter Open". Bug found 2026-11-23: the screen recorded the voucher
    // (`take_drill_request`) but nothing took the request, so Enter did nothing in the app. The
    // screen now opens the voucher itself, as the day book does (`VoucherViewScreen`).
    let mut s = GstScreen::new("November 2026", None);
    s.switch_tab(GstTab::Gstr1);
    s.set_gstr1(Feed::Loaded(vec![ExceptionItem {
        bucket: Bucket::NeedsCorrection,
        title: "Voucher 3".to_owned(),
        detail: "no HSN code".to_owned(),
        voucher: Some(VoucherId(3)),
    }]));
    let ctx = egui::Context::default();
    let mut app = AppCtx::default();
    let mut action = ScreenAction::Stay;
    // egui may run the closure twice (input only in the first pass); keep the first action.
    let out = ctx.run_ui(enter(), |ui| {
        let a = s.ui(ui, &mut app);
        if matches!(action, ScreenAction::Stay) {
            action = a;
        }
    });
    out.drop_without_applying_deltas();
    let ScreenAction::Push(pushed) = action else {
        panic!("Enter did not open the voucher");
    };
    assert!(
        pushed
            .title(&ledgerly_app::i18n::Tr::default())
            .contains('3'),
        "{}",
        pushed.title(&ledgerly_app::i18n::Tr::default())
    );
}

// ---- a feed that is not loaded or unsupported is one card ---------------------------------------

/// Every string painted in one frame of `s`.
fn painted_text(s: &mut GstScreen) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut app = AppCtx::default();
    let out = ctx.run_ui(RawInput::default(), |ui| {
        let _action = s.ui(ui, &mut app);
    });
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            texts.push(t.galley.text().to_owned());
        }
    }
    out.drop_without_applying_deltas();
    texts
}

#[test]
fn a_gstr1_feed_not_loaded_is_one_card_with_a_heading_and_the_message() {
    // provenance: design/mock-v2/index.html `gstNotReady` (lines 2414-2423): one card with the
    // heading "GSTR-1, <period>" and one message, no tiles, table head or side card.
    let mut s = GstScreen::new("November 2026", None);
    s.switch_tab(GstTab::Gstr1);
    let texts = painted_text(&mut s);
    assert!(
        texts.iter().any(|t| t == "GSTR-1, November 2026"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "Not loaded for this period yet."),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Voucher"),
        "no table head: {texts:?}"
    );
}

#[test]
fn a_gstr3b_feed_not_loaded_is_one_card_with_a_heading_and_the_message() {
    // provenance: the same mock function, "GSTR-3B working, <period>".
    let mut s = GstScreen::new("November 2026", None);
    s.switch_tab(GstTab::Gstr3b);
    let texts = painted_text(&mut s);
    assert!(
        texts.iter().any(|t| t == "GSTR-3B working, November 2026"),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Read this before filing"),
        "no side card: {texts:?}"
    );
}

#[test]
fn with_table_4_unsupported_in_your_books_is_still_the_4_a_5_credit_before_reversal() {
    // provenance: derived — "In your books" is the books' 4(A)(5), which holds ineligible credit
    // (CBIC Circular 170/02/2022-GST para 4.3 A, read 2026-11-28), and the engine works it out
    // as `itc_available_all_other` even when table 4 is `Unsupported`. So the row reads the same
    // figure whether or not 4(B)(1) and 4(C) can be drawn: 29,520.00 IGST, 90.00 CGST, 90.00
    // SGST and 10.00 cess here, not the claimable 29,520.00 / 0 / 0 / 10.00.
    let mut w = working_with_every_row();
    w.itc_table_4 = Outcome::unsupported("GSTR-3B table 4", "test");
    let books = look::gstr3b_lines(&w)
        .into_iter()
        .find(|l| matches!(l, Line3b::Row { label, .. } if *label == "In your books"));
    assert_eq!(
        books,
        Some(Line3b::Row {
            label: "In your books",
            source: Some("purchase vouchers"),
            indent: true,
            taxable: None,
            tax: [
                Paise::new(2_952_000),
                Paise::new(9_000),
                Paise::new(9_000),
                Paise::new(1_000)
            ],
        })
    );
}

#[test]
fn the_2b_tab_says_a_record_with_no_ims_action_is_deemed_accepted() {
    // provenance: derived. The mock's 2B side note (index.html, `SCREENS.gst` recon) reads "IMS
    // actions are yours. Ledgerly records them and lists them for you to apply on the portal. A
    // record with no action by 2B generation is deemed accepted." The rule is GSTN's IMS FAQ 10
    // (tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm, read 2026-12-06): records with
    // "No Action" are deemed accepted at the time of GSTR-2B generation.
    assert_eq!(
        look::IMS_NOTE,
        "IMS actions are yours. Ledgerly records them and lists them for you to apply on the \
         portal. A record with no action by 2B generation is deemed accepted."
    );
}
