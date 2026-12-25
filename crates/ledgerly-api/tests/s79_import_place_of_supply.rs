//! Round s79: an imported voucher keeps its place of supply, supplier reference, reference date
//! and reverse-charge mark, so the GST engine can work out an imported invoice.
//!
//! Sources, read 2026-12-20. The voucher tags `PLACEOFSUPPLY`, `REFERENCE` and `REFERENCEDATE` are
//! the voucher elements of github.com/Accounting-Companion/TallyConnector,
//! `src/TallyConnector.Models/Base/Voucher.cs`; the reverse-charge tag `GSTOVRDNISREVCHARGEAPPL`
//! is the upper-cased storage name `GSTOvrdnIsRevChargeAppl` that
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/> lists for the voucher
//! (its `Yes` / `No` values follow the other logical flags; pending an observed capture). Nothing
//! here is `observed` by this project: every file is a hand-made fixture and each expected value
//! is `derived` in the test.
//!
//! Common working. The company is in Karnataka (29) and the buyer too, so a supply there is
//! intra-State: CGST and SGST. Services of Rs 10,000.00 at 18 per cent give CGST 9 per cent =
//! Rs 900.00 (90,000 paise) and SGST Rs 900.00; invoice Rs 11,800.00 (1,180,000 paise).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{
    Api, ApiError, Command, FileImportSummary, ImportSummary, MasterBehaviour, XmlImport,
};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, Gstin, LedgerId, Outcome, Paise, Period, StateCode,
    gstin_check_character,
};
use ledgerly_gst::gstr1::Bucket;
use ledgerly_model::{
    Address, BillAllocation, BillRefKind, Books, Company, EntityKind, Features, GstRegistration,
    NegativeStockPolicy, Voucher,
};
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

fn company(gst: bool) -> Company {
    let first14 = "29ABCDE1234F1Z";
    let gstin = format!("{first14}{}", gstin_check_character(first14).unwrap());
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(29).unwrap(),
        pan: None,
        registrations: if gst {
            vec![GstRegistration {
                gstin: Gstin::parse(&gstin).unwrap(),
                state: StateCode::new(29).unwrap(),
                effective_from: date!(2026 - 04 - 01),
                composition: false,
                type_changes: Vec::new(),
                address: None,
            }]
        } else {
            Vec::new()
        },
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features {
            gst,
            ..Features::default()
        },
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

/// Karnataka, code 29.
fn ka() -> StateCode {
    StateCode::new(29).unwrap()
}

fn gstin() -> Gstin {
    let first14 = "29ABCDE1234F1Z";
    Gstin::parse(&format!(
        "{first14}{}",
        gstin_check_character(first14).unwrap()
    ))
    .unwrap()
}

fn october() -> Period {
    Period::new(date!(2026 - 10 - 01), date!(2026 - 10 - 31)).unwrap()
}

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

fn id_of(api: &Api, name: &str) -> LedgerId {
    books(api)
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no ledger {name}"))
        .id
}

fn envelope(messages: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{messages}\
         </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
    )
}

fn import_file(api: &mut Api, dir: &Path, what: XmlImport, body: &str) -> FileImportSummary {
    let path: PathBuf = dir.join("import.xml");
    std::fs::write(&path, envelope(body)).unwrap();
    ok(api.import_tally_xml_file(what, &path))
}

fn masters_xml() -> String {
    let buyer = "<LEDGER Action=\"Create\"><NAME>Ka Buyer</NAME><PARENT>Sundry Debtors</PARENT>\
         <LEDSTATENAME>Karnataka</LEDSTATENAME><COUNTRYNAME>India</COUNTRYNAME>\
         <GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>"
        .to_owned()
        + &format!(
            "<PARTYGSTIN>29FGHIJ5678K1Z{}</PARTYGSTIN></LEDGER>",
            gstin_check_character("29FGHIJ5678K1Z").unwrap()
        );
    let services = "<LEDGER Action=\"Create\"><NAME>Service Charges</NAME>\
         <PARENT>Sales Accounts</PARENT><GSTDETAILS.LIST><APPLICABLEFROM>20260401\
         </APPLICABLEFROM><TAXABILITY>Taxable</TAXABILITY>\
         <ISREVERSECHARGEAPPLICABLE>No</ISREVERSECHARGEAPPLICABLE><STATEWISEDETAILS.LIST>\
         <STATENAME>&#4; Any</STATENAME><RATEDETAILS.LIST><GSTRATEDUTYHEAD>IGST\
         </GSTRATEDUTYHEAD><GSTRATE>18</GSTRATE></RATEDETAILS.LIST></STATEWISEDETAILS.LIST>\
         </GSTDETAILS.LIST></LEDGER>";
    let duty = |name: &str, head: &str| {
        format!(
            "<LEDGER Action=\"Create\"><NAME>{name}</NAME><PARENT>Duties &amp; Taxes</PARENT>\
             <TAXTYPE>GST</TAXTYPE><GSTDUTYHEAD>{head}</GSTDUTYHEAD>\
             <RATEOFTAXCALCULATION>9</RATEOFTAXCALCULATION></LEDGER>"
        )
    };
    format!(
        "{buyer}{services}{}{}",
        duty("Output CGST", "CGST"),
        duty("Output SGST", "SGST/UTGST")
    )
}

/// An imported company with GST on: the masters of a Karnataka buyer, a services ledger at 18 per
/// cent and the two duty ledgers, from a file.
fn imported_company() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = ok(Api::create_company(
        &dir.path().join("g.ledgerly"),
        &company(true),
        clock(),
    ));
    let s = import_file(
        &mut api,
        dir.path(),
        XmlImport::Masters(MasterBehaviour::IgnoreDuplicates),
        &masters_xml(),
    );
    assert_eq!((s.created, s.errors), (4, 0), "{s}");
    (dir, api)
}

const FLAGS: &str = "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
    <ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>Yes</ISINVOICE>";

fn entry(ledger: &str, deemed_positive: bool, amount: &str) -> String {
    format!(
        "<ALLLEDGERENTRIES.LIST><LEDGERNAME>{ledger}</LEDGERNAME><ISDEEMEDPOSITIVE>{}\
         </ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT></ALLLEDGERENTRIES.LIST>",
        if deemed_positive { "Yes" } else { "No" }
    )
}

/// A sale of Rs 10,000.00 of services dated 5 October 2026 with the CGST and SGST given in rupees
/// (a decimal string) and `tags` as written in the voucher.
fn sale(guid: &str, number: &str, cgst: &str, sgst: &str, party_total: &str, tags: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Sales\" ACTION=\"Create\"><GUID>{guid}</GUID><DATE>20261005</DATE>\
         <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>{number}</VOUCHERNUMBER>\
         <PARTYLEDGERNAME>Ka Buyer</PARTYLEDGERNAME>{FLAGS}{tags}{}{}{}{}</VOUCHER>",
        entry("Ka Buyer", true, &format!("-{party_total}")),
        entry("Service Charges", false, "10000.00"),
        entry("Output CGST", false, cgst),
        entry("Output SGST", false, sgst),
    )
}

const SUPPLY_TAGS: &str = "<PLACEOFSUPPLY>Karnataka</PLACEOFSUPPLY><REFERENCE>PO-1</REFERENCE>\
    <REFERENCEDATE>20261002</REFERENCEDATE>";

fn import_vouchers(api: &mut Api, dir: &Path, body: &str) -> FileImportSummary {
    import_file(api, dir, XmlImport::default_transactions(), body)
}

fn only_voucher(api: &Api) -> Voucher {
    let b = books(api);
    assert_eq!(b.vouchers.len(), 1);
    b.vouchers.values().next().unwrap().clone()
}

#[test]
fn a_file_sale_whose_tax_agrees_is_stored_and_counted() {
    let (dir, mut api) = imported_company();
    let s = import_vouchers(
        &mut api,
        dir.path(),
        &sale("v-1", "SI-1", "900.00", "900.00", "11800.00", SUPPLY_TAGS),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert!(
        !s.warnings
            .iter()
            .any(|n| n.note.contains("place of supply")),
        "{:?}",
        s.warnings
    );
    let v = only_voucher(&api);
    // derived: the three tags are read into the fields and no longer kept as extra tags.
    assert_eq!(v.place_of_supply, Some(ka()));
    assert_eq!(v.reference.as_deref(), Some("PO-1"));
    assert_eq!(v.reference_date, Some(date!(2026 - 10 - 02)));
    assert!(!v.reverse_charge);
    assert!(!v.rare.extra.contains_key("PLACEOFSUPPLY"));
    assert!(!v.rare.extra.contains_key("REFERENCE"));
    assert!(!v.rare.extra.contains_key("REFERENCEDATE"));
    // derived: the posted tax agrees with the engine, so the GST block is stored.
    assert!(v.gst.is_some());

    let r = ok(api.gstr1(&gstin(), october()));
    assert_ne!(
        r.buckets.iter().find(|b| b.voucher == v.id).unwrap().bucket,
        Bucket::Mismatch
    );
    // derived: one B2B invoice to the buyer's GSTIN, value Rs 11,800.00, place of supply 29.
    assert_eq!(r.gstr1.b2b.len(), 1);
    let invoices = &r.gstr1.b2b[0].invoices;
    assert_eq!(invoices.len(), 1);
    assert_eq!(invoices[0].value, Paise::new(1_180_000));
    assert_eq!(invoices[0].pos, StateCode::new(29).unwrap());
    assert!(!invoices[0].reverse_charge);

    let w = ok(api.gstr3b(&gstin(), october()));
    assert_eq!(w.outward_taxable_value, Paise::new(1_000_000));
    assert_eq!(w.outward_tax.central, Paise::new(90_000));
    assert_eq!(w.outward_tax.state_ut, Paise::new(90_000));
    assert_eq!(w.outward_tax.integrated, Paise::ZERO);
    assert_eq!(w.outward_vouchers, vec![v.id]);
}

#[test]
fn the_same_sale_one_paisa_off_is_posted_as_the_file_has_it_and_named() {
    let (dir, mut api) = imported_company();
    let s = import_vouchers(
        &mut api,
        dir.path(),
        &sale("v-1", "SI-1", "900.01", "900.00", "11800.01", SUPPLY_TAGS),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    // derived: 9 per cent of Rs 10,000.00 is Rs 900.00 of CGST and the file posts Rs 900.01; both
    // amounts are in the warning, in rupees.
    let warning = s
        .warnings
        .iter()
        .find(|n| n.note.contains("posted as the file has it"))
        .unwrap_or_else(|| panic!("{:?}", s.warnings));
    assert!(warning.note.contains("Rs 900.01"), "{}", warning.note);
    assert!(warning.note.contains("Rs 900.00"), "{}", warning.note);
    let v = only_voucher(&api);
    assert!(v.gst.is_none());
    assert_eq!(v.place_of_supply, Some(ka()));
    // The posted lines are the file's: the party owes Rs 11,800.01.
    let party = id_of(&api, "Ka Buyer");
    let owed = v.ledger_lines.iter().find(|l| l.ledger == party).unwrap();
    assert_eq!(owed.amount.amount, Paise::new(1_180_001));

    let ret = ok(api.gstr1(&gstin(), october()));
    let listed = ret.buckets.iter().find(|b| b.voucher == v.id).unwrap();
    assert_eq!(listed.bucket, Bucket::Mismatch);
    assert!(
        listed.reason.as_deref().unwrap().contains("Rs 900.01"),
        "{listed:?}"
    );
    match api.gstr3b(&gstin(), october()).unwrap() {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("it is not counted"), "{u:?}");
            assert!(u.reason.contains("Rs 900.01"), "{u:?}");
        }
        other @ Outcome::Value(_) => {
            panic!("expected the working to name the voucher, got {other:?}")
        }
    }
}

#[test]
fn a_taxable_file_sale_with_no_tax_line_is_named_and_not_counted() {
    let (dir, mut api) = imported_company();
    let xml = format!(
        "<VOUCHER VCHTYPE=\"Sales\" ACTION=\"Create\"><GUID>v-2</GUID><DATE>20261005</DATE>\
         <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>SI-2</VOUCHERNUMBER>\
         <PARTYLEDGERNAME>Ka Buyer</PARTYLEDGERNAME>{FLAGS}{SUPPLY_TAGS}{}{}</VOUCHER>",
        entry("Ka Buyer", true, "-10000.00"),
        entry("Service Charges", false, "10000.00"),
    );
    let s = import_vouchers(&mut api, dir.path(), &xml);
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    // derived: the file posts no CGST and 18 per cent on Rs 10,000.00 gives Rs 900.00 of it.
    assert!(
        s.warnings
            .iter()
            .any(|n| n.note.contains("CGST of Rs 0.00") && n.note.contains("Rs 900.00")),
        "{:?}",
        s.warnings
    );
    let v = only_voucher(&api);
    assert!(v.gst.is_none());
    let ret = ok(api.gstr1(&gstin(), october()));
    let listed = ret.buckets.iter().find(|b| b.voucher == v.id).unwrap();
    assert_eq!(listed.bucket, Bucket::Mismatch);
    match api.gstr3b(&gstin(), october()).unwrap() {
        Outcome::Unsupported(u) => assert!(u.reason.contains("it is not counted"), "{u:?}"),
        other @ Outcome::Value(_) => {
            panic!("expected the working to name the voucher, got {other:?}")
        }
    }
}

#[test]
fn only_the_narration_of_an_unstored_voucher_may_change() {
    let (dir, mut api) = imported_company();
    import_vouchers(
        &mut api,
        dir.path(),
        &sale("v-1", "SI-1", "900.01", "900.00", "11800.01", SUPPLY_TAGS),
    );
    let v = only_voucher(&api);
    assert!(v.gst.is_none());

    // derived: a narration is not an input of the GST, so the voucher is kept as it is.
    let mut narrated = v.clone();
    narrated.narration = "Corrected buyer note".into();
    ok(api.execute(Command::AlterVoucher(narrated)));
    let after = only_voucher(&api);
    assert_eq!(&*after.narration, "Corrected buyer note");
    assert_eq!(after.ledger_lines, v.ledger_lines);

    // derived: services Rs 10,001.00 give CGST 900.09, not the 900.01 typed, so the normal check
    // refuses the change.
    let party = id_of(&api, "Ka Buyer");
    let services = id_of(&api, "Service Charges");
    let mut changed = after.clone();
    let mut lines = changed.ledger_lines.to_vec();
    for l in &mut lines {
        if l.ledger == services {
            l.amount.amount = Paise::new(1_000_100);
        }
        if l.ledger == party {
            l.amount.amount = Paise::new(1_180_101);
        }
    }
    changed.ledger_lines = lines.into();
    let refused = api.execute(Command::AlterVoucher(changed));
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(only_voucher(&api).ledger_lines, v.ledger_lines);
}

#[test]
fn an_unknown_state_name_leaves_the_field_empty_with_a_note() {
    let (dir, mut api) = imported_company();
    let tags = "<PLACEOFSUPPLY>Atlantis</PLACEOFSUPPLY>";
    let s = import_vouchers(
        &mut api,
        dir.path(),
        &sale("v-1", "SI-1", "900.00", "900.00", "11800.00", tags),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    // derived: 'Atlantis' is no Indian State, so the place of supply is empty and the value is
    // said and kept among the voucher's other tags.
    assert!(
        s.warnings.iter().any(|n| n
            .note
            .contains("place of supply 'Atlantis' is not an Indian state")),
        "{:?}",
        s.warnings
    );
    let v = only_voucher(&api);
    assert_eq!(v.place_of_supply, None);
    assert_eq!(
        v.rare.extra.get("PLACEOFSUPPLY").map(ToString::to_string),
        Some("Atlantis".to_owned())
    );
}

#[test]
fn a_missing_tag_stays_empty_and_a_bad_value_is_noted() {
    let (dir, mut api) = imported_company();
    let tags = "<REFERENCEDATE>2nd October</REFERENCEDATE><GSTOVRDNISREVCHARGEAPPL>Maybe\
        </GSTOVRDNISREVCHARGEAPPL>";
    let s = import_vouchers(
        &mut api,
        dir.path(),
        &sale("v-1", "SI-1", "900.00", "900.00", "11800.00", tags),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    let notes: Vec<&str> = s.warnings.iter().map(|n| n.note.as_str()).collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("reference date '2nd October'")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("reverse charge value 'Maybe'")),
        "{notes:?}"
    );
    // No place of supply tag: the field is empty, not guessed from the buyer's State.
    let v = only_voucher(&api);
    assert_eq!(v.place_of_supply, None);
    assert_eq!(v.reference, None);
    assert_eq!(v.reference_date, None);
    assert!(!v.reverse_charge);
}

#[test]
fn reference_date_and_reverse_charge_are_read_and_exported_back() {
    let (dir, mut api) = imported_company();
    // A sale with no tax lines, so only the four fields are in question.
    let tags = "<PLACEOFSUPPLY>Karnataka</PLACEOFSUPPLY><REFERENCE>PO-9</REFERENCE>\
        <REFERENCEDATE>20261002</REFERENCEDATE>\
        <GSTOVRDNISREVCHARGEAPPL>Yes</GSTOVRDNISREVCHARGEAPPL>";
    let xml = format!(
        "<VOUCHER VCHTYPE=\"Sales\" ACTION=\"Create\"><GUID>v-9</GUID><DATE>20261005</DATE>\
         <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>SI-9</VOUCHERNUMBER>\
         <PARTYLEDGERNAME>Ka Buyer</PARTYLEDGERNAME>{FLAGS}{tags}{}{}</VOUCHER>",
        entry("Ka Buyer", true, "-10000.00"),
        entry("Service Charges", false, "10000.00"),
    );
    let s = import_vouchers(&mut api, dir.path(), &xml);
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    let v = only_voucher(&api);
    // derived: each tag is read as written.
    assert_eq!(v.place_of_supply, Some(ka()));
    assert_eq!(v.reference.as_deref(), Some("PO-9"));
    assert_eq!(v.reference_date, Some(date!(2026 - 10 - 02)));
    assert!(v.reverse_charge);
    assert!(!v.rare.extra.contains_key("GSTOVRDNISREVCHARGEAPPL"));

    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    let summary = ok(api.export_tally_xml(&out));
    // derived: the four fields are written, so the voucher is not listed as lacking them.
    assert!(
        !summary
            .left_out
            .iter()
            .any(|l| l.object.starts_with("voucher")),
        "{:?}",
        summary.left_out
    );
    let written = std::fs::read_to_string(&summary.vouchers_path).unwrap();
    for tag in [
        "<PLACEOFSUPPLY>Karnataka</PLACEOFSUPPLY>",
        "<REFERENCE>PO-9</REFERENCE>",
        "<REFERENCEDATE>20261002</REFERENCEDATE>",
        "<GSTOVRDNISREVCHARGEAPPL>Yes</GSTOVRDNISREVCHARGEAPPL>",
    ] {
        assert!(written.contains(tag), "{tag} is not in {written}");
    }

    // The export reads back into another company as the same four values.
    let mut other = ok(Api::create_company(
        &dir.path().join("b.ledgerly"),
        &company(false),
        clock(),
    ));
    let m = ok(other.import_tally_xml_file(
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &summary.masters_path,
    ));
    assert_eq!(m.errors, 0, "{:?}", m.exceptions);
    let t =
        ok(other.import_tally_xml_file(XmlImport::default_transactions(), &summary.vouchers_path));
    assert_eq!(t.errors, 0, "{:?}", t.exceptions);
    let back = only_voucher(&other);
    assert_eq!(back.place_of_supply, v.place_of_supply);
    assert_eq!(back.reference, v.reference);
    assert_eq!(back.reference_date, v.reference_date);
    assert_eq!(back.reverse_charge, v.reverse_charge);
    // derived: the file gives the buyer's line no bill, so it is On Account, which has no name; it
    // is written without one and read back the same.
    let bills = |of: &Voucher| {
        of.ledger_lines
            .iter()
            .flat_map(|l| l.bills.to_vec())
            .collect()
    };
    let (written_bills, read_bills): (Vec<BillAllocation>, Vec<BillAllocation>) =
        (bills(&v), bills(&back));
    assert_eq!(written_bills.len(), 1);
    assert_eq!(written_bills[0].kind, BillRefKind::OnAccount);
    assert_eq!(written_bills[0].name, "");
    assert_eq!(read_bills, written_bills);
}

// ---------------------------------------------------------------------------------------------
// The live pull
// ---------------------------------------------------------------------------------------------

fn wrap(inner: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
         <COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

const PULLED_LEDGERS: &str = "\
<LEDGER NAME=\"Ka Buyer\" RESERVEDNAME=\"\"><GUID>l-buyer</GUID><ALTERID>1</ALTERID>\
<NAME>Ka Buyer</NAME><PARENT>Sundry Debtors</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>\
<LEDGER NAME=\"Service Charges\" RESERVEDNAME=\"\"><GUID>l-serv</GUID><ALTERID>2</ALTERID>\
<NAME>Service Charges</NAME><PARENT>Sales Accounts</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>\
</LEDGER>";

const PULLED_TYPES: &str = "\
<VOUCHERTYPE NAME=\"Sales\" RESERVEDNAME=\"Sales\"><GUID>vt-s</GUID><ALTERID>3</ALTERID>\
<NAME>Sales</NAME></VOUCHERTYPE>";

/// A served export of two ledgers and one sale dated 5 October 2026.
struct Fake {
    voucher: String,
}

impl TallyTransport for Fake {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        if let (Some(from), Some(to)) = (
            between(xml_request, "SVFROMDATE"),
            between(xml_request, "SVTODATE"),
        ) {
            let day = "20261005";
            return Ok(wrap(if (from..=to).contains(&day) {
                &self.voucher
            } else {
                ""
            }));
        }
        let body = match between(xml_request, "ID").unwrap_or_default() {
            "LedgerlyLedgers" => PULLED_LEDGERS,
            "LedgerlyVoucherTypes" => PULLED_TYPES,
            _ => "",
        };
        Ok(wrap(body))
    }
}

fn pulled_sale(tags: &str) -> String {
    format!(
        "<VOUCHER VCHTYPE=\"Sales\"><GUID>pv-1</GUID><ALTERID>20</ALTERID><DATE>20261005</DATE>\
         <VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>SI-7</VOUCHERNUMBER>{FLAGS}\
         <PARTYLEDGERNAME>Ka Buyer</PARTYLEDGERNAME>{tags}\
         <LEDGERENTRIES.LIST><LEDGERNAME>Ka Buyer</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-10000.00</AMOUNT></LEDGERENTRIES.LIST>\
         <LEDGERENTRIES.LIST><LEDGERNAME>Service Charges</LEDGERNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>10000.00</AMOUNT></LEDGERENTRIES.LIST>\
         </VOUCHER>"
    )
}

fn pull(tags: &str) -> (tempfile::TempDir, Api, ImportSummary) {
    let dir = tempfile::tempdir().unwrap();
    let mut api = Api::create(&dir.path().join("p.ledgerly"), &company(false), clock()).unwrap();
    let export = Fake {
        voucher: pulled_sale(tags),
    };
    let summary = match api
        .import_tally_with(&export, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(s) => s,
        other @ Outcome::Unsupported(_) => panic!("expected a committed import, got {other:?}"),
    };
    (dir, api, summary)
}

#[test]
fn a_live_pull_of_a_sale_reads_its_place_of_supply_and_reference() {
    let (_dir, api, summary) = pull(&format!(
        "{SUPPLY_TAGS}<GSTOVRDNISREVCHARGEAPPL>No</GSTOVRDNISREVCHARGEAPPL>"
    ));
    assert!(
        !summary
            .warnings
            .iter()
            .any(|w| w.contains("place of supply")),
        "{:?}",
        summary.warnings
    );
    let v = only_voucher(&api);
    // derived: each tag is read as written; "No" is reverse charge not applied.
    assert_eq!(v.place_of_supply, Some(ka()));
    assert_eq!(v.reference.as_deref(), Some("PO-1"));
    assert_eq!(v.reference_date, Some(date!(2026 - 10 - 02)));
    assert!(!v.reverse_charge);
    assert!(!v.rare.extra.contains_key("PLACEOFSUPPLY"));
    assert!(!v.rare.extra.contains_key("GSTOVRDNISREVCHARGEAPPL"));
}

#[test]
fn a_live_pull_with_an_unknown_state_leaves_it_empty_and_says_so() {
    let (_dir, api, summary) = pull("<PLACEOFSUPPLY>Atlantis</PLACEOFSUPPLY>");
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("place of supply 'Atlantis' is not an Indian state")),
        "{:?}",
        summary.warnings
    );
    assert_eq!(only_voucher(&api).place_of_supply, None);
}

#[test]
fn a_pull_again_keeps_a_value_set_here_and_takes_a_missing_one_from_the_export() {
    let (_dir, mut api, _) = pull("<REFERENCE>PO-1</REFERENCE>");
    let v = only_voucher(&api);
    assert_eq!(v.reference.as_deref(), Some("PO-1"));
    assert_eq!(v.place_of_supply, None);

    // The user sets a place of supply here; the export then says Maharashtra and another
    // reference. derived: the place of supply and reference set here are kept; the reference date,
    // missing here, is taken from the export.
    let mut set = v.clone();
    set.place_of_supply = Some(ka());
    ok(api.execute(Command::AlterVoucher(set)));
    let again = Fake {
        voucher: pulled_sale(
            "<PLACEOFSUPPLY>Maharashtra</PLACEOFSUPPLY><REFERENCE>PO-2</REFERENCE>\
             <REFERENCEDATE>20261003</REFERENCEDATE>",
        )
        .replace("<ALTERID>20<", "<ALTERID>21<"),
    };
    match api
        .repull_tally_with(&again, "Test Traders", &CancelToken::new())
        .unwrap()
    {
        Outcome::Value(_) => {}
        other @ Outcome::Unsupported(_) => panic!("expected the pull to commit, got {other:?}"),
    }
    let after = only_voucher(&api);
    assert_eq!(after.place_of_supply, Some(ka()));
    assert_eq!(after.reference.as_deref(), Some("PO-1"));
    // The reference date was missing here, so it is taken from the export.
    assert_eq!(after.reference_date, Some(date!(2026 - 10 - 03)));
}

// Round s110, derived: the file path says the same of a sale taken in Cash whose source gives the
// buyer's GSTIN (<PARTYGSTIN>, row 139 of the tags page): the voucher is imported and named.
#[test]
fn a_file_cash_sale_that_names_a_registered_buyer_is_named() {
    let (dir, mut api) = imported_company();
    let tags = format!("{SUPPLY_TAGS}<PARTYGSTIN>27RSTUV3456W1Z1</PARTYGSTIN>");
    let body = sale("v-1", "SI-1", "900.00", "900.00", "11800.00", &tags);
    let s = import_vouchers(&mut api, dir.path(), &body.replace("Ka Buyer", "Cash"));
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    let named: Vec<_> = s
        .warnings
        .iter()
        .filter(|n| n.note.contains("27RSTUV3456W1Z1"))
        .collect();
    assert_eq!(named.len(), 1, "{:?}", s.warnings);
    assert!(named[0].object.contains("SI-1"), "{named:?}");
}

// Round s110, derived: the pull now asks for the voucher's party GSTIN. A voucher pulled before
// that holds none; a pull again that brings it changes no figure, so the voucher stays as it is,
// even when the books are locked for its date.
#[test]
fn a_pull_again_that_only_adds_the_party_gstin_changes_nothing() {
    let (_dir, mut api, _) = pull(SUPPLY_TAGS);
    ok(api.execute(Command::LockPeriod(date!(2026 - 10 - 31))));
    let before = only_voucher(&api);
    let again = Fake {
        voucher: pulled_sale(&format!(
            "{SUPPLY_TAGS}<PARTYGSTIN>27RSTUV3456W1Z1</PARTYGSTIN>"
        )),
    };
    let _ = ok(api.repull_tally_with(&again, "Test Traders", &CancelToken::new()));
    assert_eq!(only_voucher(&api), before);
}

/// [`Fake`] with more ledgers in the export.
struct FakeWith(Fake, String);

const CASH_LEDGER: &str = "<LEDGER NAME=\"Cash\" RESERVEDNAME=\"\"><GUID>l-cash</GUID>\
    <ALTERID>4</ALTERID><NAME>Cash</NAME><PARENT>Cash-in-Hand</PARENT>\
    <OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>";

impl TallyTransport for FakeWith {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        if between(xml_request, "ID") == Some("LedgerlyLedgers") {
            return Ok(wrap(&format!("{PULLED_LEDGERS}{}", self.1)));
        }
        self.0.post(xml_request)
    }
}

// Round s110, derived: a sale taken in Cash and pulled before the pull asked for the buyer's GSTIN.
// A pull again brings it, because GSTR-1 holds the sale back by it; in a locked period the voucher
// is kept as it is, and the pull says so instead of being refused.
#[test]
fn a_pull_again_brings_the_buyers_gstin_to_a_cash_sale() {
    let export = |tags: &str| {
        let voucher = pulled_sale(tags).replace("Ka Buyer", "Cash");
        FakeWith(Fake { voucher }, CASH_LEDGER.to_owned())
    };
    let named = format!("{SUPPLY_TAGS}<PARTYGSTIN>27RSTUV3456W1Z1</PARTYGSTIN>");
    for locked in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut api =
            Api::create(&dir.path().join("p.ledgerly"), &company(false), clock()).unwrap();
        let token = CancelToken::new();
        let _ = ok(api.import_tally_with(&export(SUPPLY_TAGS), "Test Traders", &token));
        let before = only_voucher(&api);
        if locked {
            ok(api.execute(Command::LockPeriod(date!(2026 - 10 - 31))));
        }
        let summary = ok(api.repull_tally_with(&export(&named), "Test Traders", &token));
        let after = only_voucher(&api);
        if locked {
            assert_eq!(after, before);
            assert!(
                summary.warnings.iter().any(|w| w.contains("locked")),
                "{:?}",
                summary.warnings
            );
        } else {
            assert_eq!(
                after.rare.extra.get("PARTYGSTIN").map(String::as_str),
                Some("27RSTUV3456W1Z1")
            );
        }
    }
}

// Round s110, derived: a customer whose ledger has a GSTIN. A voucher pulled before the pull asked
// for the voucher's own GSTIN stays as it is when that is the ledger's, and gets it when it is
// another, because the return names the voucher by it; the import names it too.
#[test]
fn a_pull_again_brings_only_a_gstin_the_ledger_does_not_have() {
    let own = format!(
        "29FGHIJ5678K1Z{}",
        gstin_check_character("29FGHIJ5678K1Z").unwrap()
    );
    let other = format!(
        "27RSTUV3456W1Z{}",
        gstin_check_character("27RSTUV3456W1Z").unwrap()
    );
    let ledger = format!(
        "<LEDGER NAME=\"Reg Buyer\" RESERVEDNAME=\"\"><GUID>l-reg</GUID><ALTERID>5</ALTERID>\
         <NAME>Reg Buyer</NAME><PARENT>Sundry Debtors</PARENT><OPENINGBALANCE>0</OPENINGBALANCE>\
         <LEDSTATENAME>Karnataka</LEDSTATENAME><COUNTRYNAME>India</COUNTRYNAME>\
         <GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE><PARTYGSTIN>{own}</PARTYGSTIN></LEDGER>"
    );
    let export = |tags: &str| {
        let voucher = pulled_sale(tags).replace("Ka Buyer", "Reg Buyer");
        FakeWith(Fake { voucher }, ledger.clone())
    };
    for (given, kept) in [(&own, None), (&other, Some(other.as_str()))] {
        let dir = tempfile::tempdir().unwrap();
        let mut api =
            Api::create(&dir.path().join("p.ledgerly"), &company(false), clock()).unwrap();
        let token = CancelToken::new();
        let _ = ok(api.import_tally_with(&export(SUPPLY_TAGS), "Test Traders", &token));
        let before = only_voucher(&api);
        let tags = format!("{SUPPLY_TAGS}<PARTYGSTIN>{given}</PARTYGSTIN>");
        let summary = ok(api.repull_tally_with(&export(&tags), "Test Traders", &token));
        let after = only_voucher(&api);
        assert_eq!(after.rare.extra.get("PARTYGSTIN").map(String::as_str), kept);
        let named = summary
            .warnings
            .iter()
            .any(|w| w.contains("SI-7") && w.contains(&other));
        assert_eq!(named, kept.is_some(), "{:?}", summary.warnings);
        if kept.is_none() {
            assert_eq!(after, before);
        }
    }
}
