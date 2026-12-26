//! Round s111: goods returned under a tracking number come back once.
//!
//! Provenance: `derived`. "You can record a Rejections In voucher against the Delivery Note", with
//! "the relevant Tracking Number of the delivery note", and "the stock quantity increases by the
//! quantity entered in the Rejections In voucher" (<https://help.tallysolutions.com/delivery-note/>
//! and <https://help.tallysolutions.com/sales-return-tally/>, read 2026-12-25). Worked by hand:
//! 10 in stock, 2 delivered under R1 leave 8, the same 2 returned on a Rejections In under R1 make
//! 10. The credit note for them carries R1 and brings nothing more: 10, not 12. The files are
//! invented.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::PathBuf;

use ledgerly_api::{Api, ApiError, Command, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{Clock, CompanyId, Decimal, Outcome, StateCode};
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, NegativeStockPolicy,
};
use time::OffsetDateTime;
use time::macros::date;

const NONE: &str = "&#4; Not Applicable";

struct Desk {
    dir: tempfile::TempDir,
    api: Api,
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn desk() -> Desk {
    let company = Company {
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
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 12 - 25),
        time::Time::MIDNIGHT,
    ));
    let api = Api::create(&dir.path().join("company.ledgerly"), &company, clock).unwrap();
    Desk { dir, api }
}

fn masters() -> String {
    let ledger = |name: &str, parent: &str| {
        format!(
            "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID>\
             <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
        )
    };
    let kinds = [
        "Sales",
        "Delivery Note",
        "Rejections In",
        "Rejections Out",
        "Credit Note",
        "Debit Note",
    ];
    let types = kinds.map(|k| {
        format!("<VOUCHERTYPE NAME=\"{k}\"><GUID>t-{k}</GUID><ALTERID>1</ALTERID></VOUCHERTYPE>")
    });
    ledger("Buyer", "Sundry Debtors")
        + &ledger("Other", "Sundry Debtors")
        + &ledger("Sales", "Sales Accounts")
        + "<UNIT NAME=\"nos\"><GUID>u</GUID><ALTERID>1</ALTERID><ISSIMPLEUNIT>Yes</ISSIMPLEUNIT>\
           <ORIGINALNAME>nos</ORIGINALNAME><DECIMALPLACES>0</DECIMALPLACES></UNIT>\
           <STOCKITEM NAME=\"Pump\"><GUID>i</GUID><ALTERID>1</ALTERID><BASEUNITS>nos</BASEUNITS>\
           <OPENINGBALANCE> 10 nos</OPENINGBALANCE><OPENINGRATE>50.00/nos</OPENINGRATE>\
           <OPENINGVALUE>-500.00</OPENINGVALUE></STOCKITEM>"
        + &types.concat()
}

/// 2 pumps at 100.00 on a voucher of `kind` for `party`, with `tracking`.
fn goods(kind: &str, number: &str, party: &str, tracking: &str) -> String {
    let inward = matches!(kind, "Rejections In" | "Credit Note");
    let (item, buyer) = if inward {
        ("-200.00", "200.00")
    } else {
        ("200.00", "-200.00")
    };
    let billed = matches!(kind, "Sales" | "Credit Note" | "Debit Note");
    let (line, allocation) = if billed {
        (
            format!(
                "<LEDGERENTRIES.LIST><LEDGERNAME>{party}</LEDGERNAME><AMOUNT>{buyer}</AMOUNT>\
                 </LEDGERENTRIES.LIST>"
            ),
            format!(
                "<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>Sales</LEDGERNAME>\
                 <AMOUNT>{item}</AMOUNT></ACCOUNTINGALLOCATIONS.LIST>"
            ),
        )
    } else {
        (String::new(), String::new())
    };
    format!(
        "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{kind}-{number}</GUID><ALTERID>1</ALTERID>\
         <DATE>20260610</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>No</ISINVOICE>{line}<ALLINVENTORYENTRIES.LIST>\
         <STOCKITEMNAME>Pump</STOCKITEMNAME><RATE>100.00/nos</RATE><AMOUNT>{item}</AMOUNT>\
         <ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY><BATCHALLOCATIONS.LIST>\
         <GODOWNNAME>Main Location</GODOWNNAME><TRACKINGNUMBER>{tracking}</TRACKINGNUMBER>\
         <AMOUNT>{item}</AMOUNT><ACTUALQTY> 2 nos</ACTUALQTY><BILLEDQTY> 2 nos</BILLEDQTY>\
         </BATCHALLOCATIONS.LIST>{allocation}</ALLINVENTORYENTRIES.LIST></VOUCHER>"
    )
}

impl Desk {
    fn file(&self, body: &str) -> PathBuf {
        let path = self.dir.path().join("file.xml");
        let xml = format!(
            "<ENVELOPE><BODY><DATA><TALLYMESSAGE>{body}</TALLYMESSAGE></DATA></BODY></ENVELOPE>"
        );
        std::fs::write(&path, xml).unwrap();
        path
    }

    fn import(&mut self, what: XmlImport, body: &str) -> FileImportSummary {
        let path = self.file(body);
        ok(self.api.import_tally_xml_file(what, &path))
    }

    fn with_masters() -> Self {
        let mut d = desk();
        let s = d.import(
            XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
            &masters(),
        );
        assert_eq!(s.errors, 0, "{s}");
        d
    }

    fn vouchers(&mut self, body: &str) -> FileImportSummary {
        self.import(XmlImport::default_transactions(), body)
    }

    /// Imports the whole company's file, or says why it is refused.
    fn data_file(&mut self, vouchers: &str) -> Result<Vec<String>, String> {
        let path = self.file(&(masters() + vouchers));
        match self.api.prepare_tally_export_file(&path).unwrap() {
            Outcome::Value(p) => Ok(ok(self.api.commit_prepared_import(p)).warnings),
            Outcome::Unsupported(u) => Err(format!("{}: {}", u.what, u.reason)),
        }
    }

    /// Imports the whole company's file, one voucher of which is left out: that one, with why. (The
    /// whole file was refused until the import's rules were joined; one voucher stops nothing else.)
    fn left_out(&mut self, vouchers: &str) -> String {
        let path = self.file(&(masters() + vouchers));
        let prepared = ok(self.api.prepare_tally_export_file(&path));
        let s = ok(self.api.commit_prepared_import(prepared));
        assert_eq!(s.left_out.len(), 1, "{s}");
        s.left_out[0].to_string()
    }

    /// Pumps left: 10 at first, and what each voucher moves.
    fn left(&self) -> Decimal {
        let books = ok(self.api.books());
        let mut left = Decimal::TEN;
        for v in books.vouchers.values() {
            let base = books.masters.voucher_types[&v.type_id].base;
            let inward = matches!(
                base,
                BaseVoucherKind::RejectionIn | BaseVoucherKind::CreditNote
            );
            for l in v.inventory_lines.iter().filter(|l| l.moves_stock(base)) {
                left += if inward { l.qty.0 } else { -l.qty.0 };
            }
        }
        left
    }
}

fn delivered_and_returned() -> String {
    goods("Delivery Note", "1", "Buyer", "R1") + &goods("Rejections In", "1", "Buyer", "R1")
}

fn credit_note(party: &str, tracking: &str) -> String {
    goods("Credit Note", "1", party, tracking)
}

#[test]
fn a_credit_note_for_goods_a_rejection_brought_back_is_listed() {
    // In one file.
    let mut d = Desk::with_masters();
    let s = d.vouchers(&(delivered_and_returned() + &credit_note("Buyer", "R1")));
    assert_eq!((s.created, s.errors), (2, 1), "{s}");
    assert!(s.exceptions[0].object.contains("Credit Note"), "{s}");
    assert!(s.exceptions[0].reason.contains("R1"), "{s}");
    assert_eq!(d.left(), 10.into());
    // In a later file, with the rejection in the books.
    let s = d.vouchers(&credit_note("Buyer", "R1"));
    assert_eq!((s.created, s.errors), (0, 1), "{s}");
    assert_eq!(d.left(), 10.into());
}

#[test]
fn the_goods_come_back_once_when_the_credit_note_comes_first() {
    let mut d = Desk::with_masters();
    let s = d.vouchers(&(goods("Delivery Note", "1", "Buyer", "R1") + &credit_note("Buyer", "R1")));
    assert_eq!((s.created, s.errors), (2, 0), "{s}");
    let s = d.vouchers(&goods("Rejections In", "1", "Buyer", "R1"));
    assert_eq!((s.created, s.errors), (0, 1), "{s}");
    assert_eq!(d.left(), 10.into());
}

#[test]
fn an_ordinary_credit_note_is_imported() {
    // No number, the number of a delivery note nothing came back on, and another party's number.
    for (party, tracking) in [("Buyer", NONE), ("Other", "R1")] {
        let mut d = Desk::with_masters();
        let s = d.vouchers(&(delivered_and_returned() + &credit_note(party, tracking)));
        assert_eq!((s.created, s.errors), (3, 0), "{party} {tracking}: {s}");
        assert_eq!(d.left(), 12.into());
    }
    let mut d = Desk::with_masters();
    let s = d.vouchers(&(goods("Delivery Note", "1", "Buyer", "R1") + &credit_note("Buyer", "R1")));
    assert_eq!((s.created, s.errors), (2, 0), "{s}");
    assert_eq!(d.left(), 10.into());
}

#[test]
fn a_data_file_with_goods_brought_back_twice_leaves_the_later_one_out() {
    // 10 - 2 delivered + 2 brought back once = 10, whichever of the two comes first.
    for order in [
        delivered_and_returned() + &credit_note("Buyer", "R1"),
        credit_note("Buyer", "R1") + &delivered_and_returned(),
    ] {
        let mut d = desk();
        let why = d.left_out(&order);
        assert!(why.contains("Credit Note") && why.contains("R1"), "{why}");
        assert!(why.contains("Rejections In"), "{why}");
        assert_eq!(d.left(), 10.into());
    }
    let mut d = desk();
    d.data_file(&(delivered_and_returned() + &credit_note("Buyer", NONE)))
        .unwrap();
    assert_eq!(d.left(), 12.into());
}

#[test]
fn a_debit_note_with_goods_is_refused_so_they_go_back_once() {
    // 10 less 2 sent back on the Rejections Out is 8. The debit note is not imported at all.
    let file =
        goods("Rejections Out", "1", "Buyer", NONE) + &goods("Debit Note", "1", "Buyer", "R1");
    let mut d = Desk::with_masters();
    let s = d.vouchers(&file);
    assert_eq!((s.created, s.errors), (1, 1), "{s}");
    assert_eq!(d.left(), 8.into());
    let mut d = desk();
    let why = d.left_out(&file);
    assert!(why.contains("Debit Note"), "{why}");
    assert_eq!(d.left(), 8.into());
}

#[test]
fn a_lock_does_not_refuse_the_pull_that_reads_a_tracking_number() {
    // Pulled before round s111 the number was left out, and the goods went out twice: 10 - 4 = 6.
    let books = |tracking: &str| {
        goods("Delivery Note", "1", "Buyer", tracking) + &goods("Sales", "1", "Buyer", tracking)
    };
    let mut d = desk();
    d.data_file(&books(NONE)).unwrap();
    assert_eq!(d.left(), 6.into());
    ok(d.api.execute(Command::LockPeriod(date!(2026 - 06 - 30))));
    let said = d.data_file(&books("R1")).unwrap();
    let stock = |w: &&String| w.contains("Sales voucher 1") && w.contains("stock");
    assert!(said.iter().any(|w| stock(&w)), "{said:?}");
    assert_eq!(d.left(), 6.into());

    // Goods brought back twice are named under a lock as they are without one, and the books, which
    // hold both from before the numbers were read, stay as they were: 10 - 2 + 2 + 2 = 12.
    let both = |tracking: &str| {
        goods("Delivery Note", "1", "Buyer", tracking)
            + &goods("Rejections In", "1", "Buyer", tracking)
            + &credit_note("Buyer", tracking)
    };
    for locked in [true, false] {
        let mut d = desk();
        d.data_file(&both(NONE)).unwrap();
        if locked {
            ok(d.api.execute(Command::LockPeriod(date!(2026 - 06 - 30))));
        }
        let why = d.left_out(&both("R1"));
        assert!(why.contains("R1") && why.contains("counted twice"), "{why}");
        assert_eq!(d.left(), 12.into());
    }

    // With no lock the pull puts it right: 10 - 2 = 8.
    let mut d = desk();
    d.data_file(&books(NONE)).unwrap();
    d.data_file(&books("R1")).unwrap();
    assert_eq!(d.left(), 8.into());
}
