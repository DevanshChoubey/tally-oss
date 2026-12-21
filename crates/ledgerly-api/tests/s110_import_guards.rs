//! Round s110: a voucher overwritten by an import, from a file or by a pull again, answers to the
//! same guards as one altered on the voucher screen, and keeps what no export carries.
//!
//! Provenance: `derived`. "An optional voucher does not affect the books"
//! (<https://help.tallysolutions.com/create-optional-voucher/>, read 2026-12-21), so an invoice
//! that a credit note names would be missing from the return that the note is in; the screen
//! refuses that, and the import must too. The date a bank cleared a line is entered here and is in
//! no export, so importing the same export again leaves it. The company and its figures are
//! fictional: a sale of Rs 100, a credit note of Rs 20 against it and Rs 50 of interest received.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::Path;

use ledgerly_api::{
    Api, ApiError, BackupSettings, Command, CurrencyCommand, FileImportSummary, ImportSummary,
    MasterBehaviour, VoucherBehaviour, XmlImport,
};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, Date, Gstin, Outcome, Paise, Pan, SignedAmount, StateCode,
    gstin_check_character,
};
use ledgerly_model::{
    Address, BankAllocation, Company, EntityKind, Features, InstrumentKind, NegativeStockPolicy,
    OpeningBill, RegistrationType, Voucher, VoucherStatus,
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
const RECEIPT: Entry = Entry {
    kind: "Receipt",
    guid: "RC-1",
    tags: "",
    optional: false,
    narration: "interest",
    debit: "City Bank",
    credit: "Interest Received",
    amount: "50.00",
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

/// The other program, holding the four ledgers and some vouchers.
struct Fake {
    vouchers: String,
    ledgers: String,
}

impl Fake {
    fn holding(vouchers: &[Entry]) -> Self {
        Fake {
            vouchers: vouchers.iter().map(Entry::xml).collect(),
            ledgers: ledgers(),
        }
    }
}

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
            (Some(from), Some(to), _) if (from..=to).contains(&"20261005") => self.vouchers.clone(),
            (None, None, "LedgerlyLedgers") => self.ledgers.clone(),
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
    let export = Fake::holding(vouchers);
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
    let export = Fake::holding(vouchers);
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

fn bank_date(v: &Voucher) -> Option<Date> {
    v.ledger_lines
        .iter()
        .find_map(|l| l.rare.bank.as_ref().and_then(|b| b.bank_date))
}

/// Marks the bank line of the receipt as cleared on 7 October 2026.
fn clear(api: &mut Api) {
    let mut v = voucher(api, "RC-1");
    let mut lines = Vec::from(std::mem::take(&mut v.ledger_lines));
    lines[0].rare.bank = Some(BankAllocation {
        instrument: InstrumentKind::Neft,
        instrument_number: Some("N-77".to_owned()),
        instrument_date: None,
        bank_date: Some(date!(2026 - 10 - 07)),
        favouring: None,
    });
    v.ledger_lines = lines.into();
    ok(api.execute(Command::AlterVoucher(v)));
}

// derived: the export has no bank date. The same export again writes nothing in a pull, and a
// changed narration is taken with the bank date kept. An amount of 60 is not the 50 the bank
// cleared, so the overwrite is refused, with the date, and the receipt stays at 50.
#[test]
fn an_import_keeps_the_date_the_bank_cleared_a_line() {
    let [(_dir, mut pulled), (dir, mut filed)] = both(&[RECEIPT]);
    clear(&mut pulled);
    clear(&mut filed);
    let before = voucher(&pulled, "RC-1");
    let again = ok(pull_again(&mut pulled, &[RECEIPT]));
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(voucher(&pulled, "RC-1"), before);

    let renamed = || Entry {
        narration: "interest for the quarter",
        ..RECEIPT
    };
    let _ = ok(pull_again(&mut pulled, &[renamed()]));
    let s = overwrite(&mut filed, dir.path(), &[renamed()]);
    assert_eq!((s.altered, s.errors), (1, 0), "{s}");
    let dearer = || Entry {
        amount: "60.00",
        ..RECEIPT
    };
    match pull_again(&mut pulled, &[dearer()]) {
        Ok(Outcome::Unsupported(u)) => assert!(u.reason.contains("2026-10-07"), "{u:?}"),
        other => panic!("expected the pull to be refused, got {other:?}"),
    }
    let s = overwrite(&mut filed, dir.path(), &[dearer()]);
    assert_eq!((s.altered, s.errors), (0, 1), "{s}");
    for api in [&pulled, &filed] {
        let v = voucher(api, "RC-1");
        assert_eq!(&*v.narration, "interest for the quarter");
        assert_eq!(bank_date(&v), Some(date!(2026 - 10 - 07)));
        assert_eq!(v.ledger_lines[0].amount.amount, Paise::new(5_000));
    }
}

// derived: the bill of 100 is taken; its credit period is not read, and the import names the tag
// and the bill.
#[test]
fn a_bill_detail_that_is_not_read_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = empty(dir.path());
    let masters = ledgers().replace("<ISBILLWISEON>No<", "<ISBILLWISEON>Yes<");
    let made = import(
        &mut api,
        dir.path(),
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &masters,
    );
    assert_eq!(made.errors, 0, "{made}");
    let bill = "<BILLALLOCATIONS.LIST><NAME>B-1</NAME><BILLTYPE>New Ref</BILLTYPE>\
                <BILLCREDITPERIOD>30 Days</BILLCREDITPERIOD><AMOUNT>-100.00</AMOUNT>\
                </BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST>";
    let sale = SALE.xml().replacen("</LEDGERENTRIES.LIST>", bill, 1);
    let s = import(
        &mut api,
        dir.path(),
        XmlImport::default_transactions(),
        &sale,
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    let named = |n: &&ledgerly_api::ImportNote| {
        n.note.contains("BILLCREDITPERIOD") && n.note.contains("'B-1'")
    };
    assert_eq!(s.warnings.iter().filter(named).count(), 1, "{s}");
}

// derived: the export says of the buyer only that it is in Karnataka, and nothing of how a voucher
// type prints. The GSTIN and PAN entered here, and "print after saving", are therefore still here
// after the same export again, which writes nothing and names the GSTIN it does not have. A file
// that modifies the ledger with new data leaves them too, and takes its PIN code.
#[test]
fn an_import_does_not_take_away_what_was_entered_on_a_master() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = empty(dir.path());
    let state = "<PARENT>Sundry Debtors</PARENT><LEDSTATENAME>Karnataka</LEDSTATENAME>";
    let mut export = Fake::holding(&[SALE]);
    export.ledgers = ledgers().replace("<PARENT>Sundry Debtors</PARENT>", state);
    let token = CancelToken::new();
    let _ = ok(api.import_tally_with(&export, "Test Traders", &token));

    let gstin = format!(
        "29FGHIJ5678K1Z{}",
        gstin_check_character("29FGHIJ5678K1Z").unwrap()
    );
    let buyer = |api: &Api| {
        ok(api.books())
            .masters
            .ledgers
            .values()
            .find(|l| l.name == "Old Buyer")
            .unwrap()
            .clone()
    };
    let mut l = buyer(&api);
    let party = l.party.as_mut().unwrap();
    party.registration = RegistrationType::Regular;
    party.gstin = Some(Gstin::parse(&gstin).unwrap());
    party.pan = Some(Pan::parse("FGHIJ5678K").unwrap());
    ok(api.execute(Command::AlterLedger(l)));
    let mut sales = ok(api.books())
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Sales")
        .unwrap()
        .clone();
    sales.print_after_save = true;
    ok(api.execute(Command::AlterVoucherType(sales.clone())));

    let again = ok(api.repull_tally_with(&export, "Test Traders", &token));
    assert_eq!(again.events, 0, "{again:?}");
    let named = |w: &&String| w.contains("Old Buyer") && w.contains(&gstin);
    assert_eq!(again.warnings.iter().filter(named).count(), 1, "{again:?}");
    assert_eq!(ok(api.books()).masters.voucher_types[&sales.id], sales);

    let s = import(
        &mut api,
        dir.path(),
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &format!(
            "<LEDGER NAME=\"Old Buyer\"><NAME>Old Buyer</NAME>{state}<PINCODE>560001</PINCODE></LEDGER>"
        ),
    );
    assert_eq!((s.altered, s.errors), (1, 0), "{s}");
    let party = buyer(&api).party.unwrap();
    assert_eq!(party.registration, RegistrationType::Regular);
    assert_eq!(party.gstin.unwrap().as_str(), gstin);
    assert_eq!(party.pan.unwrap().as_str(), "FGHIJ5678K");
    assert_eq!(party.address.pincode.as_deref(), Some("560001"));
}

// derived: two pulls again that each change the narration take a backup each, in the folder set on
// the backup screen and under names of their own, though the clock here stands still.
#[test]
fn every_pull_again_backs_up_into_the_stored_folder() {
    let [(dir, mut api), _] = both(&[RECEIPT]);
    let folder = dir.path().join("kept");
    api.set_backup_settings(&BackupSettings {
        folder: Some(folder.clone()),
        ..BackupSettings::default()
    })
    .unwrap();
    let mut taken = Vec::new();
    for narration in ["first", "second"] {
        let changed = Entry {
            narration,
            ..RECEIPT
        };
        let done = ok(pull_again(&mut api, &[changed]));
        taken.push(done.backup.unwrap());
    }
    assert_ne!(taken[0], taken[1]);
    for backup in &taken {
        assert_eq!(backup.parent(), Some(folder.as_path()));
        assert!(backup.is_file());
    }
}

// derived: the buyer owed 100 when the books began, one old invoice of 100. An export that now says
// 150 leaves 50 that no bill explains; the ledger screen refuses that change, and so does the pull.
// The same 100 again is no change.
#[test]
fn a_pull_again_does_not_part_an_opening_balance_from_its_bills() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = empty(dir.path());
    let token = CancelToken::new();
    let export = |opening: &str| {
        let mut export = Fake::holding(&[RECEIPT]);
        export.ledgers = ledgers().replacen(
            "<ISBILLWISEON>No</ISBILLWISEON><OPENINGBALANCE>0<",
            &format!("<ISBILLWISEON>Yes</ISBILLWISEON><OPENINGBALANCE>-{opening}<"),
            1,
        );
        export
    };
    let _ = ok(api.import_tally_with(&export("100.00"), "Test Traders", &token));
    let buyer = ok(api.books())
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Old Buyer")
        .unwrap()
        .id;
    let bill = OpeningBill {
        name: "OLD-1".to_owned(),
        date: date!(2026 - 03 - 01),
        due_date: None,
        amount: SignedAmount::dr(Paise::new(10_000)),
        forex: None,
    };
    ok(
        api.execute(Command::Currency(CurrencyCommand::SetOpeningBills {
            ledger: buyer,
            bills: vec![bill],
        })),
    );
    let same = ok(api.repull_tally_with(&export("100.00"), "Test Traders", &token));
    assert_eq!(same.events, 0, "{same:?}");
    match api.repull_tally_with(&export("150.00"), "Test Traders", &token) {
        Ok(Outcome::Unsupported(u)) => {
            assert!(u.what.contains("Old Buyer"), "{u:?}");
            assert!(u.reason.contains("opening bills"), "{u:?}");
        }
        other => panic!("expected the pull to be refused, got {other:?}"),
    }
    let held = ok(api.books()).masters.ledgers[&buyer].opening;
    assert_eq!(held, SignedAmount::dr(Paise::new(10_000)));
}
