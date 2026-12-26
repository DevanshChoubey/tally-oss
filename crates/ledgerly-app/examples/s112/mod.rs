//! The bill photo states of round s112 (mock `ai.purchase-bill.bill-*` and `.read-before`): the
//! fixture bill `rupa-bill.png` read by the real bill reader, worked out by the engine, with the
//! person's answers typed and clicked.

use ledgerly_api::{Api, BillEdits, DraftEdits, FixedAnswers, OcrOutput, Proposal};
use ledgerly_core::{CancelToken, Outcome, StateCode};

use super::{
    BILL_PNG, Fixture, Key, Modifiers, NONE, Path, Shot, godavari_assistant_file,
    godavari_bill_lines, shot,
};

/// The English table: a shot names a widget in English, whatever language it is taken in.
const ENGLISH: &str = include_str!("../../assets/i18n/en.toml");

/// `name` in every wording the shot's language can give it (`Taxable Value: Choose a ledger` is
/// put together of two). Empty in English, where the name is the one on the screen.
pub(super) fn in_words_shown(name: &str) -> Vec<String> {
    let tr = ledgerly_app::i18n::current();
    if tr.code() == "en" {
        return Vec::new();
    }
    let wordings = |part: &str| {
        let ends = format!(" = \"{part}\"");
        let keys = ENGLISH.lines().filter_map(|l| l.strip_suffix(&ends));
        let mut words: Vec<String> = keys.map(|key| tr.t(key.trim_matches('"'))).collect();
        words.push(part.to_owned());
        words
    };
    let mut out = wordings(name);
    if let Some((left, right)) = name.split_once(": ") {
        let rights = wordings(right);
        for left in wordings(left) {
            out.extend(rights.iter().map(|right| format!("{left}: {right}")));
        }
    }
    out
}

/// The line with the bill's printed total, and that line with two digits changed places.
const TOTAL: &str = "Total 80,240.00";
const OTHER_TOTAL: &str = "Total 80,420.00";
const BY_LEDGER: &str = "Enter the value on a ledger and keep these rows out of stock";

/// The sample company with a reader that returns the bill's lines after `change`.
fn with_lines(dir: &Path, change: impl Fn(&mut OcrOutput)) -> Api {
    let mut lines = godavari_bill_lines(930);
    change(&mut lines);
    let mut api = godavari_assistant_file(dir);
    api.set_ai_tier(ledgerly_api::AiTier::Local).unwrap();
    api.attach_assistant(Box::new(FixedAnswers::new().with_document(lines)));
    api
}

/// The bill with its table read cell by cell, as an OCR engine that splits columns gives it.
pub(super) fn rows_file(dir: &Path) -> Api {
    let cells: [(&str, [u32; 4]); 15] = [
        ("Description", [30, 267, 99, 14]),
        ("HSN", [201, 267, 27, 14]),
        ("Qty", [255, 267, 27, 14]),
        ("Rate", [318, 267, 36, 14]),
        ("Amount", [391, 267, 54, 14]),
        ("HDPE PIPE COIL 32MM", [30, 297, 171, 11]),
        ("3917", [210, 297, 36, 11]),
        ("20", [273, 297, 18, 11]),
        ("2500.00", [300, 297, 63, 11]),
        ("50000.00", [382, 297, 72, 11]),
        ("BALL VALVE 2\" PVC", [30, 321, 153, 11]),
        ("8481", [210, 321, 36, 11]),
        ("100", [264, 321, 27, 11]),
        ("180.00", [309, 321, 54, 11]),
        ("18000.00", [382, 321, 72, 11]),
    ];
    with_lines(dir, |ocr| {
        let line = ocr.lines[0].clone();
        ocr.lines.retain(|l| ![267, 297, 321].contains(&l.bbox[1]));
        ocr.lines.extend(cells.iter().map(|(text, bbox)| {
            let mut cell = line.clone();
            (*text).clone_into(&mut cell.text);
            cell.bbox = *bbox;
            cell
        }));
    })
}

/// The bill printed with another total.
pub(super) fn total_file(dir: &Path) -> Api {
    with_lines(dir, |ocr| {
        for line in ocr.lines.iter_mut().filter(|l| l.text == TOTAL) {
            OTHER_TOTAL.clone_into(&mut line.text);
        }
    })
}

/// The bill of a supplier the books do not have.
pub(super) fn stranger_file(dir: &Path) -> Api {
    with_lines(dir, |ocr| {
        for line in &mut ocr.lines {
            line.text = line
                .text
                .replace("RUPA POLYMERS", "TAPI PLASTICS")
                .replace("Rupa Polymers", "Tapi Plastics")
                .replace("24ZZZZZ0004Z1ZS", super::gstin("24ZZZZZ0077Z1Z").as_str());
        }
    })
}

fn read(api: &mut Api) -> (ledgerly_core::EventSeq, Box<ledgerly_api::VoucherDraft>) {
    let bytes = std::fs::read(BILL_PNG).unwrap();
    let read = api.read_bill_photo(&bytes, "IMG_2041.png", &CancelToken::new());
    let ledgerly_api::BillRead::Drafted {
        id,
        proposal: Proposal::VoucherDraft(draft),
        ..
    } = read.unwrap()
    else {
        panic!("the bill is drafted")
    };
    (id, draft)
}

/// The file read once already, its draft waiting.
pub(super) fn before_file(dir: &Path) -> Api {
    let mut api = with_lines(dir, |_| {});
    let _ = read(&mut api);
    api
}

/// The bill in the books already: accepted from a photo of its own.
pub(super) fn again_file(dir: &Path) -> Api {
    let mut api = with_lines(dir, |_| {});
    let (id, draft) = read(&mut api);
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are read")
    };
    let purchases = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Purchases");
    let value = draft.lines.iter().position(|l| l.ledger.is_none());
    let edits = DraftEdits {
        place_of_supply: Some(StateCode::new(27).unwrap()),
        line_ledgers: vec![(value.unwrap(), purchases.unwrap().id)],
        bill: BillEdits {
            by_ledger: true,
            ..BillEdits::default()
        },
        ..DraftEdits::default()
    };
    match api.accept_ai_draft(id, &edits).unwrap() {
        Outcome::Value(ledgerly_api::Accepted::Posted(_)) => {}
        other @ (Outcome::Value(_) | Outcome::Unsupported(_)) => {
            panic!("the first bill is posted: {other:?}")
        }
    }
    // The second photo is another file of the same bill: the reader knows it by its lines.
    let mut ocr = godavari_bill_lines(930);
    ocr.doc_hash = super::sha256_of(AGAIN_PNG);
    api.attach_assistant(Box::new(FixedAnswers::new().with_document(ocr)));
    api
}

/// The same photo saved again, with other bytes.
const AGAIN_PNG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/fixtures/rupa-bill-again.png"
);

fn read_of(state: &'static str, file: &'static str, company: Fixture) -> Shot {
    shot(state, &[(Key::K, Modifiers::COMMAND)])
        .query("Purchase from bill photo")
        .then(&[(Key::Enter, NONE)])
        .wait(30)
        .type_text(file)
        .press(&[(Key::Enter, NONE)])
        .wait(40)
        .on(company)
        .ai_on()
}

/// Gives the place of supply and puts the bill's value on the Purchases ledger.
fn on_purchases(shot: Shot) -> Shot {
    valued(placed(shot))
}

/// Confirms the five values that wait on the bill whose total is another: the printed place, the
/// value, the tax and the total, on the supplier's line and as the bill's.
fn looked_at(mut shot: Shot) -> Shot {
    for _ in 0..5 {
        shot = shot.press(&[(Key::Space, NONE)]).wait(30);
    }
    shot
}

fn valued(shot: Shot) -> Shot {
    shot.click_named_scrolling(BY_LEDGER, "Place of supply")
        .wait(20)
        .click_named_scrolling("Taxable Value: Choose a ledger", "Place of supply")
        .wait(10)
        .type_text("Purchases")
        .press(&[(Key::Enter, NONE)])
        .wait(30)
}

fn placed(shot: Shot) -> Shot {
    shot.click_named("Place of supply")
        .type_text("27")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
}

pub(super) fn shots() -> Vec<Shot> {
    let bar = "Draft purchase";
    let title = "Purchase from bill photo";
    vec![
        on_purchases(read_of(
            "ai.purchase-bill.bill-ready",
            BILL_PNG,
            Fixture::GodavariBill,
        ))
        .expect_bar(title, bar),
        placed(read_of(
            "ai.purchase-bill.bill-items",
            BILL_PNG,
            Fixture::GodavariBillRows,
        ))
        .expect_bar(title, bar),
        valued(looked_at(read_of(
            "ai.purchase-bill.bill-mismatch",
            BILL_PNG,
            Fixture::GodavariBillTotal,
        )))
        .expect_bar(title, bar),
        on_purchases(read_of(
            "ai.purchase-bill.bill-duplicate",
            AGAIN_PNG,
            Fixture::GodavariBillAgain,
        ))
        .expect_bar(title, bar),
        read_of(
            "ai.purchase-bill.bill-new-supplier",
            BILL_PNG,
            Fixture::GodavariBillStranger,
        )
        .expect_bar(title, bar),
        read_of(
            "ai.purchase-bill.read-before",
            BILL_PNG,
            Fixture::GodavariBillBefore,
        )
        .expect_bar(title, "Read before"),
    ]
}
