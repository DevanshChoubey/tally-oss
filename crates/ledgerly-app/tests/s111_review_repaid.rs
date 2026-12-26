//! S111, review of the round: the TDS card (Alt+T) asks whether a sum the party paid back of an
//! advance counts towards the year's limits, the answer is kept with the voucher, and the receipt of
//! such a sum says beforehand that the question will come.
//!
//! Provenance: `derived`. An advance of 20,000 to a firm is paid back whole; bills of 30,000 follow.
//! No tax on one sum of Rs 30,000 or less while the year's sums stay at Rs 1,00,000 or less, else 2% on
//! all (2025 Act s.393(1) Table Sl. 6(i), as `s25_tds_journal_card.rs` cites it). At the third bill the
//! year is 1,10,000 with the advance (2% = 2,200) and 90,000 without it (nil).

#![allow(
    clippy::inconsistent_digit_grouping,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::tds::masters::TdsLedgerRole;
use ledgerly_api::tds::rules::{DeducteeType, NonResidentAnswers, PaidBack, PayeeAge, TdsNature};
use ledgerly_api::tds::voucher::{ADVANCE_REPAID_KEY, ADVANCE_TDS_KEY, AdvanceTds};
use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::{DraftRow, LedgerRef, RefDraft, VoucherEntryScreen};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen, ScreenAction};
use ledgerly_core::{
    Clock, Date, DrCr, FinancialYear, LedgerId, Outcome, Paise, Pan, SignedAmount, VoucherId,
};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books, LedgerLine, LineRare,
    Voucher, VoucherMode, VoucherRare, VoucherStatus,
};
use ledgerly_sample::tds::{BANK, CONTRACT_CHARGES, CONTRACTOR};
use time::OffsetDateTime;
use time::macros::date;

const FIRM: &str = "Nandi Works";

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Band(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn type_of(books: &Books, base: BaseVoucherKind) -> ledgerly_core::VoucherTypeId {
    books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

/// A ledger, its amount, and the bill reference of the whole of it.
type Typed<'a> = (LedgerId, SignedAmount, Option<(BillRefKind, &'a str)>);

fn save(
    api: &mut Api,
    base: BaseVoucherKind,
    on: Date,
    lines: &[Typed<'_>],
    extra: BTreeMap<String, String>,
) {
    let type_id = type_of(&books_of(api), base);
    let mut rare = VoucherRare::new();
    rare.extra = extra.into();
    let v = Voucher {
        id: VoucherId(0),
        type_id,
        number: None,
        rare,
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: String::new().into(),
        ledger_lines: lines
            .iter()
            .map(|(ledger, amount, bill)| LedgerLine {
                ledger: *ledger,
                amount: *amount,
                bills: bill
                    .map_or_default(|(kind, name)| {
                        vec![BillAllocation {
                            kind,
                            name: name.to_owned(),
                            due_date: None,
                            credit_days: None,
                            amount: *amount,
                        }]
                    })
                    .into(),
                cost: Vec::new().into(),
                rare: LineRare::new(),
            })
            .collect::<Vec<_>>()
            .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    let v = match api.apply_tax_at_source(v).unwrap() {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let posted = api.execute(Command::PostVoucher(v)).unwrap();
    assert!(matches!(posted, Outcome::Value(_)), "{posted:?}");
}

/// The TDS sample with one more firm, paid 20,000 in advance on 1 August 2026.
fn file(name: &str) -> (Api, LedgerId) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let mut api =
        ledgerly_sample::tds::create_tds(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let mut firm = books_of(&api)
        .masters
        .ledgers
        .get(&CONTRACTOR)
        .unwrap()
        .clone();
    firm.id = LedgerId(0);
    FIRM.clone_into(&mut firm.name);
    firm.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    firm.opening = SignedAmount::dr(Paise::ZERO);
    if let Some(p) = firm.party.as_mut() {
        p.pan = Some(Pan::parse("AAAFN1234K").unwrap());
    }
    let made = api.execute(Command::CreateLedger(firm)).unwrap();
    assert!(matches!(made, Outcome::Value(_)), "{made:?}");
    let id = books_of(&api)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == FIRM)
        .unwrap()
        .id;
    let role = TdsLedgerRole::Deductee {
        deductee: DeducteeType::Firm,
        certificates: Vec::new(),
        age: PayeeAge::NotRecorded,
        non_filer_years: BTreeMap::new(),
        non_resident: NonResidentAnswers::default(),
    };
    assert_eq!(
        api.set_tds_ledger_role(id, Some(&role)).unwrap(),
        Outcome::Value(())
    );
    let sum = Paise::new(20_000_00);
    let answers = AdvanceTds {
        nature: TdsNature::Contractor,
        includes_gst: false,
    };
    save(
        &mut api,
        BaseVoucherKind::Payment,
        date!(2026 - 08 - 01),
        &[
            (
                id,
                SignedAmount::dr(sum),
                Some((BillRefKind::Advance, "ADV-1")),
            ),
            (BANK, SignedAmount::cr(sum), None),
        ],
        BTreeMap::from([(ADVANCE_TDS_KEY.to_owned(), answers.to_text().unwrap())]),
    );
    (api, id)
}

fn row(ledger: LedgerId, text: &str, side: DrCr, amount: &str) -> DraftRow {
    let mut row = DraftRow::empty(side);
    row.ledger = Some(LedgerRef::Chosen(ledger));
    text.clone_into(&mut row.ledger_text);
    amount.clone_into(&mut row.amount_text);
    row
}

fn screen(
    api: Api,
    base: BaseVoucherKind,
    on: Date,
    rows: Vec<DraftRow>,
) -> (VoucherEntryScreen, AppCtx) {
    let books = books_of(&api);
    let fy = FinancialYear::april(2026).unwrap();
    let mut s = VoucherEntryScreen::open(&books, type_of(&books, base), fy, on)
        .unwrap()
        .value()
        .unwrap();
    s.draft_mut().rows = rows;
    let app = AppCtx {
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    (s, app)
}

/// Runs frames until one paints `until`, `events` going into the second; returns its texts.
fn until(
    s: &mut VoucherEntryScreen,
    app: &mut AppCtx,
    events: &[Event],
    until: &str,
) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut painted = Vec::new();
    for i in 0..400 {
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1600.0),
            )),
            events: if i == 1 { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _stay: ScreenAction = s.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if i > 1 && painted.iter().any(|p| p.contains(until)) {
            return painted;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no \"{until}\" in {painted:?}");
}

fn alt_t() -> Event {
    Event::Key {
        key: Key::T,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn the_card_asks_and_the_answer_is_kept_with_the_bill() {
    let (mut api, firm) = file("s111_review_repaid_bill.ledgerly");
    let back = Paise::new(20_000_00);
    save(
        &mut api,
        BaseVoucherKind::Receipt,
        date!(2026 - 08 - 05),
        &[
            (BANK, SignedAmount::dr(back), None),
            (
                firm,
                SignedAmount::cr(back),
                Some((BillRefKind::Against, "ADV-1")),
            ),
        ],
        BTreeMap::new(),
    );
    let bill = Paise::new(30_000_00);
    for (on, name) in [
        (date!(2026 - 08 - 10), "N-1"),
        (date!(2026 - 08 - 20), "N-2"),
    ] {
        save(
            &mut api,
            BaseVoucherKind::Journal,
            on,
            &[
                (CONTRACT_CHARGES, SignedAmount::dr(bill), None),
                (firm, SignedAmount::cr(bill), Some((BillRefKind::New, name))),
            ],
            BTreeMap::new(),
        );
    }
    let mut party = row(firm, FIRM, DrCr::Cr, "30000");
    party.refs = vec![RefDraft {
        kind_text: "New".to_owned(),
        name: "N-3".to_owned(),
        amount_text: "30000".to_owned(),
        due_text: String::new(),
    }];
    party.bills_done = true;
    let rows = vec![
        row(CONTRACT_CHARGES, "Contract charges", DrCr::Dr, "30000"),
        party,
    ];
    let (mut s, mut app) = screen(api, BaseVoucherKind::Journal, date!(2026 - 09 - 01), rows);
    let painted = until(
        &mut s,
        &mut app,
        &[alt_t()],
        "Leave out what was paid back: tax 0.00",
    );
    let counted = "Count what was paid back: tax 2,200.00";
    assert!(painted.iter().any(|p| p == counted), "{painted:?}");
    s.set_paid_back(PaidBack::LeftOut);
    until(&mut s, &mut app, &[], "Below the threshold");
    s.save(&app.books.as_ref().unwrap().masters);
    let kept = s
        .take_save_request()
        .unwrap_or_else(|| panic!("not saved: {:?}", s.error_text()));
    assert_eq!(
        kept.rare.extra.get(ADVANCE_REPAID_KEY).map(String::as_str),
        Some("left_out")
    );
    // The next voucher starts with no answer of its own.
    s.confirm_saved();
    assert_eq!(s.paid_back_taxes(), None);
}

#[test]
fn the_receipt_of_an_advance_paid_back_warns_of_the_question() {
    let (api, firm) = file("s111_review_repaid_receipt.ledgerly");
    let mut party = row(firm, FIRM, DrCr::Cr, "20000");
    party.refs = vec![RefDraft {
        kind_text: "Agst Ref".to_owned(),
        name: "ADV-1".to_owned(),
        amount_text: "20000".to_owned(),
        due_text: String::new(),
    }];
    party.bills_done = true;
    let rows = vec![row(BANK, "Bhima Co-op Bank A/c", DrCr::Dr, "20000"), party];
    let (mut s, mut app) = screen(api, BaseVoucherKind::Receipt, date!(2026 - 08 - 05), rows);
    s.draft_mut().double_entry = false;
    let warning = "This receipt pays back an advance.";
    until(&mut s, &mut app, &[], warning);
    s.confirm_saved();
    let said = s.info_text().unwrap_or_default();
    assert!(said.contains(warning), "{said}");
}
