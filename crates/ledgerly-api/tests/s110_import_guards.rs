//! Round s110: a voucher overwritten by an import, from a file or by a pull again, answers to the
//! same guards as one altered on the voucher screen.
//!
//! Provenance: `derived`. "An optional voucher does not affect the books"
//! (<https://help.tallysolutions.com/create-optional-voucher/>, read 2026-12-21), so an invoice
//! that a credit note names would be missing from the return that the note is in; the screen
//! refuses that, and the import must too. The company and its figures are
//! fictional: a sale of Rs 100 and a credit note of Rs 20 against it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::Path;

use ledgerly_api::{
    Api, ApiError, FileImportSummary, ImportSummary, MasterBehaviour, VoucherBehaviour, XmlImport,
};
use ledgerly_core::{CancelToken, Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{
    Address, Company, EntityKind, Features, NegativeStockPolicy, Voucher, VoucherStatus,
};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

fn company() -> Company {
    Company {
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
    }
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn empty(dir: &Path) -> Api {
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ));
    Api::create(&dir.join("g.ledgerly"), &company(), clock).unwrap()
}

const LEDGERS: [(&str, &str); 4] = [
    ("Old Buyer", "Sundry Debtors"),
    ("Service Charges", "Sales Accounts"),
    ("City Bank", "Bank Accounts"),
    ("Interest Received", "Indirect Incomes"),
];

fn ledgers() -> String {
    LEDGERS
        .iter()
        .enumerate()
        .map(|(n, (name, parent))| {
            format!(
                "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\"><GUID>l-{n}</GUID>\
                 <ALTERID>{n}</ALTERID><NAME>{name}</NAME><PARENT>{parent}</PARENT>\
                 <ISBILLWISEON>No</ISBILLWISEON><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
            )
        })
        .collect::<Vec<String>>()
        .concat()
}

/// One voucher of the export.
struct Entry {
    kind: &'static str,
    guid: &'static str,
    tags: &'static str,
    optional: bool,
    narration: &'static str,
    debit: &'static str,
    credit: &'static str,
    amount: &'static str,
}

const SALE: Entry = Entry {
    kind: "Sales",
    guid: "SI-1",
    tags: "<PARTYLEDGERNAME>Old Buyer</PARTYLEDGERNAME>",
    optional: false,
    narration: "",
    debit: "Old Buyer",
    credit: "Service Charges",
    amount: "100.00",
};
const NOTE: Entry = Entry {
    kind: "Credit Note",
    guid: "CN-1",
    tags: "<PARTYLEDGERNAME>Old Buyer</PARTYLEDGERNAME><REFERENCE>SI-1</REFERENCE>",
    optional: false,
    narration: "",
    debit: "Service Charges",
    credit: "Old Buyer",
    amount: "20.00",
};
impl Entry {
    fn xml(&self) -> String {
        let line = |ledger: &str, positive: &str, sign: &str| {
            format!(
                "<LEDGERENTRIES.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{positive}</ISDEEMEDPOSITIVE><AMOUNT>{sign}{}</AMOUNT>\
                 </LEDGERENTRIES.LIST>",
                self.amount
            )
        };
        format!(
            "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{guid}</GUID><ALTERID>20</ALTERID>\
             <DATE>20261005</DATE><VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME>\
             <VOUCHERNUMBER>{guid}</VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED>\
             <ISOPTIONAL>{}</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE>\
             <NARRATION>{}</NARRATION>{}{}{}</VOUCHER>",
            if self.optional { "Yes" } else { "No" },
            self.narration,
            self.tags,
            line(self.debit, "Yes", "-"),
            line(self.credit, "No", ""),
            kind = self.kind,
            guid = self.guid,
        )
    }
}

/// The other program, holding the four ledgers and `vouchers`.
struct Fake(String);

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

impl TallyTransport for Fake {
    fn post(&self, request: &str) -> Result<String, TransportError> {
        let types = ["Sales", "Credit Note", "Receipt"]
            .iter()
            .map(|t| {
                format!(
                    "<VOUCHERTYPE NAME=\"{t}\" RESERVEDNAME=\"{t}\"><GUID>vt-{t}</GUID>\
                     <ALTERID>9</ALTERID><NAME>{t}</NAME></VOUCHERTYPE>"
                )
            })
            .collect::<Vec<String>>()
            .concat();
        let body = match (
            between(request, "SVFROMDATE"),
            between(request, "SVTODATE"),
            between(request, "ID").unwrap_or_default(),
        ) {
            (Some(from), Some(to), _) if (from..=to).contains(&"20261005") => self.0.clone(),
            (None, None, "LedgerlyLedgers") => ledgers(),
            (None, None, "LedgerlyVoucherTypes") => types,
            _ => String::new(),
        };
        Ok(format!(
            "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
             <COLLECTION>{body}</COLLECTION></DATA></BODY></ENVELOPE>"
        ))
    }
}

fn pull_again(api: &mut Api, vouchers: &[Entry]) -> Result<Outcome<ImportSummary>, ApiError> {
    let export = Fake(vouchers.iter().map(Entry::xml).collect());
    api.repull_tally_with(&export, "Test Traders", &CancelToken::new())
}

fn import(api: &mut Api, dir: &Path, what: XmlImport, body: &str) -> FileImportSummary {
    let path = dir.join("import.xml");
    std::fs::write(
        &path,
        format!(
            "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>{body}</TALLYMESSAGE>\
             </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    ok(api.import_tally_xml_file(what, &path))
}

fn overwrite(api: &mut Api, dir: &Path, vouchers: &[Entry]) -> FileImportSummary {
    let body: String = vouchers.iter().map(Entry::xml).collect();
    let what = XmlImport::Transactions(VoucherBehaviour {
        overwrite_same_guid: true,
    });
    import(api, dir, what, &body)
}

/// The company with `vouchers`, from a pull and from a file.
fn both(vouchers: &[Entry]) -> [(tempfile::TempDir, Api); 2] {
    let pulled_dir = tempfile::tempdir().unwrap();
    let mut pulled = empty(pulled_dir.path());
    let export = Fake(vouchers.iter().map(Entry::xml).collect());
    let _ = ok(pulled.import_tally_with(&export, "Test Traders", &CancelToken::new()));

    let file_dir = tempfile::tempdir().unwrap();
    let mut filed = empty(file_dir.path());
    let made = import(
        &mut filed,
        file_dir.path(),
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &ledgers(),
    );
    assert_eq!((made.created, made.errors), (4, 0), "{made}");
    let posted = overwrite(&mut filed, file_dir.path(), vouchers);
    assert_eq!(
        (posted.created, posted.errors),
        (vouchers.len(), 0),
        "{posted}"
    );
    [(pulled_dir, pulled), (file_dir, filed)]
}

fn voucher(api: &Api, guid: &str) -> Voucher {
    ok(api.books())
        .vouchers
        .values()
        .find(|v| v.tally.as_ref().is_some_and(|t| t.guid == guid))
        .unwrap()
        .clone()
}

// derived: CN-1 names SI-1, so SI-1 cannot leave the books. The pull is refused whole; the file's
// voucher is an exception. Both leave SI-1 regular, as the voucher screen does.
#[test]
fn an_import_does_not_make_a_held_invoice_optional() {
    let [(_dir, mut pulled), (dir, mut filed)] = both(&[SALE, NOTE]);
    let optional = || Entry {
        optional: true,
        ..SALE
    };
    match pull_again(&mut pulled, &[optional(), NOTE]) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.what.contains("SI-1"), "{u:?}");
            assert!(u.reason.contains("named by its number"), "{u:?}");
        }
        other => panic!("expected the pull to be refused, got {other:?}"),
    }
    let s = overwrite(&mut filed, dir.path(), &[optional()]);
    assert_eq!((s.altered, s.errors), (0, 1), "{s}");
    for api in [&pulled, &filed] {
        assert_eq!(voucher(api, "SI-1").status, VoucherStatus::Regular);
    }
}
