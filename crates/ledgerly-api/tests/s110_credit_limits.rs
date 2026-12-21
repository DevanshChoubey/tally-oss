//! Round s110: a voucher past a party's credit terms: asked about, refused, imported, and
//! reported.
//!
//! Provenance: `derived`. What counts is worked in `ledgerly-engine/tests/s110_credit_limit.rs`;
//! here each case adds the amounts it writes itself, with the sum next to it. What each choice does
//! is the task's: warn is the default and needs one confirmation, the override is in the audit
//! record, refuse writes nothing, and an import or a command line says what it did.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ledgerly_api::{
    AnalysisKind, Api, ApiError, Cell, Command, CreditPolicy, MappingTemplate, ReportKind,
    SaveVerdict, SheetColumn, SheetMapping, VoucherColumns, XmlImport,
};
use ledgerly_core::{
    Clock, CompanyId, Date, EventSeq, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Company, CreditTerms,
    EntityKind, Features, Ledger, LedgerLine, NegativeStockPolicy, ReservedGroup, Voucher,
    VoucherMode, VoucherStatus,
};
use ledgerly_store::{SqliteStore, Store};
use time::OffsetDateTime;
use time::macros::date;

const TODAY: Date = date!(2026 - 11 - 21);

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

fn ok<T: Debug>(out: Result<Outcome<T>, ApiError>) -> T {
    match out {
        Ok(Outcome::Value(v)) => v,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

fn reserved(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn ledger(name: &str, group: ReservedGroup, bill_wise: bool) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id: LedgerId(0),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(reserved(group)),
        opening: SignedAmount::dr(Paise::ZERO),
        bill_wise: bill_wise.then_some(BillWiseConfig {
            default_credit_days: None,
        }),
        cost_centres_applicable: false,
        party: None,
        bank: None,
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

struct Set {
    dir: tempfile::TempDir,
    path: PathBuf,
    api: Api,
    asha: LedgerId,
    sales: LedgerId,
}

/// A company with the customer Asha Traders, who may owe `limit` rupees, and Sales.
fn setup(limit: i64) -> Set {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("credit.ledgerly");
    let clock = Clock::Fixed(OffsetDateTime::new_utc(TODAY, time::Time::MIDNIGHT));
    let mut api = ok(Api::create_company(&path, &company(), clock));
    ok(api.execute(Command::CreateLedger(ledger(
        "Asha Traders",
        ReservedGroup::SundryDebtors,
        true,
    ))));
    ok(api.execute(Command::CreateLedger(ledger(
        "Sales",
        ReservedGroup::SalesAccounts,
        false,
    ))));
    let books = ok(api.books());
    let id = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let (asha, sales) = (id("Asha Traders"), id("Sales"));
    ok(api.execute(Command::SetCreditTerms(vec![CreditTerms {
        ledger: asha,
        limit: Some(rs(limit)),
        check_overdue: false,
    }])));
    Set {
        dir,
        path,
        api,
        asha,
        sales,
    }
}

impl Set {
    /// A sale of `rupees` to Asha Traders on bill `bill`.
    fn sale(&self, bill: &str, rupees: i64) -> Voucher {
        let line = |ledger, amount, bills: Vec<BillAllocation>| LedgerLine {
            rare: ledgerly_model::LineRare::new(),
            ledger,
            amount,
            bills: bills.into(),
            cost: Vec::new().into(),
        };
        let next = ok(self.api.books())
            .vouchers
            .keys()
            .next_back()
            .map_or(1, |id| id.0 + 1);
        Voucher {
            id: VoucherId(next),
            type_id: default_voucher_types()
                .into_iter()
                .find(|t| t.base == BaseVoucherKind::Sales)
                .unwrap()
                .id,
            number: None,
            rare: ledgerly_model::VoucherRare::new(),
            date: date!(2026 - 11 - 01),
            status: VoucherStatus::Regular,
            mode: VoucherMode::AsVoucher,
            party: Some(self.asha),
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: Box::default(),
            ledger_lines: vec![
                line(
                    self.asha,
                    SignedAmount::dr(rs(rupees)),
                    vec![BillAllocation {
                        kind: BillRefKind::New,
                        name: bill.to_owned(),
                        due_date: None,
                        credit_days: None,
                        amount: SignedAmount::dr(rs(rupees)),
                    }],
                ),
                line(self.sales, SignedAmount::cr(rs(rupees)), Vec::new()),
            ]
            .into(),
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
        }
    }

    fn post(&mut self, bill: &str, rupees: i64) -> Result<(), ApiError> {
        let v = self.sale(bill, rupees);
        self.api.execute(Command::PostVoucher(v)).map(|_| ())
    }

    fn count(&self) -> usize {
        ok(self.api.books()).vouchers.len()
    }
}

/// The reason of the newest audit record in the file at `path`.
fn last_reason(path: &Path) -> Option<String> {
    let store = SqliteStore::open(path).unwrap();
    store
        .events(EventSeq(1), usize::MAX)
        .unwrap()
        .last()
        .unwrap()
        .meta
        .reason
        .clone()
}

/// The figures of 90,000 owed + 20,000 against 1,00,000: 1,10,000, over by 10,000.
fn names_the_figures(text: &str) {
    for figure in [
        "Asha Traders",
        "90,000.00",
        "20,000.00",
        "1,10,000.00",
        "1,00,000.00",
        "10,000.00",
    ] {
        assert!(text.contains(figure), "{figure} is not in: {text}");
    }
}

#[test]
fn a_sale_past_the_limit_is_asked_about_once_and_the_override_is_in_the_audit_record() {
    let mut s = setup(100_000);
    s.post("S-1", 90_000).unwrap();
    assert_eq!(last_reason(&s.path), None);
    assert_eq!(s.api.take_credit_question(), None);
    let v = s.sale("S-2", 20_000);
    let held = s.api.execute(Command::PostVoucher(v.clone())).unwrap_err();
    assert!(matches!(&held, ApiError::CreditLimit(c) if !c.refused));
    names_the_figures(&held.to_string());
    assert_eq!(s.count(), 1);
    // The voucher can be saved, so the screen's Save stays open.
    assert_eq!(s.api.save_check(&v).unwrap().verdict, SaveVerdict::Saveable);
    let seen = s.api.take_credit_question().unwrap();
    ok(s.api
        .with_credit_accepted(seen, |api| api.execute(Command::PostVoucher(v))));
    assert_eq!(s.count(), 2);
    names_the_figures(&last_reason(&s.path).unwrap());
    // The yes was for that save only: 1,10,000 + 1 is asked about again.
    assert!(matches!(s.post("S-3", 1), Err(ApiError::CreditLimit(_))));
}

#[test]
fn a_yes_to_other_figures_is_asked_again() {
    let mut s = setup(100_000);
    s.post("S-1", 90_000).unwrap();
    s.post("S-2", 20_000).unwrap_err();
    let seen = s.api.take_credit_question().unwrap();
    // The voucher is now 30,000: 1,20,000, over by 20,000 and not by the 10,000 agreed to.
    let v = s.sale("S-2", 30_000);
    let held = s
        .api
        .with_credit_accepted(seen, |api| api.execute(Command::PostVoucher(v)));
    assert!(matches!(held, Err(ApiError::CreditLimit(_))));
    assert_eq!(s.api.take_credit_question().unwrap()[0].excess, rs(20_000));
    assert_eq!(s.count(), 1);
}

#[test]
fn a_company_that_refuses_does_not_save_it_even_with_a_yes() {
    let mut s = setup(100_000);
    assert_eq!(s.api.credit_policy().unwrap(), CreditPolicy::Warn);
    s.api.set_credit_policy(CreditPolicy::Refuse).unwrap();
    assert_eq!(s.api.credit_policy().unwrap(), CreditPolicy::Refuse);
    s.post("S-1", 90_000).unwrap();
    let v = s.sale("S-2", 20_000);
    let SaveVerdict::Refused(why) = s.api.save_check(&v).unwrap().verdict else {
        panic!("expected a refusal")
    };
    names_the_figures(&why);
    let held = s.api.execute(Command::PostVoucher(v)).unwrap_err();
    assert!(matches!(held, ApiError::CreditLimit(c) if c.refused));
    assert_eq!(s.api.take_credit_question(), None);
    assert_eq!(s.count(), 1);
}

#[test]
fn where_nobody_can_answer_the_voucher_goes_in_and_is_said() {
    static TOLD: AtomicUsize = AtomicUsize::new(0);
    let mut s = setup(100_000);
    s.api.save_credit_unattended(|text| {
        names_the_figures(text);
        TOLD.fetch_add(1, Ordering::SeqCst);
    });
    s.post("S-1", 90_000).unwrap();
    assert_eq!(TOLD.load(Ordering::SeqCst), 0);
    s.post("S-2", 20_000).unwrap();
    assert_eq!(TOLD.load(Ordering::SeqCst), 1);
    names_the_figures(&last_reason(&s.path).unwrap());
    // Refuse stays refuse.
    s.api.set_credit_policy(CreditPolicy::Refuse).unwrap();
    s.post("S-3", 1).unwrap_err();
    assert_eq!(s.count(), 2);
}

fn template() -> MappingTemplate {
    let header = |t: &str| SheetColumn::Header(t.to_owned());
    MappingTemplate {
        name: "Day sheet".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: header("Date"),
            voucher_type: header("Type"),
            number: None,
            party: Some(header("Party")),
            ledger: header("Ledger"),
            amount: header("Amount"),
            side: header("Dr/Cr"),
            narration: None,
            bill_type: Some(header("Ref type")),
            bill_name: Some(header("Ref")),
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    }
}

/// Two sales, 90,000 at row 2 and 20,000 at row 4.
const SHEET: &str = "Date,Type,Party,Ledger,Amount,Dr/Cr,Ref type,Ref\n\
2026-11-02,Sales,Asha Traders,Asha Traders,90000,Dr,New Ref,T-1\n\
,,,Sales,90000,Cr,,\n\
2026-11-03,Sales,Asha Traders,Asha Traders,20000,Dr,New Ref,T-2\n\
,,,Sales,20000,Cr,,\n";

#[test]
fn a_sheet_import_says_what_passed_the_limit_or_leaves_it_out() {
    for (policy, created, noted, left_out) in [
        (CreditPolicy::Warn, 2, 1, 0),
        (CreditPolicy::Refuse, 1, 0, 1),
    ] {
        let mut s = setup(100_000);
        s.api.set_credit_policy(policy).unwrap();
        let file = s.dir.path().join("day.csv");
        std::fs::write(&file, SHEET).unwrap();
        let done = ok(s.api.import_sheet(&template(), &file));
        assert_eq!(done.created, created, "{done:?}");
        let about = |notes: &[ledgerly_api::SheetException]| {
            let found: Vec<_> = notes
                .iter()
                .filter(|n| n.reason.contains("credit limit"))
                .cloned()
                .collect();
            for n in &found {
                assert_eq!(n.row, 4);
                names_the_figures(&n.reason);
            }
            found.len()
        };
        assert_eq!(about(&done.notes), noted);
        assert_eq!(about(&done.exceptions), left_out);
    }
}

/// The two sales as an XML file of transactions.
fn xml() -> String {
    let sale = |guid: &str, rupees: i64| {
        format!(
            "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER VCHTYPE=\"Sales\" ACTION=\"Create\">\
             <DATE>20261102</DATE><GUID>{guid}</GUID><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>\
             <PARTYLEDGERNAME>Asha Traders</PARTYLEDGERNAME>\
             <ALLLEDGERENTRIES.LIST><LEDGERNAME>Asha Traders</LEDGERNAME>\
             <ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-{rupees}.00</AMOUNT>\
             <BILLALLOCATIONS.LIST><NAME>{guid}</NAME><BILLTYPE>New Ref</BILLTYPE>\
             <AMOUNT>-{rupees}.00</AMOUNT></BILLALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>\
             <ALLLEDGERENTRIES.LIST><LEDGERNAME>Sales</LEDGERNAME>\
             <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>{rupees}.00</AMOUNT>\
             </ALLLEDGERENTRIES.LIST></VOUCHER></TALLYMESSAGE>"
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data\
         </TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>Vouchers\
         </REPORTNAME></REQUESTDESC><REQUESTDATA>{}{}</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>",
        sale("X-1", 90_000),
        sale("X-2", 20_000)
    )
}

#[test]
fn an_xml_import_says_what_passed_the_limit_or_leaves_it_out() {
    for (policy, created, noted, left_out) in [
        (CreditPolicy::Warn, 2, 1, 0),
        (CreditPolicy::Refuse, 1, 0, 1),
    ] {
        let mut s = setup(100_000);
        s.api.set_credit_policy(policy).unwrap();
        let file = s.dir.path().join("day.xml");
        std::fs::write(&file, xml()).unwrap();
        let done = ok(s
            .api
            .import_tally_xml_file(XmlImport::default_transactions(), &file));
        assert_eq!(done.created, created, "{done}");
        let about = |notes: Vec<&str>| {
            notes
                .into_iter()
                .filter(|n| n.contains("credit limit"))
                .inspect(|n| names_the_figures(n))
                .count()
        };
        let notes = done.warnings.iter().map(|n| n.note.as_str()).collect();
        assert_eq!(about(notes), noted, "{done}");
        let reasons = done.exceptions.iter().map(|e| e.reason.as_str()).collect();
        assert_eq!(about(reasons), left_out, "{done}");
    }
}

#[test]
fn the_report_lists_the_parties_past_their_terms_only() {
    let mut s = setup(100_000);
    ok(s.api.execute(Command::CreateLedger(ledger(
        "Bala Stores",
        ReservedGroup::SundryDebtors,
        true,
    ))));
    let bala = ok(s.api.books())
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Bala Stores")
        .unwrap()
        .id;
    ok(s.api.execute(Command::SetCreditTerms(vec![CreditTerms {
        ledger: bala,
        limit: Some(rs(100_000)),
        check_overdue: true,
    }])));
    s.api.save_credit_unattended(|_| {});
    s.post("S-1", 90_000).unwrap();
    s.post("S-2", 20_000).unwrap();
    // Bala Stores owes 7,000 on a bill due 15 November: within its limit, 6 days overdue today.
    let mut late = s.sale("B-1", 7_000);
    late.party = Some(bala);
    late.ledger_lines[0].ledger = bala;
    late.ledger_lines[0].bills[0].due_date = Some(date!(2026 - 11 - 15));
    ok(s.api.execute(Command::PostVoucher(late)));
    let report = |api: &Api, as_of: Date| {
        let kind = ReportKind::Analysis(AnalysisKind::CreditLimits);
        let mut p = ledgerly_api::default_report_params(kind, &ok(api.books())).unwrap();
        p.as_of = as_of;
        ok(api.report(&p))
    };
    let amount = |rupees| Cell::Amount(SignedAmount::dr(rs(rupees)));
    let now = report(&s.api, TODAY);
    let rows: Vec<(&str, Vec<Cell>)> = now
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.cells.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "Asha Traders",
                vec![
                    amount(110_000),
                    amount(100_000),
                    amount(10_000),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                ]
            ),
            (
                "Bala Stores",
                vec![
                    amount(7_000),
                    amount(100_000),
                    Cell::Empty,
                    Cell::Text("1".to_owned()),
                    amount(7_000),
                    Cell::Date(date!(2026 - 11 - 15)),
                ]
            ),
        ]
    );
    // On the due date itself the bill is not overdue yet.
    assert_eq!(report(&s.api, date!(2026 - 11 - 15)).rows.len(), 1);
}

#[test]
fn the_terms_are_read_back_after_reopening_and_listed_for_every_party() {
    let mut s = setup(100_000);
    ok(s.api.execute(Command::CreateLedger(ledger(
        "Bala Stores",
        ReservedGroup::SundryCreditors,
        false,
    ))));
    drop(s.api);
    let api = Api::open(&s.path).unwrap();
    let rows: Vec<(String, Option<Paise>, bool)> = ok(api.credit_terms())
        .into_iter()
        .map(|r| (r.party, r.terms.limit, r.bill_wise))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Asha Traders".to_owned(), Some(rs(100_000)), true),
            ("Bala Stores".to_owned(), None, false),
        ]
    );
}

#[test]
fn deleting_a_party_takes_its_terms_with_it() {
    let mut s = setup(100_000);
    ok(s.api.execute(Command::DeleteLedger(s.asha)));
    assert!(ok(s.api.books()).masters.credit_terms.is_empty());
}
