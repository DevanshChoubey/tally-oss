//! S78: an imported duty ledger keeps its type (head and rate).
//!
//! Sources, read 2026-12-20. The Ledger storage names `TaxType` and `GSTDutyHead` are rows 96 and
//! 97 of <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>. The values:
//! github.com/ComplyEaze/bridge, `docs/tally/TALLY_PROTOCOL_REFERENCE_READS_AND_DATES.md`
//! section 8.3 (captured from TallyPrime 7.1: `CGST`, `IGST`, `State Tax`, `SGST/UTGST`,
//! `UT Tax`, `Cess`, qualified by `TAXTYPE` `GST`); github.com/Accounting-Companion/TallyConnector,
//! `CommonENums.cs` (older labels `Central Tax`, `Integrated Tax`, `State Tax`); and
//! github.com/odoomates/odooapps, `om_tally_base/data/sample/tally_masters.xml` (ledger samples
//! with `RATEOFTAXCALCULATION` 9 on a CGST ledger and 0 on a TDS ledger). Nothing here is
//! `observed` by this project; every file is a hand-made fixture and each expected value is
//! `derived` from the tag and value in the file, with the company's State for `SGST/UTGST`
//! (`StateCode::is_utgst_territory`: Chandigarh, code 4, is a union territory without a
//! legislature; Karnataka, code 29, is a State).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};

use ledgerly_api::{Api, ApiError, Command, FileImportSummary, MasterBehaviour, XmlImport};
use ledgerly_core::{
    Clock, CompanyId, Decimal, GroupId, LedgerId, Outcome, Paise, Rate, SignedAmount, StateCode,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Books, Company, EntityKind, Features, Ledger, NegativeStockPolicy, ReservedGroup,
    TaxDetails, TaxLedgerKind,
};
use time::OffsetDateTime;
use time::macros::date;

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

fn company(state: u8) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(state).unwrap(),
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

fn setup(state: u8, file: &str) -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let api = ok(Api::create_company(
        &dir.path().join(file),
        &company(state),
        clock(),
    ));
    (dir, api)
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

fn ledger(b: &Books, name: &str) -> Ledger {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no ledger {name}"))
        .clone()
}

fn envelope(messages: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters\
         </REPORTNAME></REQUESTDESC><REQUESTDATA><TALLYMESSAGE xmlns:UDF=\"TallyUDF\">{messages}\
         </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
    )
}

fn import_file(
    api: &mut Api,
    dir: &Path,
    behaviour: MasterBehaviour,
    body: &str,
) -> FileImportSummary {
    let path: PathBuf = dir.join("masters.xml");
    std::fs::write(&path, envelope(body)).unwrap();
    ok(api.import_tally_xml_file(XmlImport::Masters(behaviour), &path))
}

/// A duty ledger of the file with the tags given as written (`tags` is raw XML).
fn duty(name: &str, tags: &str) -> String {
    format!(
        "<LEDGER Action=\"Create\"><NAME>{name}</NAME><PARENT>Duties &amp; Taxes</PARENT>{tags}\
         </LEDGER>"
    )
}

fn tags(tax_type: &str, head: &str, rate: &str) -> String {
    format!(
        "<TAXTYPE>{tax_type}</TAXTYPE><GSTDUTYHEAD>{head}</GSTDUTYHEAD>\
         <RATEOFTAXCALCULATION>{rate}</RATEOFTAXCALCULATION>"
    )
}

fn notes(s: &FileImportSummary, name: &str) -> Vec<String> {
    let object = format!("ledger '{name}'");
    s.warnings
        .iter()
        .filter(|n| n.object == object)
        .map(|n| n.note.clone())
        .collect()
}

fn tax_of(api: &Api, name: &str) -> Option<TaxDetails> {
    ledger(&books(api), name).tax
}

fn details(kind: TaxLedgerKind, rate: Option<i64>) -> Option<TaxDetails> {
    Some(TaxDetails {
        kind,
        rate_percent: rate.map(|r| Rate(Decimal::from(r))),
    })
}

#[test]
fn each_head_in_each_spelling_is_imported_with_its_rate() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    // derived: each row is the value in the file mapped as the sources read it; the rate is the
    // number in RATEOFTAXCALCULATION, and 0 is no fixed rate.
    let rows = [
        ("A CGST", "CGST", "9", TaxLedgerKind::Cgst, Some(9)),
        (
            "B Central",
            "Central Tax",
            "9",
            TaxLedgerKind::Cgst,
            Some(9),
        ),
        ("C IGST", "IGST", "18", TaxLedgerKind::Igst, Some(18)),
        (
            "D Integrated",
            "Integrated Tax",
            "18",
            TaxLedgerKind::Igst,
            Some(18),
        ),
        ("E State", "State Tax", "9", TaxLedgerKind::Sgst, Some(9)),
        ("F UT", "UT Tax", "9", TaxLedgerKind::Utgst, Some(9)),
        ("G Cess", "Cess", "0", TaxLedgerKind::Cess, None),
        ("H Both", "SGST/UTGST", "9", TaxLedgerKind::Sgst, Some(9)),
    ];
    let body: String = rows
        .iter()
        .map(|(name, head, rate, _, _)| duty(name, &tags("GST", head, rate)))
        .collect();
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &body,
    );
    assert_eq!((s.created, s.errors), (8, 0), "{s}");
    for (name, _, _, kind, rate) in rows {
        assert_eq!(tax_of(&api, name), details(kind, rate), "{name}");
        assert_eq!(notes(&s, name), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn state_and_union_territory_tax_follows_the_companys_state() {
    // derived: Chandigarh (code 4) is a union territory without a legislature, so the one ledger
    // `SGST/UTGST` names UTGST there.
    let (dir, mut api) = setup(4, "ut.ledgerly");
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty("Output UT", &tags("GST", "SGST/UTGST", "9")),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(
        tax_of(&api, "Output UT"),
        details(TaxLedgerKind::Utgst, Some(9))
    );
}

#[test]
fn an_unknown_value_leaves_the_ledger_plain_and_is_named() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty("Output Odd", &tags("GST", "Weird Tax", "9")),
    );
    // derived: no source lists "Weird Tax", so it is not mapped.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(tax_of(&api, "Output Odd"), None);
    let n = notes(&s, "Output Odd");
    assert!(n.iter().any(|t| t.contains("'Weird Tax'")), "{n:?}");
}

#[test]
fn a_head_whose_type_disagrees_stays_plain() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty("Output Mixed", &tags("Others", "CGST", "9")),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(tax_of(&api, "Output Mixed"), None);
    let n = notes(&s, "Output Mixed");
    assert!(n.iter().any(|t| t.contains("disagree")), "{n:?}");
}

#[test]
fn a_tds_ledger_stays_plain_with_a_note_on_its_role() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty(
            "TDS Payable",
            "<TAXTYPE>TDS</TAXTYPE><GSTDUTYHEAD/><RATEOFTAXCALCULATION>0</RATEOFTAXCALCULATION>",
        ),
    );
    // derived: a TDS ledger also needs its nature and role, which TaxDetails does not hold.
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(tax_of(&api, "TDS Payable"), None);
    let n = notes(&s, "TDS Payable");
    assert!(n.iter().any(|t| t.contains("role")), "{n:?}");
}

#[test]
fn a_rate_that_is_not_a_number_is_noted_and_the_head_still_imported() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty("Output Bad Rate", &tags("GST", "CGST", "nine")),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(
        tax_of(&api, "Output Bad Rate"),
        details(TaxLedgerKind::Cgst, None)
    );
    let n = notes(&s, "Output Bad Rate");
    assert!(n.iter().any(|t| t.contains("'nine'")), "{n:?}");
}

#[test]
fn a_file_with_none_of_the_tags_imports_a_plain_ledger_without_a_type_note() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &duty("Output Plain", ""),
    );
    assert_eq!((s.created, s.errors), (1, 0), "{s}");
    assert_eq!(tax_of(&api, "Output Plain"), None);
    assert_eq!(notes(&s, "Output Plain"), Vec::<String>::new());
}

#[test]
fn an_existing_ledger_takes_a_type_it_lacks_and_keeps_one_it_has() {
    let (dir, mut api) = setup(29, "a.ledgerly");
    import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::IgnoreDuplicates,
        &format!(
            "{}{}",
            duty("Input CGST", ""),
            duty("Input IGST", &tags("GST", "IGST", "18"))
        ),
    );
    let s = import_file(
        &mut api,
        dir.path(),
        MasterBehaviour::ModifyWithNewData,
        &format!(
            "{}{}",
            duty("Input CGST", &tags("GST", "CGST", "9")),
            duty("Input IGST", &tags("GST", "CGST", "9"))
        ),
    );
    assert_eq!(s.errors, 0, "{s}");
    // derived: ours had no type, so the file's is set; ours was IGST 18, so it is kept and the
    // difference is named.
    assert_eq!(
        tax_of(&api, "Input CGST"),
        details(TaxLedgerKind::Cgst, Some(9))
    );
    assert_eq!(
        tax_of(&api, "Input IGST"),
        details(TaxLedgerKind::Igst, Some(18))
    );
    let n = notes(&s, "Input IGST");
    assert!(n.iter().any(|t| t.contains("differs")), "{n:?}");
}

#[test]
fn an_exported_duty_ledger_reads_back_as_the_same_ledger() {
    let (dir, mut a) = setup(29, "a.ledgerly");
    let group: GroupId = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::DutiesAndTaxes))
        .unwrap()
        .id;
    let kinds = [
        ("Out CGST", TaxLedgerKind::Cgst, Some(9)),
        ("Out SGST", TaxLedgerKind::Sgst, Some(9)),
        ("Out UTGST", TaxLedgerKind::Utgst, Some(9)),
        ("Out IGST", TaxLedgerKind::Igst, Some(18)),
        ("Out Cess", TaxLedgerKind::Cess, None),
    ];
    for (i, (name, kind, rate)) in kinds.into_iter().enumerate() {
        let id = LedgerId(200 + u64::try_from(i).unwrap());
        ok(a.execute(Command::CreateLedger(Ledger {
            ineligible_itc: None,
            id,
            name: name.to_owned(),
            aliases: Vec::new(),
            group: Some(group),
            opening: SignedAmount::dr(Paise::ZERO),
            bill_wise: None,
            cost_centres_applicable: false,
            party: None,
            bank: None,
            tax: details(kind, rate),
            gst: None,
            reserved: None,
            tally: None,
        })));
    }
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    let summary = ok(a.export_tally_xml(&out));
    assert_eq!(summary.left_out, Vec::new());
    let mut b = ok(Api::create_company(
        &dir.path().join("b.ledgerly"),
        &company(29),
        clock(),
    ));
    let imported = ok(b.import_tally_xml_file(
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &summary.masters_path,
    ));
    assert_eq!(imported.errors, 0, "{:?}", imported.exceptions);
    // derived: the export writes the head and rate of each ledger and the import reads them back.
    for (name, kind, rate) in kinds {
        assert_eq!(tax_of(&b, name), details(kind, rate), "{name}");
    }
}
