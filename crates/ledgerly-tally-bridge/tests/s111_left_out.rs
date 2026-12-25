//! Round s111: one voucher that cannot be taken stops neither a pull nor a pull again.
//!
//! Provenance: derived, with the working in each test. The export is fictional and hand-written in
//! the import form of <https://help.tallysolutions.com/sample-xml/> (read 2026-12-25). A note moves
//! the stock and the invoice of its tracking number does not
//! (<https://help.tallysolutions.com/delivery-note/>, read 2026-12-25).
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{
    CompanyId, CurrencyId, Date, Decimal, Outcome, Period, Rate, StateCode, Unsupported,
};
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, ForexAmount, ForexTarget, LineForex, Masters,
    NegativeStockPolicy, Voucher,
};
use ledgerly_store::Event;
use ledgerly_tally_bridge::import::{ImportedTally, Onto, import_export_file, repull_export_file};
use ledgerly_tally_bridge::left_out::LeftOutVoucher;
use ledgerly_tally_bridge::mapping::UsedIds;
use ledgerly_tally_bridge::repull::books_after;
use time::macros::date;

fn year() -> Period {
    Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap()
}

fn master(tag: &str, name: &str, more: &str) -> String {
    format!(
        "<{tag} NAME=\"{name}\"><GUID>{tag}-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
         {more}</{tag}>"
    )
}

fn masters() -> String {
    let ledger = |name: &str, parent: &str| {
        let more = format!("<PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>");
        master("LEDGER", name, &more)
    };
    let types = [
        "Sales",
        "Delivery Note",
        "Credit Note",
        "Purchase",
        "Receipt Note",
        "Rejection Out",
        "Debit Note",
    ]
    .map(|t| master("VOUCHERTYPE", t, ""));
    [
        master(
            "UNIT",
            "Nos",
            "<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>0</DECIMALPLACES>",
        ),
        master("STOCKITEM", "Pen", "<BASEUNITS>Nos</BASEUNITS>"),
        ledger("Buyer", "Sundry Debtors"),
        ledger("Supplier", "Sundry Creditors"),
        ledger("Sales", "Sales Accounts"),
        ledger("Purchase", "Purchase Accounts"),
        types.concat(),
    ]
    .concat()
}

/// A voucher of `kind` on `day` May 2026 for Pens at 60.00: one allocation of each (quantity,
/// tracking number).
fn voucher(kind: &str, number: &str, day: u32, places: &[(u32, &str)]) -> String {
    let inward = matches!(kind, "Credit Note" | "Purchase" | "Receipt Note");
    let (party, ledger) = if matches!(kind, "Sales" | "Delivery Note" | "Credit Note") {
        ("Buyer", "Sales")
    } else {
        ("Supplier", "Purchase")
    };
    let (sign, other, flag, party_flag) = if inward {
        ("-", "", "Yes", "No")
    } else {
        ("", "-", "No", "Yes")
    };
    let qty: u32 = places.iter().map(|p| p.0).sum();
    let amount = qty * 60;
    let (theirs, ours) = if matches!(kind, "Delivery Note" | "Receipt Note" | "Rejection Out") {
        (String::new(), String::new())
    } else {
        (
            format!(
                "<LEDGERENTRIES.LIST><LEDGERNAME>{party}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{party_flag}</ISDEEMEDPOSITIVE>\
                 <AMOUNT>{other}{amount}.00</AMOUNT></LEDGERENTRIES.LIST>"
            ),
            format!(
                "<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><AMOUNT>{sign}{amount}.00</AMOUNT>\
                 </ACCOUNTINGALLOCATIONS.LIST>"
            ),
        )
    };
    let allocations: Vec<String> = places
        .iter()
        .map(|(q, n)| {
            let part = q * 60;
            format!(
                "<BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
                 <BATCHNAME>Primary Batch</BATCHNAME><TRACKINGNUMBER>{n}</TRACKINGNUMBER>\
                 <AMOUNT>{sign}{part}.00</AMOUNT><ACTUALQTY> {q} Nos</ACTUALQTY>\
                 <BILLEDQTY> {q} Nos</BILLEDQTY></BATCHALLOCATIONS.LIST>"
            )
        })
        .collect();
    let allocations = allocations.concat();
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>v-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>202605{day:02}</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED>\
         <ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>Yes</ISINVOICE>\
         <PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>{theirs}\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Pen</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>{flag}</ISDEEMEDPOSITIVE><RATE>60.00/Nos</RATE>\
         <AMOUNT>{sign}{amount}.00</AMOUNT><ACTUALQTY> {qty} Nos</ACTUALQTY>\
         <BILLEDQTY> {qty} Nos</BILLEDQTY>{allocations}{ours}</ALLINVENTORYENTRIES.LIST></VOUCHER>"
    )
}

fn export(vouchers: &[String]) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}{}\
         </TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        masters(),
        vouchers.concat()
    )
}

/// The books a new company has before a pull.
fn empty() -> Books {
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: "Test Traders".to_owned(),
            mailing_name: None,
            address: Address::default(),
            state: StateCode::new(29).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: date!(2026 - 04 - 01),
            books_begin: date!(2026 - 04 - 01),
            entity_kind: EntityKind::Company,
            features: Features {
                inventory: true,
                ..Features::default()
            },
            negative_stock: NegativeStockPolicy::Allow,
            keyboard_preset: None,
        },
        masters: Masters {
            groups: ledgerly_model::seed_groups::reserved_groups()
                .into_iter()
                .map(|g| (g.id, g))
                .collect(),
            voucher_types: ledgerly_model::seed_voucher_types::default_voucher_types()
                .into_iter()
                .map(|t| (t.id, t))
                .collect(),
            godowns: ledgerly_model::seed_godowns::default_godowns()
                .into_iter()
                .map(|g| (g.id, g))
                .collect(),
            ..Masters::default()
        },
        vouchers: ledgerly_model::shared_rows::SharedMap::new(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn first(vouchers: &[String]) -> (ImportedTally, Books) {
    match import_export_file(export(vouchers).as_bytes(), "books.xml", year()).unwrap() {
        Outcome::Value(got) => {
            let books = books_after(&empty(), &got.events);
            (got, books)
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn again(
    base: &Books,
    lock: Option<Date>,
    vouchers: &[String],
) -> Result<(ImportedTally, Books), Unsupported> {
    let onto = Onto {
        base,
        lock,
        used: UsedIds::default(),
    };
    match repull_export_file(export(vouchers).as_bytes(), "books.xml", year(), onto).unwrap() {
        Outcome::Value(got) => {
            let books = books_after(base, &got.events);
            Ok((got, books))
        }
        Outcome::Unsupported(u) => Err(u),
    }
}

fn numbered<'b>(books: &'b Books, number: &str) -> &'b Voucher {
    books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some(number))
        .unwrap()
}

/// The Pens the vouchers move, out negative: a sale's line with a tracking number moves none.
fn moved(books: &Books) -> Decimal {
    ledgerly_store::stock_load::moves_from_vouchers(&books.masters, &books.vouchers)
        .unwrap()
        .iter()
        .map(|m| m.qty_in.0 - m.qty_out.0)
        .sum()
}

fn said(got: &ImportedTally, place: &str) -> String {
    let of: Vec<&str> = got
        .warnings
        .iter()
        .filter(|w| w.place.contains(place))
        .map(|w| w.message.as_str())
        .collect();
    of.join("; ")
}

/// A delivery note of 10 Pens and its invoice, with their number or, as a pull before round s111 read
/// them, without.
fn noted_and_billed(numbered: bool) -> [String; 2] {
    let n = if numbered { "DN1" } else { "" };
    [
        voucher("Delivery Note", "DN1", 1, &[(10, n)]),
        voucher("Sales", "S1", 2, &[(10, n)]),
    ]
}

// derived: the books hold the note and the invoice of 10 Pens without their number (an older pull
// did not read it), so 20 went out. Locked to 31 May, both stay as they are, the invoice is named
// as counted twice, and the new sale of 3 in June comes in.
#[test]
fn a_lock_keeps_tracked_vouchers_and_brings_in_the_rest() {
    let (_, base) = first(&noted_and_billed(false));
    let twice = moved(&base);
    let june = voucher("Sales", "S2", 1, &[(3, "")]).replace("<DATE>202605", "<DATE>202606");
    let mut now = noted_and_billed(true).to_vec();
    now.push(june);
    let (got, after) = again(&base, Some(date!(2026 - 05 - 31)), &now).unwrap();
    assert_eq!(got.events.len(), 1, "{:?}", got.events);
    assert_eq!(numbered(&after, "S1"), numbered(&base, "S1"));
    assert_eq!(numbered(&after, "DN1"), numbered(&base, "DN1"));
    assert_eq!(
        numbered(&after, "S2").inventory_lines[0].qty.0,
        Decimal::from(3)
    );
    let invoice = said(&got, "Sales voucher S1");
    assert!(invoice.contains("counted twice"), "{invoice}");
    assert!(invoice.contains("DN1"), "{invoice}");
    assert!(invoice.contains("locked"), "{invoice}");
    assert_ne!(said(&got, "Delivery Note voucher DN1"), "");
    assert_ne!(twice, Decimal::ZERO);

    // Unlocked, the same pull corrects it: only the note's 10 and the new 3 go out.
    let (_, after) = again(&base, None, &now).unwrap();
    assert_eq!(moved(&after).abs(), Decimal::from(13));
}

// derived: a line of 10 that is now 6 of DN1 and 4 of DN2 is the same goods for the same money.
#[test]
fn a_lock_keeps_a_line_that_two_numbers_split() {
    let (_, base) = first(&[voucher("Sales", "S1", 2, &[(6, ""), (4, "")])]);
    let split = [voucher("Sales", "S1", 2, &[(6, "DN1"), (4, "DN2")])];
    let lock = Some(date!(2026 - 05 - 31));
    let (got, _) = again(&base, lock, &split).unwrap();
    assert!(got.events.is_empty(), "{:?}", got.events);
    // Another quantity is another voucher: the lock refuses it as before.
    let more = [voucher("Sales", "S1", 2, &[(6, "DN1"), (5, "DN2")])];
    let refused = again(&base, lock, &more).unwrap_err();
    assert!(refused.reason.contains("locked"), "{refused:?}");
}

fn dollars(target: ForexTarget) -> LineForex {
    LineForex {
        target,
        amount: ForexAmount {
            currency: CurrencyId(1),
            amount: Decimal::new(75, 1),
            rate: Rate(Decimal::from(80)),
        },
    }
}

// derived: 10 x 60.00 = 600.00 is $7.50 at 80, entered here. The tracking number changes neither.
#[test]
fn foreign_amounts_entered_here_stay_when_the_number_is_read() {
    let (_, mut base) = first(&noted_and_billed(false));
    let id = numbered(&base, "S1").id;
    let sale = base.vouchers.get_mut(&id).unwrap();
    sale.rare.forex = vec![dollars(ForexTarget::Line(0)), dollars(ForexTarget::Item(0))].into();
    let (_, after) = again(&base, None, &noted_and_billed(true)).unwrap();
    let sale = numbered(&after, "S1");
    assert_eq!(sale.rare.forex.len(), 2);
    assert_eq!(
        sale.inventory_lines[0].refs.tracking.as_deref(),
        Some("DN1")
    );
}

// derived: an item's dollars belong to its line, and the number splits that line in two, so the
// voucher stays as it is and is named. The rest of the pull goes on.
#[test]
fn a_split_line_with_foreign_amounts_keeps_its_voucher() {
    let (_, mut base) = first(&[voucher("Sales", "S1", 2, &[(6, ""), (4, "")])]);
    let id = numbered(&base, "S1").id;
    let sale = base.vouchers.get_mut(&id).unwrap();
    sale.rare.forex = vec![dollars(ForexTarget::Item(0))].into();
    let now = [
        voucher("Sales", "S1", 2, &[(6, "DN1"), (4, "DN2")]),
        voucher("Sales", "S2", 3, &[(3, "")]),
    ];
    let (got, after) = again(&base, None, &now).unwrap();
    assert_eq!(numbered(&after, "S1"), numbered(&base, "S1"));
    assert!(said(&got, "Sales voucher S1").contains("foreign currency"));
    assert_eq!(
        numbered(&after, "S2").inventory_lines[0].qty.0,
        Decimal::from(3)
    );
}

// derived: the export says nothing of an Order No., so the one set here stays while the line is the
// same 10 Pens. When the export makes it 12, the order's 10 no longer describe it and it is named.
#[test]
fn an_order_number_set_here_outlives_a_pull_again() {
    let sale = |qty| [voucher("Sales", "S1", 2, &[(qty, "")])];
    let (_, mut base) = first(&sale(10));
    let id = numbered(&base, "S1").id;
    base.vouchers.get_mut(&id).unwrap().inventory_lines[0]
        .refs
        .order = Some("SO/7".to_owned());

    let (got, _) = again(&base, None, &sale(10)).unwrap();
    assert!(got.events.is_empty(), "{:?}", got.events);

    let (got, after) = again(&base, None, &sale(12)).unwrap();
    assert_eq!(numbered(&after, "S1").inventory_lines[0].refs.order, None);
    let note = said(&got, "Sales voucher S1");
    assert!(note.contains("SO/7"), "{note}");
}

// derived: an item credit note with a tracking number is left out by name; the note before it and
// the sale after it come in.
#[test]
fn a_credit_note_with_a_tracking_number_stops_nothing_else() {
    let (got, books) = first(&[
        voucher("Delivery Note", "DN1", 1, &[(10, "DN1")]),
        voucher("Credit Note", "C1", 3, &[(2, "DN1")]),
        voucher("Sales", "S2", 4, &[(3, "")]),
    ]);
    assert_eq!(books.vouchers.len(), 2);
    assert!(
        got.events
            .iter()
            .all(|e| !matches!(e, Event::VoucherPosted(v)
        if v.number.as_deref() == Some("C1")))
    );
    assert_eq!(objects(&got), ["Credit Note voucher C1 dated 2026-05-03"]);
    assert!(got.left_out[0].reason.contains("DN1"), "{:?}", got.left_out);
}

fn objects(got: &ImportedTally) -> Vec<String> {
    got.left_out.iter().map(LeftOutVoucher::object).collect()
}

// derived: one voucher names a ledger that is not there, one has no rate for its item, one holds an
// amount in dollars that the reader does not read, one has no GUID to match it by, and one bills 8 of
// the 10 it moves, which a line here cannot hold. Each is named;
// the sale of 3 beside them comes in, and is the only one that moves stock.
#[test]
fn each_voucher_that_cannot_be_taken_is_named_and_the_rest_comes_in() {
    let sale = |n: &str| voucher("Sales", n, 2, &[(10, "")]);
    let all = [
        sale("S1").replace(
            "<LEDGERNAME>Buyer</LEDGERNAME>",
            "<LEDGERNAME>Nobody</LEDGERNAME>",
        ),
        sale("S2").replace("<RATE>60.00/Nos</RATE>", ""),
        sale("S3").replace("<AMOUNT>-600.00</AMOUNT>", "<AMOUNT>$ 7.50</AMOUNT>"),
        sale("S4").replace("<GUID>v-S4</GUID>", ""),
        voucher("Sales", "S5", 3, &[(3, "")]),
        sale("S6").replace("<BILLEDQTY> 10 Nos", "<BILLEDQTY> 8 Nos"),
    ];
    let (got, books) = first(&all);
    let mut named = objects(&got);
    named.sort();
    assert_eq!(
        named,
        [
            "Sales voucher S1 dated 2026-05-02",
            "Sales voucher S2 dated 2026-05-02",
            "Sales voucher S3 dated 2026-05-02",
            "Sales voucher S4 dated 2026-05-02",
            "Sales voucher S6 dated 2026-05-02",
        ]
    );
    let why = |n: &str| {
        let left = got.left_out.iter().find(|l| l.number.as_deref() == Some(n));
        left.unwrap().reason.clone()
    };
    assert!(why("S1").contains("Nobody"), "{}", why("S1"));
    assert!(why("S2").contains("no rate"), "{}", why("S2"));
    assert!(why("S3").contains("AMOUNT"), "{}", why("S3"));
    assert!(why("S4").contains("GUID"), "{}", why("S4"));
    let billed = why("S6");
    assert!(
        billed.contains("billed quantity 8 and actual quantity 10"),
        "{billed}"
    );
    assert_eq!(books.vouchers.len(), 1);
    assert_eq!(moved(&books), Decimal::from(-3));
    // What the other program returned is counted whole: 6 sales.
    assert_eq!(got.counts.vouchers["Sales"], 6);
}

// derived: S1 is left out while its item has no rate. Corrected, the pull again posts it and nothing
// else: 3 + 10 = 13 go out. When a later pull cannot take it, the one here stays, is not called gone,
// and nothing is committed.
#[test]
fn a_pull_again_takes_what_was_left_out_and_keeps_what_is_here() {
    let good = voucher("Sales", "S1", 2, &[(10, "")]);
    let bad = good.replace("<RATE>60.00/Nos</RATE>", "");
    let other = voucher("Sales", "S2", 3, &[(3, "")]);
    let (got, base) = first(&[bad.clone(), other.clone()]);
    assert_eq!(objects(&got), ["Sales voucher S1 dated 2026-05-02"]);
    assert!(!got.left_out[0].kept);
    assert_eq!(moved(&base), Decimal::from(-3));

    let (got, base) = again(&base, None, &[good, other.clone()]).unwrap();
    assert!(got.left_out.is_empty(), "{:?}", got.left_out);
    assert_eq!(got.events.len(), 1);
    assert_eq!(moved(&base), Decimal::from(-13));

    let (got, after) = again(&base, None, &[bad, other]).unwrap();
    assert!(got.events.is_empty(), "{:?}", got.events);
    assert_eq!(objects(&got), ["Sales voucher S1 dated 2026-05-02"]);
    assert!(got.left_out[0].kept);
    assert!(!said(&got, "Sales voucher S1").contains("no longer"));
    assert_eq!(numbered(&after, "S1"), numbered(&base, "S1"));
}

// derived from the average cost page's example (`ledgerly_stock::tracking`): 10 received and billed
// under RN1, 2 rejected out, and a debit note for the 2 at the same 60.00. The goods went back with the
// rejection, so 10 - 2 = 8 are left. A second debit note for 1 more would take back 3 of the 2
// rejected: it is left out with that reason. One with no number is not known to be of the note.
#[test]
fn a_debit_note_under_a_receipt_notes_number_is_taken_when_it_fits() {
    let (got, books) = first(&[
        voucher("Receipt Note", "RN1", 1, &[(10, "RN1")]),
        voucher("Purchase", "P1", 2, &[(10, "RN1")]),
        voucher("Rejection Out", "RO1", 3, &[(2, "RN1")]),
        voucher("Debit Note", "D1", 4, &[(2, "RN1")]),
        voucher("Debit Note", "D2", 5, &[(1, "RN1")]),
        voucher("Debit Note", "D3", 6, &[(1, "")]),
    ]);
    assert_eq!(moved(&books), Decimal::from(8));
    let line = &numbered(&books, "D1").inventory_lines[0];
    assert_eq!(line.refs.tracking.as_deref(), Some("RN1"));
    let mut named = objects(&got);
    named.sort();
    assert_eq!(
        named,
        [
            "Debit Note voucher D2 dated 2026-05-05",
            "Debit Note voucher D3 dated 2026-05-06",
        ]
    );
    let d2 = got
        .left_out
        .iter()
        .find(|l| l.number.as_deref() == Some("D2"));
    assert!(d2.unwrap().reason.contains("rejected out"), "{d2:?}");
}

// derived: an advance's description, its rate and place rest on no amount (rule 50), so they stay when
// the export changes the amount; for another party they are not its facts, and are named.
#[test]
fn facts_entered_here_stay_when_the_amount_changes() {
    let sale = |qty| [voucher("Sales", "S1", 2, &[(qty, "")])];
    let (_, mut base) = first(&sale(10));
    let id = numbered(&base, "S1").id;
    let held = base.vouchers.get_mut(&id).unwrap();
    for key in [
        "gst.delivery.address",
        "gst.advance",
        "gst.advance.description",
    ] {
        held.rare.extra.insert(key.to_owned(), "x".to_owned());
    }
    let (_, after) = again(&base, None, &sale(12)).unwrap();
    let extra = &numbered(&after, "S1").rare.extra;
    assert!(extra.contains_key("gst.delivery.address"));
    assert!(extra.contains_key("gst.advance"));
    assert!(extra.contains_key("gst.advance.description"));

    let moved = sale(12).map(|v| v.replace("Buyer", "Supplier"));
    let (got, after) = again(&base, None, &moved).unwrap();
    let extra = &numbered(&after, "S1").rare.extra;
    assert!(!extra.contains_key("gst.delivery.address"));
    let note = said(&got, "Sales voucher S1");
    assert!(note.contains("could not be kept"), "{note}");
}
