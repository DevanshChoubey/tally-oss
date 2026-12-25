//! Round s110: the company's own GSTIN on an imported voucher.
//!
//! Provenance: `derived`. `CMPGSTIN` is a String field of the Voucher object (row 129 of
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21), beside
//! `PartyGSTIN` of the other party (row 139). A voucher belongs to one registration (CGST Act
//! s.25(4)), so one of the company's own is recorded and any other is only reported. The company,
//! its file and its GSTINs are fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;

use ledgerly_api::{Api, ApiError, Command, CreatedId, ImportSummary, VoucherBehaviour, XmlImport};
use ledgerly_core::{
    Clock, CompanyId, Gstin, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EnterpriseClass, EntityKind, Features, GstRegistration,
    LedgerLine, MsmeFact, MsmeHistory, NegativeStockPolicy, Voucher, VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const KARNATAKA: &str = "29ABCDE1234F1ZW";
const MAHARASHTRA: &str = "27ABCDE1234F1Z0";
/// A GSTIN that is not the company's.
const TAMIL_NADU: &str = "33ABCDE1234F1Z7";

fn gstin(text: &str) -> Gstin {
    Gstin::parse(text).unwrap()
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// A new company registered as `own`.
fn company(own: &[&str]) -> (tempfile::TempDir, Api) {
    let registrations = own.iter().map(|text| GstRegistration {
        gstin: gstin(text),
        state: gstin(text).state().unwrap(),
        effective_from: date!(2026 - 04 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    });
    let company = Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Two States Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: registrations.collect(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            // GST needs a GSTIN (`Features::validate`).
            gst: !own.is_empty(),
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let clock = Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 12 - 21),
        time::Time::MIDNIGHT,
    ));
    let api = Api::create(&dir.path().join("company.ledgerly"), &company, clock).unwrap();
    (dir, api)
}

/// A receipt of 500.00 in cash from a customer, with `tag` as its own GSTIN.
fn receipt(tag: Option<&str>) -> String {
    let tag = tag.map_or_else(String::new, |t| {
        format!("<CMPGSTIN TYPE=\"String\">{t}</CMPGSTIN>")
    });
    format!(
        "<VOUCHER VCHTYPE=\"Receipt\" ACTION=\"Create\"><GUID>v-1</GUID><ALTERID>1</ALTERID>\
         <DATE>20260510</DATE><VOUCHERTYPENAME>Receipt</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>R1</VOUCHERNUMBER><PARTYLEDGERNAME>Buyer</PARTYLEDGERNAME>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>\
         <ISINVOICE>No</ISINVOICE>\
         {tag}<LEDGERENTRIES.LIST><LEDGERNAME>Buyer</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>500.00</AMOUNT></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Till</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-500.00</AMOUNT></LEDGERENTRIES.LIST>\
         </VOUCHER>"
    )
}

/// Writes the source's books with that receipt into `dir`.
fn source(dir: &tempfile::TempDir, tag: Option<&str>) -> std::path::PathBuf {
    let ledger = |name: &str, parent: &str| {
        format!(
            "<LEDGER NAME=\"{name}\"><GUID>l-{name}</GUID><ALTERID>1</ALTERID><NAME>{name}</NAME>\
             <PARENT>{parent}</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
        )
    };
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION></HEADER><BODY><DATA><TALLYMESSAGE>{}{}\
         <VOUCHERTYPE NAME=\"Receipt\"><GUID>vt-r</GUID><ALTERID>1</ALTERID><NAME>Receipt</NAME>\
         </VOUCHERTYPE></TALLYMESSAGE><TALLYMESSAGE>{}</TALLYMESSAGE></DATA></BODY></ENVELOPE>",
        ledger("Buyer", "Sundry Debtors"),
        ledger("Till", "Cash-in-Hand"),
        receipt(tag)
    );
    let path = dir.path().join("books.xml");
    std::fs::write(&path, xml).unwrap();
    path
}

/// Pulls the books with that receipt: a first import, or a pull again.
fn pull(dir: &tempfile::TempDir, api: &mut Api, tag: Option<&str>) -> ImportSummary {
    let path = source(dir, tag);
    let prepared = ok(api.prepare_tally_export_file(&path));
    ok(api.commit_prepared_import(prepared))
}

/// The one voucher of the books.
fn held(api: &Api) -> Voucher {
    let books = ok(api.books());
    assert_eq!(books.vouchers.len(), 1);
    books.vouchers.values().next().unwrap().clone()
}

/// The user records Karnataka on the one voucher, which records none. (One recorded does not change
/// on a voucher that keeps its number: the number is of that GSTIN's sequence.)
fn record_karnataka(api: &mut Api) {
    let mut v = held(api);
    assert_eq!(v.rare.gst_registration, None);
    v.rare.gst_registration = Some(gstin(KARNATAKA));
    ok(api.execute(Command::AlterVoucher(v)));
}

/// The warnings that name `gstin`.
fn naming(summary: &ImportSummary, gstin: &str) -> Vec<String> {
    let all = summary.warnings.iter();
    all.filter(|w| w.contains(gstin)).cloned().collect()
}

#[test]
fn a_gstin_of_the_company_is_recorded_from_the_source() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    let said = pull(&dir, &mut api, Some(MAHARASHTRA));
    let v = held(&api);
    assert_eq!(v.rare.gst_registration, Some(gstin(MAHARASHTRA)));
    assert!(!v.rare.extra.contains_key("CMPGSTIN"));
    assert_eq!(naming(&said, MAHARASHTRA), Vec::<String>::new());
}

#[test]
fn another_gstin_is_reported_and_not_recorded() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    let said = pull(&dir, &mut api, Some(TAMIL_NADU));
    assert_eq!(held(&api).rare.gst_registration, None);
    assert_eq!(naming(&said, TAMIL_NADU).len(), 1, "{said}");
}

#[test]
fn a_company_with_one_gstin_records_nothing() {
    let (dir, mut api) = company(&[KARNATAKA]);
    let said = pull(&dir, &mut api, Some(KARNATAKA));
    assert_eq!(held(&api).rare.gst_registration, None);
    assert_eq!(naming(&said, KARNATAKA), Vec::<String>::new());
}

#[test]
fn a_pull_again_fills_a_missing_gstin_and_never_changes_one() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    pull(&dir, &mut api, None);
    assert_eq!(held(&api).rare.gst_registration, None);
    pull(&dir, &mut api, Some(MAHARASHTRA));
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(MAHARASHTRA)));

    // The user records Karnataka on a voucher pulled with none. A source that gives none, or the
    // other one, leaves it.
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    pull(&dir, &mut api, None);
    record_karnataka(&mut api);
    pull(&dir, &mut api, None);
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(KARNATAKA)));
    let said = pull(&dir, &mut api, Some(MAHARASHTRA));
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(KARNATAKA)));
    assert_eq!(naming(&said, MAHARASHTRA).len(), 1, "{said}");
}

// derived: the file export writes what the import reads, so the GSTIN comes back with the voucher;
// and a file overwriting the voucher keeps the GSTIN the user recorded since.
#[test]
fn a_file_carries_the_gstin_and_an_overwrite_keeps_the_users() {
    let (dir, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    pull(&dir, &mut api, Some(MAHARASHTRA));
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let files = ok(api.export_tally_xml(&out));
    let text = std::fs::read_to_string(&files.vouchers_path).unwrap();
    assert!(
        text.contains(&format!("<CMPGSTIN>{MAHARASHTRA}</CMPGSTIN>")),
        "{text}"
    );

    // The same receipt in books that were pulled with no GSTIN, where the user records Karnataka.
    let (same, mut api) = company(&[KARNATAKA, MAHARASHTRA]);
    pull(&same, &mut api, None);
    record_karnataka(&mut api);
    let over = XmlImport::Transactions(VoucherBehaviour {
        overwrite_same_guid: true,
    });
    let said = ok(api.import_tally_xml_file(over, &files.vouchers_path));
    assert_eq!((said.created, said.errors), (0, 0), "{said}");
    assert_eq!(held(&api).rare.gst_registration, Some(gstin(KARNATAKA)));
    let noted = said
        .warnings
        .iter()
        .filter(|w| w.note.contains(MAHARASHTRA));
    assert_eq!(noted.count(), 1, "{said}");
}

// derived: the books were pulled before the company had its GSTIN, so the voucher holds the
// source's tag. Once Karnataka is entered, the company's only GSTIN, the voucher belongs to it with
// nothing recorded, so a pull again of the same source has nothing to change: a lock on the period
// (31 May covers 10 May) stops nothing and the voucher is as it was.
#[test]
fn a_gstin_entered_after_the_first_pull_changes_no_voucher() {
    let (dir, mut api) = company(&[]);
    pull(&dir, &mut api, Some(KARNATAKA));
    let before = held(&api);
    assert!(before.rare.extra.contains_key("CMPGSTIN"));
    let mut own = ok(api.books()).company.clone();
    own.features.gst = true;
    own.registrations = vec![GstRegistration {
        gstin: gstin(KARNATAKA),
        state: gstin(KARNATAKA).state().unwrap(),
        effective_from: date!(2026 - 04 - 01),
        composition: false,
        type_changes: Vec::new(),
        address: None,
    }];
    ok(api.alter_company(&own));
    ok(api.execute(Command::LockPeriod(date!(2026 - 05 - 31))));
    let said = pull(&dir, &mut api, Some(KARNATAKA));
    assert_eq!(held(&api), before);
    assert_eq!(naming(&said, KARNATAKA), Vec::<String>::new());
}

// derived: a sale carries GST (CGST Act s.7), so in a company with two GSTINs it is one of theirs
// (s.25(4)). The source does not say whose: the import says that one voucher is without. In a
// company with one GSTIN every sale is its own, and nothing is said.
#[test]
fn a_pull_says_how_many_vouchers_name_no_gstin() {
    let sale = |dir: &tempfile::TempDir| {
        let path = source(dir, None);
        let xml = std::fs::read_to_string(&path)
            .unwrap()
            .replace("Receipt", "Sales")
            .replace("Till", "Goods sold")
            .replace("Cash-in-Hand", "Sales Accounts")
            // The buyer is debited and the sales ledger credited.
            .replace(
                "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>500.00",
                "<D><A>-500.00",
            )
            .replace(
                "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-500.00",
                "<C><A>500.00",
            )
            .replace("<D><A>", "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>")
            .replace("<C><A>", "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>");
        std::fs::write(&path, xml).unwrap();
        path
    };
    for (own, said) in [(&[KARNATAKA, MAHARASHTRA][..], 1), (&[KARNATAKA][..], 0)] {
        let (dir, mut api) = company(own);
        let prepared = ok(api.prepare_tally_export_file(&sale(&dir)));
        let summary = ok(api.commit_prepared_import(prepared));
        assert_eq!(held(&api).rare.gst_registration, None);
        assert_eq!(
            naming(&summary, "1 voucher(s) of this import").len(),
            said,
            "{summary}"
        );
    }
}

/// Enters two equal payments of 100.00, says that they are no duplicate and deletes the second,
/// whose id that answer still names. Returns the id.
fn answered_and_deleted(api: &mut Api) -> VoucherId {
    let books = ok(api.books());
    let named = |name: &str| {
        let mut all = books.masters.ledgers.values();
        all.find(|l| l.name == name).unwrap().id
    };
    let payment = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let line = |ledger: LedgerId, amount: SignedAmount| LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let amount = Paise::new(10_000);
    let mut ids = Vec::new();
    for on in [date!(2026 - 12 - 01), date!(2026 - 12 - 03)] {
        let v = Voucher {
            id: VoucherId(0),
            type_id: payment,
            number: None,
            rare: ledgerly_model::VoucherRare::new(),
            date: on,
            status: VoucherStatus::Regular,
            mode: VoucherMode::AsVoucher,
            party: None,
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: "refund".into(),
            ledger_lines: vec![
                line(named("Buyer"), SignedAmount::dr(amount)),
                line(named("Till"), SignedAmount::cr(amount)),
            ]
            .into(),
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
        };
        ids.push(ok(api.execute(Command::PostVoucher(v))).posted.unwrap().id);
    }
    ok(api.mark_not_duplicate(ids[0], ids[1], date!(2026 - 12 - 21)));
    ok(api.execute(Command::DeleteVoucher(ids[1])));
    ids[1]
}

/// Enters a creditor with facts kept under its id, those of a micro enterprise, and
/// deletes it. Returns the id.
fn micro_and_deleted(api: &mut Api) -> LedgerId {
    let books = ok(api.books());
    let mut all = books.masters.ledgers.values();
    // Under Sundry Debtors, a party.
    let mut supplier = all.find(|l| l.name == "Buyer").unwrap().clone();
    supplier.id = LedgerId(0);
    "Old Supplier".clone_into(&mut supplier.name);
    supplier.tally = None;
    supplier.reserved = None;
    let id = match ok(api.execute(Command::CreateLedger(supplier))).created {
        Some(CreatedId::Ledger(id)) => id,
        other => panic!("{other:?}"),
    };
    let micro = MsmeHistory::new(vec![MsmeFact {
        from: date!(2026 - 04 - 01),
        class: EnterpriseClass::Micro,
        udyam: Some("UDYAM-KR-00-0000001".to_owned()),
        trader: Some(false),
        agreed_days: Some(30),
    }])
    .unwrap();
    ok(api.set_msme_supplier(id, &micro));
    ok(api.execute(Command::DeleteLedger(id)));
    id
}

/// The source with one more receipt, of 11 May, and one more ledger.
fn grown_source(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let path = source(dir, None);
    let first = receipt(None);
    let second = first
        .replace("v-1", "v-2")
        .replace("R1", "R2")
        .replace("20260510", "20260511");
    let xml = std::fs::read_to_string(&path)
        .unwrap()
        .replace(&first, &format!("{first}{second}"))
        .replace(
            "<VOUCHERTYPE NAME=",
            "<LEDGER NAME=\"New Supplier\"><GUID>l-new</GUID><ALTERID>1</ALTERID>\
             <NAME>New Supplier</NAME><PARENT>Sundry Creditors</PARENT>\
             <OPENINGBALANCE>0</OPENINGBALANCE></LEDGER><VOUCHERTYPE NAME=",
        );
    std::fs::write(&path, xml).unwrap();
    path
}

// derived: what was stated of one supplier (MSMED Act s.2(n)) and of one pair of payments was stated
// of no other. A pull again numbers its new ledger and voucher itself, and must not give them the
// ids of the deleted ones that those facts are kept under.
#[test]
fn a_pull_again_gives_no_deleted_id_that_something_names() {
    let (dir, mut api) = company(&[KARNATAKA]);
    pull(&dir, &mut api, None);
    let voucher = answered_and_deleted(&mut api);
    let ledger = micro_and_deleted(&mut api);
    let prepared = ok(api.prepare_tally_export_file(&grown_source(&dir)));
    ok(api.commit_prepared_import(prepared));
    let books = ok(api.books());
    assert_eq!(books.vouchers.len(), 3, "two receipts and a payment");
    assert!(books.vouchers.get(&voucher).is_none());
    let mut all = books.masters.ledgers.values();
    let new = all.find(|l| l.name == "New Supplier").unwrap().id;
    assert_ne!(new, ledger);
    assert_eq!(api.msme_suppliers().unwrap().get(&new), None);
}

// derived: as above, for the vouchers of a file. The receipt already pulled is matched by its GUID
// and left as it is; the one of 11 May is new.
#[test]
fn a_file_gives_no_deleted_voucher_id_that_something_names() {
    let (dir, mut api) = company(&[KARNATAKA]);
    pull(&dir, &mut api, None);
    let voucher = answered_and_deleted(&mut api);
    let only_new = XmlImport::Transactions(VoucherBehaviour {
        overwrite_same_guid: false,
    });
    let said = ok(api.import_tally_xml_file(only_new, &grown_source(&dir)));
    assert_eq!((said.created, said.errors), (1, 0), "{said}");
    assert!(ok(api.books()).vouchers.get(&voucher).is_none());
}
