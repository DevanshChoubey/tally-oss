//! Round s111 review: a customer debit note on an export in the annual return and in the amendment
//! table of notes.
//!
//! provenance: derived. FORM GSTR-9 (`ledgerly_gst::gstr9`): 4J has the debit notes on supplies of 4B to
//! 4E, exports with payment (4C) among them, and 5I those on 5A to 5F, exports without payment (5A)
//! among them. Table 9C amends notes (`ledgerly_gst::gstr1_amend`). All data is fictional.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{Api, Command};
use ledgerly_core::{
    Clock, Decimal, FinancialYear, LedgerId, Outcome, Paise, Period, Qty, Rate, VoucherId,
};
use ledgerly_gst::gstr9::{Gstr9Working, Table4Row, Table5Row};
use ledgerly_model::{
    Address, BaseVoucherKind, GodownAllocation, InventoryLine, PartyDetails, RegistrationType,
    ReservedGroup, Voucher, VoucherMode,
};
use s23_fixture::{
    COMPANY, ITEM, MAIN, SALES, UNIT, company_file, gstin_of, invoice, note_of, ok, plain,
};
use time::macros::{date, datetime};

const ABROAD: LedgerId = LedgerId(42);

fn november() -> Period {
    Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap()
}

/// A company with a buyer in the United States.
fn books() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let abroad = ledgerly_model::Ledger {
        party: Some(PartyDetails {
            registration: RegistrationType::Overseas,
            gstin: None,
            pan: None,
            state: None,
            address: Address {
                lines: vec!["200 Market Street".to_owned(), "San Francisco".to_owned()],
                pincode: None,
                state: None,
                country: "United States".to_owned(),
            },
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        }),
        ..plain(ABROAD, "Pacific Imports", ReservedGroup::SundryDebtors)
    };
    ok(api.execute(Command::CreateLedger(abroad)));
    (dir, api)
}

/// Posts `draft` as `number` with its engine-built tax, stating the supply `option`.
fn post(api: &mut Api, number: &str, option: &str, mut draft: Voucher) -> Voucher {
    draft
        .rare
        .extra
        .insert("gst_supply_option".to_owned(), option.to_owned());
    let built = ok(api.invoice_gst(&draft));
    draft.ledger_lines = built.ledger_lines.into();
    draft.gst = Some(Box::new(built.stored));
    draft.number = Some(number.to_owned().into());
    ok(api.execute(Command::PostVoucher(draft))).posted.unwrap()
}

/// The sale INV/0001 to `buyer`, then the note DN/0001 raising it by 1,000.00, each of its option.
fn sale_and_note(
    api: &mut Api,
    buyer: LedgerId,
    pos: Option<u8>,
    (sale_option, note_option): (&str, &str),
) -> Voucher {
    let sale = note_of(BaseVoucherKind::Sales, buyer, pos, 10, 1_000_000);
    let _ = post(api, "INV/0001", sale_option, sale);
    let base = invoice(
        BaseVoucherKind::DebitNote,
        VoucherMode::ItemInvoice,
        buyer,
        pos,
        Vec::new(),
    );
    let mut note = Voucher {
        id: VoucherId(2),
        date: date!(2026 - 11 - 10),
        reference: Some("INV/0001".into()),
        reference_date: Some(date!(2026 - 10 - 05)),
        inventory_lines: vec![InventoryLine {
            refs: ledgerly_model::LineRefs::default(),
            item: ITEM,
            qty: Qty(Decimal::ZERO),
            unit: UNIT,
            rate: Rate(Decimal::ZERO),
            discount_percent: None,
            amount: Paise::new(100_000),
            ledger: Some(SALES),
            godowns: vec![GodownAllocation {
                godown: MAIN,
                batch: None,
                qty: Qty(Decimal::ZERO),
                amount: Paise::new(100_000),
            }],
        }]
        .into(),
        ..base
    };
    note.rare.customer_debit_note = true;
    post(api, "DN/0001", note_option, note)
}

fn amended(api: &Api, note: &Voucher) -> Command {
    let mut v = ok(api.books()).vouchers.get(&note.id).unwrap().clone();
    v.inventory_lines[0].amount = Paise::new(150_000);
    v.inventory_lines[0].godowns[0].amount = Paise::new(150_000);
    v.ledger_lines = Vec::new().into();
    v.gst = None;
    let built = ok(api.invoice_gst(&v));
    v.ledger_lines = built.ledger_lines.into();
    v.gst = Some(Box::new(built.stored));
    Command::AlterVoucher(v)
}

fn annual(api: &Api) -> Gstr9Working {
    let year = FinancialYear::containing(date!(2026 - 11 - 01)).unwrap();
    ok(api.gstr9(&gstin_of(COMPANY), year, date!(2027 - 04 - 30)))
}

#[test]
fn the_note_is_in_row_4j_or_5i_of_the_annual_return() {
    let (_dir, mut api) = books();
    let _ = sale_and_note(&mut api, ABROAD, None, ("with_payment", "with_payment"));
    let with = annual(&api);
    // derived: 1,000.00 with IGST 180.00 on the export of 10,000.00 with IGST 1,800.00.
    let Some(Outcome::Value(j)) = with.row4(Table4Row::J) else {
        panic!("{:?}", with.row4(Table4Row::J));
    };
    assert_eq!(
        (j.taxable, j.integrated),
        (Paise::new(100_000), Paise::new(18_000))
    );
    assert_eq!(with.row5(Table5Row::I), Some(&Outcome::Value(Paise::ZERO)));

    let (_dir, mut api) = books();
    let _ = sale_and_note(&mut api, ABROAD, None, ("under_lut", "under_lut"));
    let under = annual(&api);
    assert_eq!(
        under.row5(Table5Row::I),
        Some(&Outcome::Value(Paise::new(100_000)))
    );
}

#[test]
fn a_filed_note_on_an_export_is_amended_in_9c() {
    let (_dir, mut api) = books();
    let note = sale_and_note(&mut api, ABROAD, None, ("with_payment", "with_payment"));
    api.set_clock(Clock::Fixed(datetime!(2028-01-20 12:00 UTC)));
    let gstin = gstin_of(COMPANY);
    let _ = ok(api.record_gstr1_filed(&gstin, november(), date!(2026 - 12 - 10), None));
    let change = amended(&api, &note);
    ok(api.execute(change));
    let december = Period::new(date!(2026 - 12 - 01), date!(2026 - 12 - 31)).unwrap();
    let t = ok(api.gstr1_amendments(&gstin, december, date!(2027 - 01 - 10)));
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert_eq!(t.amendments.documents.len(), 1);
    assert_eq!(t.amendments.documents[0].table(), "9C");
    // derived: 1,500.00 - 1,000.00 = 500.00 more, with IGST 270.00 - 180.00 = 90.00 more.
    let d = t.differential().unwrap();
    assert_eq!((d.taxable, d.igst), (Paise::new(50_000), Paise::new(9_000)));
}
