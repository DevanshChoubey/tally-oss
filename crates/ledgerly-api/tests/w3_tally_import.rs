//! Card W3 tests: importing a Tally company into a company file through the facade (spec 6.7).
//!
//! Provenance. Every Tally export here is a fictional, hand-built fixture served by a fake
//! transport; none was captured from TallyPrime, so nothing is `observed`. Expected values are
//! `derived`: the amounts in each fixture voucher, added by hand. Paise: Rs 1,000 is `100_000`.
//! The trial balance is read through the report engine, as the W1 tests do.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::cell::Cell;
use std::path::PathBuf;

use ledgerly_api::{
    Api, ApiError, Command, ImportSummary, MASTER_PARTS, PartCount, PullCounts, PullWatch,
    TallyCompanies,
};
use ledgerly_core::{
    CancelToken, Clock, CompanyId, Date, Outcome, Paise, Period, SignedAmount, StateCode,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{
    Address, Company, EntityKind, Features, Ledger, NegativeStockPolicy, Scenario,
};
use ledgerly_reports::{
    Cell as ReportCell, ColumnSpec, Detail, Report, ReportFilter, ReportKind, ReportParams,
};
use ledgerly_tally_bridge::import::ImportError;
use ledgerly_tally_bridge::pull::PullError;
use ledgerly_tally_bridge::{TallyTransport, TransportError};
use time::OffsetDateTime;
use time::macros::date;

/// The clock for the tests: 21 November 2026, so the import period ends 31 March 2027.
fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::new_utc(
        date!(2026 - 11 - 21),
        time::Time::MIDNIGHT,
    ))
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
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

/// A new company file, seeded as `Api::create` does, with the clock above.
fn setup() -> (tempfile::TempDir, PathBuf, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let api = Api::create(&path, &company(), clock()).unwrap();
    (dir, path, api)
}

/// Wraps collection children in a Tally response envelope.
fn wrap(inner: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA>\
         <COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

/// The text between `<tag>` and `</tag>` in `text`.
fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(format!("<{tag}>").as_str())?;
    let (value, _) = rest.split_once(format!("</{tag}>").as_str())?;
    Some(value)
}

/// A journal voucher. Each entry is (ledger, `Yes` for a debit or `No` for a credit, amount in
/// Tally's signed text: negative for a debit).
fn journal(guid: &str, yyyymmdd: &str, number: &str, entries: &[(&str, &str, &str)]) -> String {
    let lines = entries
        .iter()
        .map(|(ledger, positive, amount)| {
            format!(
                "<ALLLEDGERENTRIES.LIST><LEDGERNAME>{ledger}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{positive}</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT>\
                 </ALLLEDGERENTRIES.LIST>"
            )
        })
        .collect::<Vec<String>>()
        .concat();
    format!(
        "<VOUCHER VCHTYPE=\"Journal\" ACTION=\"Create\"><GUID>{guid}</GUID><ALTERID>9</ALTERID>\
         <DATE>{yyyymmdd}</DATE><VOUCHERTYPENAME>Journal</VOUCHERTYPENAME>\
         <VOUCHERNUMBER>{number}</VOUCHERNUMBER>{lines}<ISCANCELLED>No</ISCANCELLED>\
         <ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE>\
         </VOUCHER>"
    )
}

/// A fake Tally: masters are served by collection id, vouchers by the requested date window.
struct FakeTally {
    masters: Vec<(&'static str, String)>,
    vouchers: Vec<(&'static str, String)>,
    requests: Cell<usize>,
}

impl FakeTally {
    /// Groups `Current Assets` and `Cash-in-Hand`, ledgers Cash, Rent and Capital, the Journal
    /// voucher type, and two Journal vouchers.
    ///
    /// Hand derivation of the trial balance at 31 March 2027:
    /// - v-1, 10 April 2026: Dr Rent 1,000.00, Cr Cash 1,000.00.
    /// - v-2, 15 June 2026: Dr Cash 500.00, Cr Capital 500.00.
    /// - Rent: Dr 1,000.00 = 100,000 paise.
    /// - Cash: Cr 1,000.00 less Dr 500.00 = Cr 500.00 = 50,000 paise.
    /// - Capital: Cr 500.00 = 50,000 paise.
    /// - Totals: Dr 100,000 and Cr 100,000 (Cash 50,000 plus Capital 50,000).
    fn standard() -> Self {
        let groups = "<GROUP NAME=\"Current Assets\"><GUID>g-ca</GUID><ALTERID>1</ALTERID>\
                      <NAME>Current Assets</NAME></GROUP>\
                      <GROUP NAME=\"Cash-in-Hand\"><GUID>g-cih</GUID><ALTERID>2</ALTERID>\
                      <NAME>Cash-in-Hand</NAME><PARENT>Current Assets</PARENT></GROUP>";
        let ledgers = [
            ("Cash", "Cash-in-Hand", "l-cash"),
            ("Rent", "Indirect Expenses", "l-rent"),
            ("Capital", "Capital Account", "l-capital"),
        ]
        .iter()
        .map(|(name, parent, guid)| {
            format!(
                "<LEDGER NAME=\"{name}\"><GUID>{guid}</GUID><ALTERID>3</ALTERID>\
                 <NAME>{name}</NAME><PARENT>{parent}</PARENT>\
                 <OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>"
            )
        })
        .collect::<Vec<String>>()
        .concat();
        let voucher_types = "<VOUCHERTYPE NAME=\"Journal\"><GUID>vt-journal</GUID>\
                             <ALTERID>4</ALTERID><NAME>Journal</NAME></VOUCHERTYPE>";
        FakeTally {
            masters: vec![
                ("LedgerlyGroups", groups.to_owned()),
                ("LedgerlyLedgers", ledgers),
                ("LedgerlyVoucherTypes", voucher_types.to_owned()),
            ],
            vouchers: vec![
                (
                    "20260410",
                    journal(
                        "v-1",
                        "20260410",
                        "J-1",
                        &[("Rent", "Yes", "-1000.00"), ("Cash", "No", "1000.00")],
                    ),
                ),
                (
                    "20260615",
                    journal(
                        "v-2",
                        "20260615",
                        "J-2",
                        &[("Cash", "Yes", "-500.00"), ("Capital", "No", "500.00")],
                    ),
                ),
            ],
            requests: Cell::new(0),
        }
    }

    fn request_count(&self) -> usize {
        self.requests.get()
    }
}

impl TallyTransport for FakeTally {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        self.requests.set(self.requests.get() + 1);
        if let (Some(from), Some(to)) = (
            between(xml_request, "SVFROMDATE"),
            between(xml_request, "SVTODATE"),
        ) {
            let body: String = self
                .vouchers
                .iter()
                .filter(|(day, _)| *day >= from && *day <= to)
                .map(|(_, xml)| xml.as_str())
                .collect();
            return Ok(wrap(&body));
        }
        let body = self
            .masters
            .iter()
            .find(|(id, _)| xml_request.contains(&format!("<ID>{id}</ID>")))
            .map_or_else(String::new, |(_, xml)| xml.clone());
        Ok(wrap(&body))
    }
}

/// Tally is not running on port 9000.
struct Down;

impl TallyTransport for Down {
    fn post(&self, _xml_request: &str) -> Result<String, TransportError> {
        Err(TransportError::TallyNotRunning { port: 9000 })
    }
}

fn params(kind: ReportKind, as_of: Date) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of,
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn trial_balance(api: &Api) -> Report {
    api.report(&params(ReportKind::TrialBalance, date!(2027 - 03 - 31)))
        .unwrap()
        .value()
        .unwrap()
}

fn row_cells(report: &Report, label: &str) -> Option<Vec<ReportCell>> {
    report
        .rows
        .iter()
        .find(|row| row.label == label)
        .map(|row| row.cells.clone())
}

/// The summary of an import that must have gone through.
fn committed(out: Result<Outcome<ImportSummary>, ApiError>) -> ImportSummary {
    match out {
        Ok(Outcome::Value(summary)) => summary,
        other => panic!("expected a committed import, got {other:?}"),
    }
}

#[test]
fn import_into_an_empty_company_matches_the_hand_trial_balance() {
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    let summary = committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));

    // provenance: derived — 2 group alterations, 3 ledger creations, 1 voucher type alteration
    // and 2 voucher postings: 8 events.
    assert_eq!(summary.events, 8);
    assert_eq!(summary.masters.get("ledger"), Some(&3));
    assert_eq!(summary.vouchers.get("Journal"), Some(&2));
    assert_eq!(summary.period.from(), date!(2026 - 04 - 01));
    assert_eq!(summary.period.to(), date!(2027 - 03 - 31));
    assert!(summary.to_string().contains("2 Journal voucher(s)"));

    // provenance: derived — the hand trial balance in FakeTally::standard.
    let tb = trial_balance(&api);
    assert_eq!(
        row_cells(&tb, "Rent"),
        Some(vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Empty
        ])
    );
    assert_eq!(
        row_cells(&tb, "Cash"),
        Some(vec![
            ReportCell::Empty,
            ReportCell::Amount(SignedAmount::cr(Paise::new(50_000)))
        ])
    );
    assert_eq!(
        row_cells(&tb, "Capital"),
        Some(vec![
            ReportCell::Empty,
            ReportCell::Amount(SignedAmount::cr(Paise::new(50_000)))
        ])
    );
    assert_eq!(
        tb.totals,
        vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Amount(SignedAmount::cr(Paise::new(100_000)))
        ]
    );
}

#[test]
fn a_second_import_into_the_same_company_is_refused_and_changes_nothing() {
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    let before = trial_balance(&api);
    let requests_before = tally.request_count();

    let second = api
        .import_tally_with(&tally, "Test Traders", &CancelToken::new())
        .unwrap();
    assert!(matches!(second, Outcome::Unsupported(_)), "{second:?}");
    // provenance: derived — the company holds data, so Tally is not contacted at all.
    assert_eq!(tally.request_count(), requests_before);
    assert_eq!(trial_balance(&api), before);
}

#[test]
fn a_company_with_a_ledger_is_refused_before_tally_is_contacted() {
    let (_dir, _path, mut api) = setup();
    let group = reserved_groups()
        .into_iter()
        .find(|g| g.name == "Cash-in-Hand")
        .unwrap()
        .id;
    let cash = Ledger {
        ineligible_itc: None,
        id: ledgerly_core::LedgerId(1),
        name: "Cash".to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: None,
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    };
    api.execute(Command::CreateLedger(cash)).unwrap();

    let tally = FakeTally::standard();
    let out = api
        .import_tally_with(&tally, "Test Traders", &CancelToken::new())
        .unwrap();
    assert!(matches!(out, Outcome::Unsupported(_)), "{out:?}");
    // provenance: derived — the refusal is decided on the company's books, before any pull.
    assert_eq!(tally.request_count(), 0);
}

#[test]
fn a_voucher_with_an_unknown_effect_on_stock_is_left_out_and_the_rest_comes_in() {
    let (_dir, _path, mut api) = setup();
    let mut tally = FakeTally::standard();
    let with_stock = "<VOUCHER VCHTYPE=\"Journal\" ACTION=\"Create\"><GUID>v-stock</GUID>\
         <ALTERID>9</ALTERID><DATE>20260410</DATE>\
         <VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><VOUCHERNUMBER>J-9</VOUCHERNUMBER>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Widget</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>100.00</AMOUNT>\
         </ALLINVENTORYENTRIES.LIST><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
         <ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE></VOUCHER>";
    tally.vouchers.push(("20260410", with_stock.to_owned()));

    let summary = committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    // provenance: derived — a journal moves no stock, so what its item does is not known: it is
    // left out by name (round s111; the whole import was refused before), and the ledger postings
    // of the fixture's other vouchers are committed.
    assert_eq!(summary.left_out.len(), 1, "{summary}");
    assert_eq!(
        summary.left_out[0].object(),
        "Journal voucher J-9 dated 2026-04-10"
    );
    assert!(
        summary
            .to_string()
            .starts_with("NOT COMPLETE: 1 voucher(s)"),
        "{summary}"
    );
    let tb = trial_balance(&api);
    assert!(row_cells(&tb, "Rent").is_some());
    assert!(row_cells(&tb, "Cash").is_some());
}

#[test]
fn a_cancelled_import_commits_nothing() {
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    let cancel = CancelToken::new();
    cancel.cancel();
    match api.import_tally_with(&tally, "Test Traders", &cancel) {
        Err(ApiError::Import(ImportError::Pull(PullError::Cancelled { .. }))) => {}
        other => panic!("expected a cancelled pull, got {other:?}"),
    }
    assert_eq!(row_cells(&trial_balance(&api), "Rent"), None);
}

#[test]
fn tally_not_running_is_reported_and_nothing_is_committed() {
    let (_dir, _path, mut api) = setup();
    match api.import_tally_with(&Down, "Test Traders", &CancelToken::new()) {
        Err(ApiError::Import(ImportError::Pull(PullError::Transport(
            TransportError::TallyNotRunning { port: 9000 },
        )))) => {}
        other => panic!("expected Tally not running on port 9000, got {other:?}"),
    }
    assert_eq!(row_cells(&trial_balance(&api), "Rent"), None);
}

#[test]
fn raw_tally_responses_are_kept_beside_the_company_file() {
    let (dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    // The folder is named after the company file with `.tally-capture` appended.
    let capture = dir.path().join("company.ledgerly.tally-capture");
    assert!(capture.join("manifest.tsv").is_file());
    assert!(capture.join("masters-02-ledgers.xml").is_file());
}

#[test]
fn the_summary_names_the_company_and_lists_warnings() {
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    let summary = committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    assert_eq!(summary.company, "Test Traders");
    // The voucher type numbering is not imported, and the summary says so.
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("numbering settings are not imported")),
        "{:?}",
        summary.warnings
    );
    assert!(summary.to_string().contains("Test Traders"));
}

#[test]
fn a_new_company_with_its_predefined_cash_takes_the_import() {
    // provenance: derived. A company made as the setup screen makes it has the predefined Cash
    // ledger (TallyPrime help, "Ledgers in TallyPrime", read 2026-11-27) and nothing else, so it
    // is still a new company to import into. The other program's export carries its own Cash
    // under Cash-in-Hand, which takes the predefined one's place: one Cash, the same hand trial
    // balance as `import_into_an_empty_company_matches_the_hand_trial_balance`.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wizard.ledgerly");
    let mut api = new_company(&path, &company(), clock());
    let tally = FakeTally::standard();
    committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let cash: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.name == "Cash")
        .collect();
    assert_eq!(cash.len(), 1, "{cash:?}");
    assert_eq!(cash[0].reserved, Some(ledgerly_model::ReservedLedger::Cash));
    let tb = trial_balance(&api);
    assert_eq!(
        row_cells(&tb, "Cash"),
        Some(vec![
            ReportCell::Empty,
            ReportCell::Amount(SignedAmount::cr(Paise::new(50_000)))
        ])
    );
    assert_eq!(
        tb.totals,
        vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Amount(SignedAmount::cr(Paise::new(100_000)))
        ]
    );
}

#[test]
fn a_new_company_keeps_its_profit_and_loss_ledger_through_the_import() {
    // provenance: derived. Profit & Loss A/c is a predefined ledger that "cannot be deleted"
    // (https://help.tallysolutions.com/ledgers-and-groups-in-tallyprime/, read 2026-11-27), so a
    // company made as the setup screen makes it still has exactly one after a whole-company
    // import, under Primary, with an id no imported ledger uses. The hand trial balance is the
    // same: the ledger has no balance, so it is not listed.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wizard.ledgerly");
    let mut api = new_company(&path, &company(), clock());
    let tally = FakeTally::standard();
    committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let pl: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.reserved == Some(ledgerly_model::ReservedLedger::ProfitAndLoss))
        .collect();
    assert_eq!(pl.len(), 1, "{:?}", books.masters.ledgers);
    assert_eq!(pl[0].name, "Profit & Loss A/c");
    assert_eq!(pl[0].group, None);
    assert_eq!(
        books.masters.ledgers.len(),
        4,
        "Cash, Rent, Capital and Profit & Loss A/c"
    );
    let tb = trial_balance(&api);
    assert_eq!(row_cells(&tb, "Profit & Loss A/c"), None);
    assert_eq!(
        tb.totals,
        vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Amount(SignedAmount::cr(Paise::new(100_000)))
        ]
    );
}

#[test]
fn an_export_with_its_profit_and_loss_ledger_and_a_journal_to_it_keeps_one() {
    // provenance: derived. The other program's predefined Profit & Loss A/c sits under Primary and
    // takes adjustment journals
    // (https://help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/,
    // read 2026-11-27). The export's own takes the place of the new company's, so there is one.
    // Hand trial balance: the standard one (Dr 100,000, Cr 100,000 paise) plus v-3, 1 August 2026,
    // Dr Profit & Loss A/c 200.00, Cr Capital 200.00: Profit & Loss A/c Dr 20,000 paise, Capital
    // Cr 70,000, totals Dr 120,000 and Cr 120,000.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wizard.ledgerly");
    let mut api = new_company(&path, &company(), clock());
    let mut tally = FakeTally::standard();
    for (id, xml) in &mut tally.masters {
        if *id == "LedgerlyLedgers" {
            xml.push_str(
                "<LEDGER NAME=\"Profit &amp; Loss A/c\"><GUID>l-pl</GUID><ALTERID>3</ALTERID>\
                 <NAME>Profit &amp; Loss A/c</NAME><PARENT>&#4; Primary</PARENT>\
                 <OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>",
            );
        }
    }
    tally.vouchers.push((
        "20260801",
        journal(
            "v-3",
            "20260801",
            "J-3",
            &[
                ("Profit &amp; Loss A/c", "Yes", "-200.00"),
                ("Capital", "No", "200.00"),
            ],
        ),
    ));
    committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let pl: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.reserved == Some(ledgerly_model::ReservedLedger::ProfitAndLoss))
        .collect();
    assert_eq!(pl.len(), 1, "{:?}", books.masters.ledgers);
    assert_eq!(pl[0].group, None);
    assert_eq!(pl[0].tally.as_ref().map(|t| t.guid.as_str()), Some("l-pl"));
    let tb = trial_balance(&api);
    assert_eq!(
        row_cells(&tb, "Profit & Loss A/c"),
        Some(vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(20_000))),
            ReportCell::Empty
        ])
    );
    assert_eq!(
        tb.totals,
        vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(120_000))),
            ReportCell::Amount(SignedAmount::cr(Paise::new(120_000)))
        ]
    );
}

/// A company made as the setup screen makes it.
fn new_company(path: &std::path::Path, company: &Company, clock: Clock) -> Api {
    match Api::create_company(path, company, clock).unwrap() {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_company_whose_seed_types_were_stored_before_round_s37_still_takes_an_import() {
    // derived: a seed voucher type written before round s37 has no Renumber field and reads
    // Retain, while today's seeds start at Renumber; such a company is still untouched, so the
    // import into it goes ahead as into a new one (8 events, as above).
    let (_dir, _path, mut api) = setup();
    let types: Vec<ledgerly_model::VoucherType> = api
        .books()
        .unwrap()
        .value()
        .unwrap()
        .masters
        .voucher_types
        .values()
        .cloned()
        .collect();
    for mut t in types {
        if t.renumber == ledgerly_model::Renumbering::Renumber {
            t.renumber = ledgerly_model::Renumbering::Retain;
            let _altered = api.execute(Command::AlterVoucherType(t)).unwrap();
        }
    }
    let tally = FakeTally::standard();
    let summary = committed(api.import_tally_with(&tally, "Test Traders", &CancelToken::new()));
    assert_eq!(summary.events, 8);
}

// ---- round s46: the step-by-step import's map step reads and maps without writing ----

fn prepared(
    out: Result<Outcome<ledgerly_api::PreparedImport>, ApiError>,
) -> ledgerly_api::PreparedImport {
    match out.unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn a_prepared_import_writes_nothing_until_it_is_committed() {
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    let p = prepared(api.prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new()));
    // provenance: derived, as in import_into_an_empty_company_matches_the_hand_trial_balance.
    let preview = p.preview();
    assert_eq!(preview.events, 8);
    assert_eq!(preview.masters.get("ledger"), Some(&3));
    assert_eq!(preview.vouchers.get("Journal"), Some(&2));
    assert!(!preview.pulled_again);
    assert_eq!(row_cells(&trial_balance(&api), "Rent"), None);
    let summary = committed(api.commit_prepared_import(p));
    assert_eq!(summary.events, 8);
    assert_eq!(
        row_cells(&trial_balance(&api), "Rent"),
        Some(vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Empty
        ])
    );
}

#[test]
fn a_prepared_import_is_refused_when_the_books_changed_before_its_commit() {
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    let first =
        prepared(api.prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new()));
    let second =
        prepared(api.prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new()));
    committed(api.commit_prepared_import(first));
    let out = api.commit_prepared_import(second);
    assert!(matches!(out, Ok(Outcome::Unsupported(_))), "{out:?}");
    // provenance: derived: only the first commit's Rent, Dr 1,000.00.
    assert_eq!(
        row_cells(&trial_balance(&api), "Rent"),
        Some(vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Empty
        ])
    );
}

#[test]
fn a_voucher_left_out_is_known_at_the_map_step_before_anything_is_written() {
    let (_dir, _path, mut api) = setup();
    let mut tally = FakeTally::standard();
    let with_stock = "<VOUCHER VCHTYPE=\"Journal\" ACTION=\"Create\"><GUID>v-stock</GUID>\
         <ALTERID>9</ALTERID><DATE>20260410</DATE>\
         <VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><VOUCHERNUMBER>J-9</VOUCHERNUMBER>\
         <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Widget</STOCKITEMNAME>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>100.00</AMOUNT>\
         </ALLINVENTORYENTRIES.LIST><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
         <ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE></VOUCHER>";
    tally.vouchers.push(("20260410", with_stock.to_owned()));
    let out = api
        .prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new())
        .unwrap();
    let Outcome::Value(prepared) = out else {
        panic!("expected a prepared import, got {out:?}");
    };
    assert_eq!(prepared.preview().left_out.len(), 1);
    assert_eq!(row_cells(&trial_balance(&api), "Cash"), None);
}

/// Round s47: the counts the standard fake's read holds, by master part. derived from
/// `FakeTally::standard`: 2 groups, 3 ledgers, 1 voucher type and no other master.
fn standard_parts() -> Vec<PartCount> {
    MASTER_PARTS
        .iter()
        .map(|part| {
            let n = match *part {
                "Groups" => 2,
                "Ledgers" => 3,
                "Voucher types" => 1,
                _ => 0,
            };
            PartCount {
                part,
                read: n,
                warnings: 0,
            }
        })
        .collect()
}

#[test]
fn a_watched_read_counts_what_it_read_and_writes_nothing() {
    // Round s47. provenance: derived — the period is 1 April 2026 to 31 March 2027 (365 days);
    // the default 31-day windows give 11 * 31 = 341 days (to 7 March) and a 12th of 24 days, so
    // 12 windows through 31 March 2027, holding the fake's 2 vouchers; then the check for
    // vouchers outside the period.
    let (_dir, _path, mut api) = setup();
    let tally = FakeTally::standard();
    let watch = PullWatch::new();
    let p = prepared(api.prepare_tally_import_watched(
        &tally,
        "Test Traders",
        &CancelToken::new(),
        &watch,
    ));
    assert_eq!(
        watch.counts(),
        PullCounts {
            masters: standard_parts(),
            windows: 12,
            vouchers: 2,
            through: Some(date!(2027 - 03 - 31)),
            vouchers_done: true,
            outside_checked: true,
        }
    );
    assert_eq!(p.preview().vouchers.get("Journal"), Some(&2));
    assert_eq!(row_cells(&trial_balance(&api), "Rent"), None);
}

/// A transport that cancels `token` once its `n`th request is answered.
struct CancelOn {
    inner: FakeTally,
    n: usize,
    token: CancelToken,
}

impl TallyTransport for CancelOn {
    fn post(&self, xml_request: &str) -> Result<String, TransportError> {
        let out = self.inner.post(xml_request);
        if self.inner.request_count() == self.n {
            self.token.cancel();
        }
        out
    }
}

#[test]
fn a_cancelled_read_says_cancelled_keeps_its_counts_and_writes_nothing() {
    // Round s47. provenance: derived — 10 master requests, then the windows 1 April to 1 May
    // (v-1, 10 April) and 2 May to 1 June (none); the token is cancelled when the 12th request
    // is answered, so the read stops before the 13th with 2 windows and 1 voucher through
    // 1 June 2026.
    let (_dir, _path, mut api) = setup();
    let token = CancelToken::new();
    let tally = CancelOn {
        inner: FakeTally::standard(),
        n: 12,
        token: token.clone(),
    };
    let watch = PullWatch::new();
    let out = api.prepare_tally_import_watched(&tally, "Test Traders", &token, &watch);
    match out {
        Err(e) => assert!(e.is_cancelled_import(), "{e:?}"),
        Ok(other) => panic!("expected a cancelled read, got {other:?}"),
    }
    assert_eq!(tally.inner.request_count(), 12);
    assert_eq!(
        watch.counts(),
        PullCounts {
            masters: standard_parts(),
            windows: 2,
            vouchers: 1,
            through: Some(date!(2026 - 06 - 01)),
            vouchers_done: false,
            outside_checked: false,
        }
    );
    assert_eq!(row_cells(&trial_balance(&api), "Rent"), None);
}

#[test]
fn only_a_cancel_is_a_cancelled_import() {
    // Round s47: a read that fails for another reason is not shown as a cancel.
    let (_dir, _path, mut api) = setup();
    let err = api
        .prepare_tally_import_watched(
            &Down,
            "Test Traders",
            &CancelToken::new(),
            &PullWatch::new(),
        )
        .unwrap_err();
    assert!(!err.is_cancelled_import(), "{err:?}");
}

// ---- Round s47: step by step from an exported file (spec 6.7 step 5) ----

/// The standard fake's company written as one exported file in the import form (`TALLYMESSAGE`
/// children, the shape of <https://help.tallysolutions.com/sample-xml/>, read 2026-11-27).
fn standard_export(dir: &std::path::Path) -> PathBuf {
    let tally = FakeTally::standard();
    let masters: String = tally.masters.iter().map(|(_, xml)| xml.as_str()).collect();
    let vouchers: String = tally.vouchers.iter().map(|(_, xml)| xml.as_str()).collect();
    let text = format!(
        "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>\
         <REQUESTDATA><TALLYMESSAGE>{masters}</TALLYMESSAGE><TALLYMESSAGE>{vouchers}\
         </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
    );
    let path = dir.join("Test Traders export.xml");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn an_exported_file_is_found_by_its_name_with_the_import_period() {
    let (dir, _path, mut api) = setup();
    let file = standard_export(dir.path());
    let found = api.find_in_export_file(&file).unwrap();
    // derived: books from 1 April 2026, today 21 November 2026, so to 31 March 2027.
    assert_eq!(
        found,
        Outcome::Value(TallyCompanies::Listed {
            names: vec!["Test Traders export.xml".to_owned()],
            period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        })
    );
    let missing = api.find_in_export_file(&dir.path().join("no such file.xml"));
    assert!(
        matches!(missing, Err(ApiError::FileImport { .. })),
        "{missing:?}"
    );
}

#[test]
fn an_exported_file_reads_maps_and_writes_as_the_live_import_does() {
    let (dir, _path, mut api) = setup();
    let file = standard_export(dir.path());
    let p = prepared(api.prepare_tally_export_file(&file));
    // provenance: derived, as in import_into_an_empty_company_matches_the_hand_trial_balance:
    // the same company, so the same 8 changes, 3 ledgers and 2 journals.
    let preview = p.preview();
    assert_eq!(preview.company, "Test Traders export.xml");
    assert!(preview.from_file);
    assert!(
        preview
            .to_string()
            .starts_with("Imported from the file \"Test Traders export.xml\" exported from the other program: 8 changes committed."),
        "{preview}"
    );
    assert_eq!(preview.events, 8);
    assert_eq!(preview.masters.get("ledger"), Some(&3));
    assert_eq!(preview.vouchers.get("Journal"), Some(&2));
    assert_eq!(row_cells(&trial_balance(&api), "Rent"), None);
    committed(api.commit_prepared_import(p));
    // derived: Rent Dr 1,000.00 and Cash Cr 500.00, the hand trial balance of the fixture.
    assert_eq!(
        row_cells(&trial_balance(&api), "Rent"),
        Some(vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Empty
        ])
    );
    assert_eq!(
        row_cells(&trial_balance(&api), "Cash"),
        Some(vec![
            ReportCell::Empty,
            ReportCell::Amount(SignedAmount::cr(Paise::new(50_000)))
        ])
    );
}

#[test]
fn a_file_that_is_not_xml_changes_nothing_in_books_pulled_before() {
    let (dir, _path, mut api) = setup();
    let file = standard_export(dir.path());
    let first = prepared(api.prepare_tally_export_file(&file));
    committed(api.commit_prepared_import(first));
    std::fs::write(&file, "not the other program's XML").unwrap();
    // The books now hold the import's GUIDs, so the file is read as a pull again; a file that is
    // not XML is an error, and nothing changes.
    let out = api.prepare_tally_export_file(&file);
    assert!(matches!(out, Err(ApiError::Import(_))), "{out:?}");
    assert_eq!(
        row_cells(&trial_balance(&api), "Rent"),
        Some(vec![
            ReportCell::Amount(SignedAmount::dr(Paise::new(100_000))),
            ReportCell::Empty
        ])
    );
}

// ---- round s67: the step-by-step import's last year ----

/// A new company whose books begin 1 April 2025, so 2025-26 is a year before the current one.
fn setup_from_2025() -> (tempfile::TempDir, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let company = Company {
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        ..company()
    };
    let api = Api::create(&path, &company, clock()).unwrap();
    (dir, api)
}

#[test]
fn an_earlier_last_year_ends_the_import_on_its_31_march() {
    // provenance: derived — books from 1 April 2025, today 21 November 2026: the last year
    // 2025-26 ends 31 March 2026, so the import asks for 1 April 2025 to 31 March 2026, and
    // FakeTally's two journals (10 April and 15 June 2026) are outside it and not imported.
    let (_dir, mut api) = setup_from_2025();
    let period = match api
        .set_import_last_year(Some(date!(2026 - 03 - 31)))
        .unwrap()
    {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(period.from(), date!(2025 - 04 - 01));
    assert_eq!(period.to(), date!(2026 - 03 - 31));
    let tally = FakeTally::standard();
    let p = prepared(api.prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new()));
    let preview = p.preview();
    assert_eq!(preview.period, period);
    assert_eq!(preview.vouchers.get("Journal"), None);
    // None goes back to the whole range, to the end of the current year
    let whole = match api.set_import_last_year(None).unwrap() {
        Outcome::Value(p) => p,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!(whole.to(), date!(2027 - 03 - 31));
}

#[test]
fn a_last_year_after_the_current_one_is_refused_and_the_choice_kept() {
    // provenance: derived — 31 March 2028 ends FY 2027-28, after the current FY 2026-27: refused
    // with the reason, and the last choice (2025-26) stays.
    let (_dir, mut api) = setup_from_2025();
    api.set_import_last_year(Some(date!(2026 - 03 - 31)))
        .unwrap();
    match api.set_import_last_year(Some(date!(2028 - 03 - 31))) {
        Err(ApiError::Import(e)) => assert!(e.to_string().contains("31 March"), "{e}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    let tally = FakeTally::standard();
    let p = prepared(api.prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new()));
    assert_eq!(p.preview().period.to(), date!(2026 - 03 - 31));
}

#[test]
fn clearing_the_last_year_reads_to_the_end_of_the_current_one_again() {
    // provenance: derived — books from 1 April 2025, today 21 November 2026: after 2025-26 is
    // chosen and then cleared, the import asks for 1 April 2025 to 31 March 2027 again.
    let (_dir, mut api) = setup_from_2025();
    api.set_import_last_year(Some(date!(2026 - 03 - 31)))
        .unwrap();
    api.clear_import_last_year();
    let tally = FakeTally::standard();
    let p = prepared(api.prepare_tally_import_with(&tally, "Test Traders", &CancelToken::new()));
    assert_eq!(p.preview().period.from(), date!(2025 - 04 - 01));
    assert_eq!(p.preview().period.to(), date!(2027 - 03 - 31));
}
