//! Round s111 review: a refund voucher of an advance received in the year before.
//!
//! provenance: derived. CGST Rules, rule 51: a refund voucher has the number and date of the receipt
//! voucher, the refund and the tax paid on it. Neither the rule nor section 31(3)(e) sets a time limit, so
//! a refund after 31 March says the same as one before it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{ADVANCE_DESCRIPTION_KEY, ADVANCE_KEY, Api, Command, PageItem, PrintSetup};
use ledgerly_core::{DrCr, LedgerId, Paise, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, ReservedGroup,
    Voucher, VoucherMode,
};
use s23_fixture::{company_file, invoice, ok, party, plain};
use time::Date;
use time::macros::date;

const BUYER: LedgerId = LedgerId(41);
const CASH: LedgerId = LedgerId(42);
/// What each receipt is for.
const WHAT: &str = "Interior design of an office";

fn line(ledger: LedgerId, side: DrCr, paise: i64, bill: Option<(BillRefKind, &str)>) -> LedgerLine {
    let amount = SignedAmount {
        amount: Paise::new(paise),
        side,
    };
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: bill
            .map(|(kind, name)| BillAllocation {
                kind,
                name: name.to_owned(),
                due_date: None,
                credit_days: None,
                amount,
            })
            .into_iter()
            .collect::<Vec<_>>()
            .into(),
        cost: Vec::new().into(),
    }
}

/// The shared company with a bill-wise buyer in Karnataka and a cash ledger.
fn file() -> (tempfile::TempDir, Api) {
    let (dir, mut api) = company_file();
    let mut buyer = party(
        BUYER,
        "Billed Buyer",
        ReservedGroup::SundryDebtors,
        "29FGHIJ5678K1Z",
        29,
    );
    buyer.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    ok(api.execute(Command::CreateLedger(buyer)));
    ok(api.execute(Command::CreateLedger(plain(
        CASH,
        "Petty cash",
        ReservedGroup::CashInHand,
    ))));
    (dir, api)
}

fn cash_voucher(
    base: BaseVoucherKind,
    id: u64,
    number: &str,
    on: Date,
    lines: Vec<LedgerLine>,
) -> Voucher {
    let mut v = invoice(base, VoucherMode::AsVoucher, BUYER, None, lines);
    v.party = None;
    v.id = VoucherId(id);
    v.number = Some(number.to_owned().into());
    v.date = on;
    v
}

/// Posts receipt RV/1 of 11,800.00 on 10 October 2026 that opens the advance ADV-1, keeping `extra`.
fn receive(api: &mut Api, extra: &[(&str, &str)]) -> VoucherId {
    let mut v = cash_voucher(
        BaseVoucherKind::Receipt,
        2,
        "RV/1",
        date!(2026 - 10 - 10),
        vec![
            line(CASH, DrCr::Dr, 1_180_000, None),
            line(
                BUYER,
                DrCr::Cr,
                1_180_000,
                Some((BillRefKind::Advance, "ADV-1")),
            ),
        ],
    );
    for (key, value) in extra {
        v.rare.extra.insert((*key).to_owned(), (*value).to_owned());
    }
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id
}

/// Posts a payment of `paise` back to the buyer against ADV-1.
fn give_back(api: &mut Api, id: u64, number: &str, on: Date, paise: i64) -> VoucherId {
    let v = cash_voucher(
        BaseVoucherKind::Payment,
        id,
        number,
        on,
        vec![
            line(
                BUYER,
                DrCr::Dr,
                paise,
                Some((BillRefKind::Against, "ADV-1")),
            ),
            line(CASH, DrCr::Cr, paise, None),
        ],
    );
    ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id
}

fn gst() -> PrintSetup {
    PrintSetup {
        advance_voucher: true,
        ..PrintSetup::default()
    }
}

fn texts(api: &Api, id: VoucherId, setup: &PrintSetup) -> Vec<String> {
    let doc = ok(api.print_voucher_document_with(id, setup));
    assert_eq!(doc.pages.len(), 1);
    doc.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            PageItem::Text { text, .. } => Some(text.clone()),
            PageItem::Rule { .. } | PageItem::Fill { .. } => None,
        })
        .collect()
}

fn has(texts: &[String], wanted: &[&str]) {
    for w in wanted {
        assert!(texts.iter().any(|t| t == w), "{w} not in {texts:?}");
    }
}

/// The cells of the table row that starts with `first`.
fn row<'a>(texts: &'a [String], first: &str) -> [&'a str; 3] {
    let at = texts.iter().position(|t| t == first).unwrap();
    [&texts[at], &texts[at + 1], &texts[at + 2]]
}

#[test]
fn a_refund_after_the_year_end_names_the_receipt_and_its_tax() {
    let (_dir, mut api) = file();
    let _ = receive(
        &mut api,
        &[
            (ADVANCE_KEY, "services;18;29"),
            (ADVANCE_DESCRIPTION_KEY, WHAT),
        ],
    );
    let first = give_back(&mut api, 3, "PV/1", date!(2027 - 03 - 30), 300_000);
    let last = give_back(&mut api, 4, "PV/2", date!(2027 - 04 - 02), 880_000);
    // derived: the tax of 11,800.00 is 900.00 a head. 3,000.00 of it: 900 x 3,000 / 11,800 = 228.813...
    // = 228.81; the rest, 8,800.00, has 900.00 - 228.81 = 671.19.
    for (id, tax) in [(first, "228.81"), (last, "671.19")] {
        let t = texts(&api, id, &gst());
        has(&t, &["Receipt voucher: RV/1 dated 10-10-2026"]);
        assert_eq!(row(&t, "CGST"), ["CGST", "9%", tax]);
    }
}
