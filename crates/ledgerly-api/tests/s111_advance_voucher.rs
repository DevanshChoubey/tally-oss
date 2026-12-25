//! S111: the receipt voucher (CGST Rules, rule 50) and the refund voucher (rule 51) of an advance.
//!
//! provenance: derived. Rules 50 and 51 list the particulars
//! (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25); CGST
//! Act s.31(3)(e) gives a refund voucher where "no supply is made and no tax invoice is issued"
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25). The amount
//! received includes the tax (<https://help.tallysolutions.com/advances-received/>, read 2026-12-25),
//! so a head's tax is the amount times its percent over 100 plus the whole rate: on 11,800.00 at 18%,
//! CGST = SGST = 11,800 x 9 / 118 = 900.00 and IGST = 11,800 x 18 / 118 = 1,800.00.
//! All data is fictional; the company is in Karnataka (29).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use ledgerly_api::{
    ADVANCE_DESCRIPTION_KEY, ADVANCE_GOODS_RATE_KEY, ADVANCE_KEY, ADVANCE_PLACE_KEY,
    AdvanceVoucherKind, Api, Command, CopyLabel, PageItem, PrintSetup, advance_voucher_choice,
};
use ledgerly_core::{DrCr, LedgerId, Outcome, Paise, SignedAmount, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, LedgerLine, ReservedGroup,
    Voucher, VoucherMode,
};
use s23_fixture::{COMPANY, SALES, company_file, gstin_of, invoice, items, ok, party, plain};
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

fn refusal(api: &Api, id: VoucherId) -> String {
    match api.print_voucher_document_with(id, &gst()) {
        Ok(Outcome::Unsupported(u)) => u.reason,
        Ok(Outcome::Value(_)) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    }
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
fn a_receipt_voucher_carries_every_particular_of_rule_50() {
    let (_dir, mut api) = file();
    let id = receive(
        &mut api,
        &[
            (ADVANCE_KEY, "services;18;29"),
            (ADVANCE_DESCRIPTION_KEY, WHAT),
        ],
    );
    let t = texts(&api, id, &gst());
    has(
        &t,
        &[
            // (a), (b), (c)
            "Test Traders",
            "12 Test Road, Industrial Area, Mysuru, 570001",
            &format!("GSTIN: {}", gstin_of(COMPANY).as_str()),
            "Receipt Voucher",
            "Receipt Voucher No: RV/1",
            "Date: 10-10-2026",
            // (d)
            "Name: Billed Buyer",
            "Address: 7 Buyer Lane, Bengaluru, 560001",
            &format!("GSTIN: {}", gstin_of("29FGHIJ5678K1Z").as_str()),
            // (e), (f)
            &format!("Description of goods or services: {WHAT}"),
            "Amount of advance taken",
            "11,800.00",
            // (i), (j), (k)
            "Place of supply: 29-Karnataka",
            "Tax payable on reverse charge: No",
            "For Test Traders",
            "Authorised signatory",
        ],
    );
    // (g), (h): 11,800 x 9 / 118 = 900.00 a head, 1,800.00 in all.
    assert_eq!(row(&t, "CGST"), ["CGST", "9%", "900.00"]);
    assert_eq!(row(&t, "SGST"), ["SGST", "9%", "900.00"]);
    has(&t, &["1,800.00"]);
    assert!(!t.iter().any(|x| x.contains("Invoice")), "{t:?}");
}

#[test]
fn a_rate_not_known_is_taxed_at_eighteen_and_another_state_takes_integrated_tax() {
    // Rule 50, proviso (i): "the tax shall be paid at the rate of eighteen per cent". Maharashtra
    // (27) is not the company's State: IGST = 11,800 x 18 / 118 = 1,800.00.
    let (_dir, mut api) = file();
    let id = receive(
        &mut api,
        &[
            (ADVANCE_KEY, "services;unknown;27"),
            (ADVANCE_DESCRIPTION_KEY, WHAT),
        ],
    );
    let t = texts(&api, id, &gst());
    assert_eq!(row(&t, "IGST"), ["IGST", "18%", "1,800.00"]);
    has(&t, &["Place of supply: 27-Maharashtra"]);
    assert!(!t.iter().any(|x| x == "CGST"), "{t:?}");
}

#[test]
fn an_advance_for_goods_shows_the_rate_and_charges_no_tax() {
    // Notification No. 66/2017-Central Tax: no tax on an advance for goods. The rate is still a
    // particular (rule 50(g)): 18% within the State is 9% and 9%.
    let (_dir, mut api) = file();
    let id = receive(
        &mut api,
        &[
            (ADVANCE_KEY, "goods"),
            (ADVANCE_DESCRIPTION_KEY, "Steel rods"),
            (ADVANCE_GOODS_RATE_KEY, "18"),
            (ADVANCE_PLACE_KEY, "29"),
        ],
    );
    let t = texts(&api, id, &gst());
    assert_eq!(row(&t, "CGST"), ["CGST", "9%", "0.00"]);
    assert_eq!(row(&t, "SGST"), ["SGST", "9%", "0.00"]);
    assert!(t.iter().any(|x| x.contains("No tax is charged")), "{t:?}");
}

#[test]
fn a_particular_that_is_not_recorded_is_named_and_nothing_prints() {
    let cases: [(&[(&str, &str)], &str); 4] = [
        (&[(ADVANCE_KEY, "services;18;29")], "description"),
        (
            &[(ADVANCE_KEY, "goods"), (ADVANCE_DESCRIPTION_KEY, WHAT)],
            "rate of tax",
        ),
        (
            &[
                (ADVANCE_KEY, "goods"),
                (ADVANCE_DESCRIPTION_KEY, WHAT),
                (ADVANCE_GOODS_RATE_KEY, "18"),
            ],
            "place of supply",
        ),
        (&[], "GST details"),
    ];
    for (extra, named) in cases {
        let (_dir, mut api) = file();
        let id = receive(&mut api, extra);
        let why = refusal(&api, id);
        assert!(why.contains(named), "{named} not in {why}");
        // Unasked, it still prints as the accounting voucher it is.
        let t = texts(&api, id, &PrintSetup::default());
        has(&t, &["Receipt Voucher", "Particulars"]);
    }
}

#[test]
fn a_serial_number_the_rule_does_not_allow_is_refused() {
    // Rule 50(b): "not exceeding sixteen characters"; this one has 17.
    let (_dir, mut api) = file();
    let mut v = cash_voucher(
        BaseVoucherKind::Receipt,
        2,
        "RECEIPT/2026/0001",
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
    for (key, value) in [
        (ADVANCE_KEY, "services;18;29"),
        (ADVANCE_DESCRIPTION_KEY, WHAT),
    ] {
        v.rare.extra.insert(key.to_owned(), value.to_owned());
    }
    let id = ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id;
    let why = refusal(&api, id);
    assert!(why.contains("16"), "{why}");
}

#[test]
fn refund_vouchers_name_the_receipt_and_share_its_tax() {
    // Two refunds of 5,900.00 give the whole 11,800.00 back; each has half of the tax:
    // 5,900 x 9 / 118 = 450.00 a head.
    let (_dir, mut api) = file();
    let receipt = receive(
        &mut api,
        &[
            (ADVANCE_KEY, "services;18;29"),
            (ADVANCE_DESCRIPTION_KEY, WHAT),
        ],
    );
    let first = give_back(&mut api, 3, "PV/1", date!(2026 - 11 - 02), 590_000);
    let second = give_back(&mut api, 4, "PV/2", date!(2026 - 11 - 09), 590_000);
    for (id, number, on) in [
        (first, "PV/1", "02-11-2026"),
        (second, "PV/2", "09-11-2026"),
    ] {
        let t = texts(&api, id, &gst());
        has(
            &t,
            &[
                "Refund Voucher",
                &format!("Refund Voucher No: {number}"),
                &format!("Date: {on}"),
                "Receipt voucher: RV/1 dated 10-10-2026",
                "Amount of refund made",
                "5,900.00",
                &format!("Description of goods or services: {WHAT}"),
                "Tax paid",
                "Tax payable on reverse charge: No",
                "Authorised signatory",
            ],
        );
        assert_eq!(row(&t, "CGST"), ["CGST", "9%", "450.00"]);
        assert_eq!(row(&t, "SGST"), ["SGST", "9%", "450.00"]);
    }
    let Ok(Outcome::Value(books)) = api.books() else {
        panic!("the books load");
    };
    let choice = |id| advance_voucher_choice(&books, books.vouchers.get(&id).unwrap());
    assert_eq!(choice(receipt), Some(AdvanceVoucherKind::Receipt));
    assert_eq!(choice(first), Some(AdvanceVoucherKind::Refund));
}

#[test]
fn an_advance_an_invoice_is_set_against_has_no_refund_voucher() {
    // CGST Act s.31(3)(e): only where "no tax invoice is issued". The sale is 5 Widgets for 5,000.00
    // and 18% of it, 5,900.00, set against the advance; the other 5,900.00 is paid back.
    let (_dir, mut api) = file();
    receive(
        &mut api,
        &[
            (ADVANCE_KEY, "services;18;29"),
            (ADVANCE_DESCRIPTION_KEY, WHAT),
        ],
    );
    let mut sale = Voucher {
        inventory_lines: items(5, 500_000, SALES).into(),
        ..invoice(
            BaseVoucherKind::Sales,
            VoucherMode::ItemInvoice,
            BUYER,
            Some(29),
            Vec::new(),
        )
    };
    sale.id = VoucherId(5);
    sale.date = date!(2026 - 11 - 05);
    let refs = [ledgerly_api::PartyBill {
        kind: BillRefKind::Against,
        name: "ADV-1".to_owned(),
        amount: Some(Paise::new(590_000)),
        credit_days: None,
        due_date: None,
        forex: None,
    }];
    let built = ok(api.invoice_gst_with_bills(&sale, &refs));
    sale.ledger_lines = built.ledger_lines.into();
    sale.gst = Some(Box::new(built.stored));
    let sale = ok(api.execute(Command::PostVoucher(sale)))
        .posted
        .unwrap()
        .id;
    let refund = give_back(&mut api, 6, "PV/1", date!(2026 - 11 - 09), 590_000);
    let why = refusal(&api, refund);
    assert!(why.contains("31(3)(e)"), "{why}");
    // A sale is neither of the two vouchers, however it is asked.
    assert!(refusal(&api, sale).contains("only a receipt"));
}

#[test]
fn a_receipt_voucher_has_no_marked_copies() {
    // Rules 48 and 55 mark the copies of an invoice and a challan; no rule marks these.
    let (_dir, mut api) = file();
    let id = receive(
        &mut api,
        &[
            (ADVANCE_KEY, "services;18;29"),
            (ADVANCE_DESCRIPTION_KEY, WHAT),
        ],
    );
    let asked = PrintSetup {
        copy_labels: Some(vec![CopyLabel::OriginalForRecipient]),
        ..gst()
    };
    assert!(api.print_voucher_document_with(id, &asked).is_err());
}
