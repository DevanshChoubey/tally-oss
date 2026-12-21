//! S23: users, security levels and attribution through the facade (gap report blocker 7).
//!
//! Provenance: derived. The rules are the help pages cited in `ledgerly-api/src/security.rs`
//! (read 2026-11-27): security control with an administrator, levels with allow and disallow
//! lists, view-only as Disallow Full Access with Allow Display, back-dated limits, only active
//! users sign in. Every expected user id and refusal follows from the steps in the test.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;

use ledgerly_api::security::{Access, Facility, ReportFacility, Rule, SecurityLevel};
use ledgerly_api::{Api, ApiError, Command, CommandResult, Password};
use ledgerly_core::{
    Clock, CompanyId, Date, EventSeq, GroupId, LedgerId, Outcome, Paise, Period, SignedAmount,
    StateCode, UserId, VoucherId, VoucherTypeId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    NegativeStockPolicy, ReservedGroup, Scenario, Voucher, VoucherMode, VoucherStatus,
};
use ledgerly_reports::{
    AuditReportKind, Cell, ColumnSpec, Detail, ReportFilter, ReportKind, ReportParams,
};
use ledgerly_store::{Actor, SqliteStore, Store};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const RENT: LedgerId = LedgerId(2);
const SHOP: LedgerId = LedgerId(3);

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

fn clock() -> Clock {
    Clock::Fixed(OffsetDateTime::UNIX_EPOCH)
}

/// The id of a reserved group, from the seed the company is created with.
fn reserved(group: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap()
        .id
}

fn payment_type() -> VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Payment)
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, group: GroupId) -> Ledger {
    Ledger {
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
        tax: None,
        gst: None,
        reserved: None,
        tally: None,
        closing_values: Vec::new(),
    }
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

/// A payment of `rupees`: Dr Rent, Cr Cash. The number is left for the engine to allocate.
fn payment(id: u64, on: Date, rupees: i64) -> Voucher {
    let paise = Paise::new(rupees * 100);
    Voucher {
        id: VoucherId(id),
        type_id: payment_type(),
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
        narration: Box::default(),
        ledger_lines: vec![
            line(RENT, SignedAmount::dr(paise)),
            line(CASH, SignedAmount::cr(paise)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// A company file with the Cash and Rent ledgers.
fn setup() -> (tempfile::TempDir, PathBuf, Api) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("company.ledgerly");
    let mut api = Api::create(&path, &company(), clock()).unwrap();
    let cash = ledger(CASH, "Cash", reserved(ReservedGroup::CashInHand));
    let rent = ledger(RENT, "Rent", reserved(ReservedGroup::IndirectExpenses));
    value(api.execute(Command::CreateLedger(cash)));
    value(api.execute(Command::CreateLedger(rent)));
    (dir, path, api)
}

fn value(out: Result<Outcome<CommandResult>, ApiError>) -> CommandResult {
    match out {
        Ok(Outcome::Value(result)) => result,
        other => panic!("expected a committed value, got {other:?}"),
    }
}

fn params(kind: ReportKind) -> ReportParams {
    ReportParams {
        kind,
        period: Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap(),
        as_of: date!(2027 - 03 - 31),
        scenario: Scenario::Actual,
        detail: Detail::Detailed,
        columns: ColumnSpec::Single,
        filter: ReportFilter::default(),
        exceptions_only: false,
    }
}

fn pw(text: &str) -> Password {
    Password::new(text)
}

fn rule(access: Access, facility: Facility) -> Rule {
    Rule { access, facility }
}

/// A secured company: administrator Meera (user 1), Ravi at Data Entry, Kavya at Auditor.
fn secured() -> (tempfile::TempDir, PathBuf, Api) {
    let (dir, path, mut api) = setup();
    assert_eq!(
        api.enable_security("Meera", &pw("admin-pass")).unwrap(),
        UserId(1)
    );
    api.create_user("Ravi", "Data Entry", &pw("ravi-pass"))
        .unwrap();
    api.create_user("Kavya", "Auditor", &pw("kavya-pass"))
        .unwrap();
    (dir, path, api)
}

fn actors(path: &std::path::Path) -> Vec<Actor> {
    let store = SqliteStore::open(path).unwrap();
    store
        .events(EventSeq(1), usize::MAX)
        .unwrap()
        .into_iter()
        .map(|r| r.meta.actor)
        .collect()
}

#[test]
fn a_secured_company_opens_signed_out_and_refuses_reads_and_changes() {
    let (_dir, path, api) = secured();
    drop(api);
    let mut api = Api::open(&path).unwrap();
    assert!(api.security_enabled());
    assert_eq!(api.signed_in(), None);
    assert!(matches!(
        api.report(&params(ReportKind::TrialBalance)),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(api.books(), Err(ApiError::SignInRequired)));
    assert!(matches!(
        api.home_figures(date!(2026 - 05 - 01)),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.print_report(&params(ReportKind::TrialBalance)),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.search("Cash").as_slice(),
        [ledgerly_api::SearchHit::Unavailable { .. }]
    ));
    let before = actors(&path).len();
    assert!(matches!(
        api.execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100))),
        Err(ApiError::SignInRequired)
    ));
    assert!(matches!(
        api.set_user_name(UserId(1), "Someone"),
        Err(ApiError::SignInRequired)
    ));
    // derived: nothing was written by a signed-out session.
    assert_eq!(actors(&path).len(), before);
}

#[test]
fn every_change_records_the_signed_in_user() {
    let (_dir, path, api) = secured();
    drop(api);
    let mut api = Api::open(&path).unwrap();
    let ravi = api.sign_in("ravi", &pw("ravi-pass")).unwrap();
    // derived: Meera is user 1 (the administrator), Ravi the next free number, 2.
    assert_eq!(ravi.id, UserId(2));
    value(api.execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100))));
    api.sign_out();
    api.sign_in("Meera", &pw("admin-pass")).unwrap();
    value(api.execute(Command::PostVoucher(payment(2, date!(2026 - 05 - 02), 200))));
    let all = actors(&path);
    let n = all.len();
    assert_eq!(all[n - 2], Actor::User(UserId(2)));
    assert_eq!(all[n - 1], Actor::User(UserId(1)));
    // derived: an actor other than the signed-in user is refused, not recorded.
    api.set_actor(Actor::User(UserId(2)));
    assert!(matches!(
        api.execute(Command::PostVoucher(payment(3, date!(2026 - 05 - 03), 300))),
        Err(ApiError::AccessDenied(_))
    ));
    assert_eq!(actors(&path).len(), n);
}

#[test]
fn the_edit_log_names_who_made_each_change() {
    let (_dir, _path, mut api) = secured();
    api.sign_out();
    api.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    value(api.execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100))));
    // The test clock stamps every record on 1 January 1970, so the log is asked for that day.
    let mut p = params(ReportKind::Audit(AuditReportKind::EditLog));
    p.period = Period::new(date!(1970 - 01 - 01), date!(1970 - 01 - 01)).unwrap();
    let log = api.report(&p).unwrap().value().unwrap();
    let users: Vec<&Cell> = log
        .rows
        .iter()
        .filter(|r| r.depth == 0)
        .map(|r| &r.cells[3])
        .collect();
    // derived: the last event is Ravi's voucher; the setup events before it are Meera's.
    assert_eq!(users.last(), Some(&&Cell::Text("Ravi".to_owned())));
    assert!(users.contains(&&Cell::Text("Meera".to_owned())));
}

#[test]
fn a_wrong_password_or_an_inactive_user_cannot_sign_in() {
    let (_dir, _path, mut api) = secured();
    api.sign_out();
    let wrong = api.sign_in("Ravi", &pw("nope")).unwrap_err();
    assert!(matches!(wrong, ApiError::SignInRefused(_)));
    assert!(!wrong.to_string().contains("nope"));
    assert!(matches!(
        api.sign_in("Nobody", &pw("ravi-pass")),
        Err(ApiError::SignInRefused(_))
    ));
    api.sign_in("Meera", &pw("admin-pass")).unwrap();
    api.alter_user(UserId(2), "Data Entry", false).unwrap();
    api.sign_out();
    let inactive = api.sign_in("Ravi", &pw("ravi-pass")).unwrap_err();
    assert!(inactive.to_string().contains("inactive"), "{inactive}");
}

#[test]
fn the_auditor_reads_and_exports_but_changes_nothing() {
    let (dir, _path, mut api) = secured();
    api.sign_out();
    api.sign_in("Kavya", &pw("kavya-pass")).unwrap();
    assert!(
        api.report(&params(ReportKind::BalanceSheet))
            .unwrap()
            .value()
            .is_some()
    );
    let out = dir.path().join("tb.csv");
    api.export_report(
        &params(ReportKind::TrialBalance),
        ledgerly_api::ExportFormat::Csv,
        &out,
    )
    .unwrap();
    for cmd in [
        Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100)),
        Command::CreateLedger(ledger(
            SHOP,
            "Shop",
            reserved(ReservedGroup::IndirectExpenses),
        )),
        Command::LockPeriod(date!(2026 - 04 - 30)),
    ] {
        assert!(matches!(api.execute(cmd), Err(ApiError::AccessDenied(_))));
    }
    assert!(matches!(
        api.create_user("Eve", "Owner", &pw("x")),
        Err(ApiError::AccessDenied(_))
    ));
}

#[test]
fn a_level_restricts_one_voucher_type_and_one_report() {
    let (_dir, _path, mut api) = secured();
    // Receipts only, and no Profit & Loss: Disallow Full Access > Vouchers, Allow Create/Alter >
    // the receipt type; Disallow Full Access > Profit & Loss A/c.
    let receipt = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Receipt)
        .unwrap()
        .id;
    api.save_security_level(&SecurityLevel {
        name: "Receipts desk".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![
            rule(Access::FullAccess, Facility::Vouchers),
            rule(
                Access::FullAccess,
                Facility::Report(ReportFacility::ProfitAndLoss),
            ),
        ],
        allow: vec![rule(Access::CreateAlter, Facility::VoucherType(receipt))],
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api.create_user("Sunil", "Receipts desk", &pw("s")).unwrap();
    api.sign_out();
    api.sign_in("Sunil", &pw("s")).unwrap();
    let refused = api
        .execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100)))
        .unwrap_err();
    assert!(refused.to_string().contains("Payment"), "{refused}");
    let mut r = payment(2, date!(2026 - 05 - 01), 100);
    r.type_id = receipt;
    r.ledger_lines = vec![
        line(CASH, SignedAmount::dr(Paise::new(10_000))),
        line(RENT, SignedAmount::cr(Paise::new(10_000))),
    ]
    .into();
    value(api.execute(Command::PostVoucher(r)));
    assert!(matches!(
        api.report(&params(ReportKind::ProfitAndLoss)),
        Err(ApiError::AccessDenied(_))
    ));
    assert!(
        api.report(&params(ReportKind::TrialBalance))
            .unwrap()
            .value()
            .is_some()
    );
}

#[test]
fn back_dated_vouchers_follow_the_days_allowed_and_the_cut_off() {
    let (_dir, _path, mut api) = secured();
    api.save_security_level(&SecurityLevel {
        name: "Data Entry".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![],
        allow: vec![],
        back_dated_days: 3,
        cut_off: Some(date!(2026 - 04 - 30)),
    })
    .unwrap();
    value(api.execute(Command::PostVoucher(payment(1, date!(2026 - 06 - 10), 100))));
    api.sign_out();
    api.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    // derived: last entry 10 June; 7 June is 3 days back (allowed), 6 June is 4 (refused);
    // 29 April is before the cut-off 30 April (refused).
    value(api.execute(Command::PostVoucher(payment(2, date!(2026 - 06 - 07), 100))));
    assert!(matches!(
        api.execute(Command::PostVoucher(payment(3, date!(2026 - 06 - 06), 100))),
        Err(ApiError::AccessDenied(_))
    ));
    assert!(matches!(
        api.execute(Command::PostVoucher(payment(4, date!(2026 - 04 - 29), 100))),
        Err(ApiError::AccessDenied(_))
    ));
}

#[test]
fn no_password_or_hash_is_written_to_the_event_log() {
    let (_dir, path, mut api) = secured();
    api.set_user_password(UserId(2), &pw("new-ravi-pass"))
        .unwrap();
    let store = SqliteStore::open(&path).unwrap();
    for rec in store.events(EventSeq(1), usize::MAX).unwrap() {
        let text = format!("{:?}", rec.event);
        for secret in ["admin-pass", "ravi-pass", "kavya-pass", "$argon2"] {
            assert!(!text.contains(secret), "event {} holds {secret}", rec.seq.0);
        }
    }
    // The stored credential is an argon2id PHC string, and the new password signs in.
    let stored = store.credential(UserId(2)).unwrap().unwrap();
    assert!(stored.starts_with("$argon2id$"));
    drop(store);
    api.sign_out();
    assert!(api.sign_in("Ravi", &pw("ravi-pass")).is_err());
    api.sign_in("Ravi", &pw("new-ravi-pass")).unwrap();
    api.change_own_password(&pw("new-ravi-pass"), &pw("third"))
        .unwrap();
    api.sign_out();
    api.sign_in("Ravi", &pw("third")).unwrap();
}

#[test]
fn only_the_administrator_manages_users_and_levels() {
    let (_dir, _path, mut api) = secured();
    api.sign_out();
    api.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    assert!(matches!(
        api.create_user("X", "Owner", &pw("x")),
        Err(ApiError::AccessDenied(_))
    ));
    assert!(matches!(
        api.alter_user(UserId(3), "Owner", true),
        Err(ApiError::AccessDenied(_))
    ));
    assert!(matches!(
        api.set_user_name(UserId(2), "R"),
        Err(ApiError::AccessDenied(_))
    ));
    api.sign_out();
    api.sign_in("Meera", &pw("admin-pass")).unwrap();
    assert!(matches!(
        api.alter_user(UserId(1), "Owner", true),
        Err(ApiError::Security(_))
    ));
    assert!(matches!(
        api.create_user("ravi", "Owner", &pw("x")),
        Err(ApiError::Security(_))
    ));
    assert!(matches!(
        api.create_user("Z", "No such", &pw("x")),
        Err(ApiError::Security(_))
    ));
}

#[test]
fn an_unsecured_company_is_unchanged() {
    let (_dir, path, mut api) = setup();
    assert!(!api.security_enabled());
    value(api.execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100))));
    assert_eq!(actors(&path).last(), Some(&Actor::User(UserId(1))));
    assert!(matches!(
        api.sign_in("x", &pw("y")),
        Err(ApiError::Security(_))
    ));
}

fn payment_sheet(dir: &std::path::Path) -> (PathBuf, ledgerly_api::MappingTemplate) {
    let file = dir.join("payments.csv");
    std::fs::write(
        &file,
        "Date,Type,Ledger,Amount,Dr/Cr\n2026-05-03,Payment,Rent,150,Dr\n,,Cash,150,Cr\n",
    )
    .unwrap();
    let h = |t: &str| ledgerly_api::SheetColumn::Header(t.to_owned());
    let template = ledgerly_api::MappingTemplate {
        name: "Payments".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: ledgerly_api::SheetMapping::Transactions(ledgerly_api::VoucherColumns {
            date: h("Date"),
            voucher_type: h("Type"),
            number: None,
            party: None,
            ledger: h("Ledger"),
            amount: h("Amount"),
            side: h("Dr/Cr"),
            narration: None,
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    };
    (file, template)
}

fn payment_xml(dir: &std::path::Path) -> PathBuf {
    let file = dir.join("vouchers.xml");
    std::fs::write(
        &file,
        "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>\
         <REQUESTDESC><REPORTNAME>Vouchers</REPORTNAME></REQUESTDESC><REQUESTDATA>\
         <TALLYMESSAGE><VOUCHER VCHTYPE=\"Payment\" ACTION=\"Create\"><DATE>20260504</DATE>\
         <VOUCHERTYPENAME>Payment</VOUCHERTYPENAME>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>Rent</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-75.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>75.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
         </VOUCHER></TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>",
    )
    .unwrap();
    file
}

#[test]
fn a_data_entry_user_imports_vouchers_and_the_log_names_the_import_for_them() {
    let (dir, path, api) = secured();
    drop(api);
    let mut api = Api::open(&path).unwrap();
    api.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    let (sheet, template) = payment_sheet(dir.path());
    match api.import_sheet(&template, &sheet).unwrap() {
        Outcome::Value(s) => assert_eq!(s.created, 1, "{:?}", s.exceptions),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let last = actors(&path).pop().unwrap();
    // derived: Ravi is user 2; the posting is recorded as an import made for him.
    assert!(
        matches!(&last, Actor::Import { on_behalf_of, .. } if *on_behalf_of == UserId(2)),
        "{last:?}"
    );
    let xml = payment_xml(dir.path());
    match api
        .import_tally_xml_file(ledgerly_api::XmlImport::default_transactions(), &xml)
        .unwrap()
    {
        Outcome::Value(s) => assert_eq!(s.created, 1, "{:?}", s.exceptions),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
    let last = actors(&path).pop().unwrap();
    assert!(
        matches!(&last, Actor::Import { on_behalf_of, .. } if *on_behalf_of == UserId(2)),
        "{last:?}"
    );
}

// Round s110, derived: Ravi may go 3 days back from the last entry. The file has a payment on 10
// June, one on 1 June (9 days back, refused) and one on 11 June: the refused one is listed by its
// date and the other two are in, as rows of a sheet are.
#[test]
fn a_back_dated_voucher_in_a_file_does_not_end_the_import() {
    let (dir, _path, mut api) = secured();
    api.save_security_level(&SecurityLevel {
        name: "Data Entry".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![],
        allow: vec![],
        back_dated_days: 3,
        cut_off: None,
    })
    .unwrap();
    api.sign_out();
    api.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    let file = payment_xml(dir.path());
    let text = std::fs::read_to_string(&file).unwrap();
    let from = text.find("<VOUCHER ").unwrap();
    let to = text.find("</VOUCHER>").unwrap() + "</VOUCHER>".len();
    let one = &text[from..to];
    let three = ["20260610", "20260601", "20260611"]
        .map(|day| one.replace("20260504", day))
        .concat();
    std::fs::write(&file, text.replace(one, &three)).unwrap();
    let s = match api
        .import_tally_xml_file(ledgerly_api::XmlImport::default_transactions(), &file)
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!((s.created, s.errors), (2, 1), "{s}");
    assert!(s.exceptions[0].object.contains("2026-06-01"), "{s}");
}

#[test]
fn an_auditor_cannot_import_and_nothing_is_written() {
    let (dir, path, api) = secured();
    drop(api);
    let mut api = Api::open(&path).unwrap();
    api.sign_in("Kavya", &pw("kavya-pass")).unwrap();
    let before = actors(&path).len();
    let (sheet, template) = payment_sheet(dir.path());
    assert!(matches!(
        api.import_sheet(&template, &sheet),
        Err(ApiError::AccessDenied(_))
    ));
    let xml = payment_xml(dir.path());
    let refused = api.import_tally_xml_file(ledgerly_api::XmlImport::default_transactions(), &xml);
    assert!(
        matches!(refused, Err(ApiError::AccessDenied(_))),
        "{refused:?}"
    );
    assert_eq!(actors(&path).len(), before);
}

#[test]
fn a_signed_out_session_cannot_read_or_save_mapping_templates() {
    let (_dir, path, api) = secured();
    drop(api);
    let mut api = Api::open(&path).unwrap();
    assert!(matches!(
        api.mapping_templates(),
        Err(ApiError::SignInRequired)
    ));
    let (_, template) = payment_sheet(path.parent().unwrap());
    assert!(matches!(
        api.save_mapping_template(&template),
        Err(ApiError::SignInRequired)
    ));
}

/// Provenance: derived. Only the administrator may protect the company (data-security FAQ, read
/// 2026-11-27: the owner sets the vault password); the encrypted file holds the same users and
/// books, so the administrator signs in with the same password and finds the voucher posted
/// before the file was closed.
#[test]
fn only_the_administrator_encrypts_and_the_vault_keeps_users_and_books() {
    let (_dir, path, mut api) = secured();
    api.sign_out();
    api.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    assert!(matches!(
        api.may_encrypt("vault-pass"),
        Err(ApiError::AccessDenied(_))
    ));
    api.sign_out();
    api.sign_in("Meera", &pw("admin-pass")).unwrap();
    assert!(matches!(api.may_encrypt(""), Err(ApiError::Security(_))));
    let key = api.encrypt_company("vault-pass").unwrap();
    assert!(api.is_encrypted());
    value(api.execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100))));
    drop(api);

    assert!(matches!(
        Api::open(&path),
        Err(ApiError::Store(ledgerly_store::StoreError::Encrypted(_)))
    ));
    assert!(matches!(
        ledgerly_api::open_vault(&path, ledgerly_api::VaultSecret::Password("admin-pass")),
        Err(ApiError::Store(ledgerly_store::StoreError::VaultRefused(_)))
    ));
    let mut api =
        ledgerly_api::open_vault(&path, ledgerly_api::VaultSecret::Password("vault-pass")).unwrap();
    assert!(api.sign_in("Meera", &pw("admin-pass")).is_ok());
    let books = api.books().unwrap().value().unwrap();
    assert_eq!(books.vouchers.len(), 1);
    drop(api);

    // The recovery key opens the file and the administrator sets a new vault password.
    let mut api =
        ledgerly_api::open_vault(&path, ledgerly_api::VaultSecret::RecoveryKey(key.expose()))
            .unwrap();
    assert!(matches!(
        api.change_vault_password("new-vault-pass"),
        Err(ApiError::SignInRequired)
    ));
    api.sign_in("Meera", &pw("admin-pass")).unwrap();
    api.change_vault_password("new-vault-pass").unwrap();
    drop(api);
    assert!(
        ledgerly_api::open_vault(&path, ledgerly_api::VaultSecret::Password("new-vault-pass"))
            .is_ok()
    );
    assert!(
        ledgerly_api::verify_vault_file(
            &path,
            ledgerly_api::VaultSecret::Password("new-vault-pass")
        )
        .unwrap()
        .is_ok()
    );
}

/// The screens ask `may` before they show a voucher type, a master or a report button: the same
/// answer the guard gives, without trying the change. Derived: Auditor is Display/Print only;
/// a level that disallows Full Access on the payment type keeps the other types; with security
/// off nothing is refused.
#[test]
fn may_answers_what_the_guard_would_refuse() {
    use ledgerly_api::security::Action;
    let (_dir, _path, mut api) = secured();
    let no_payments = SecurityLevel {
        name: "No payments".to_owned(),
        base: Some("Owner".to_owned()),
        disallow: vec![rule(
            Access::FullAccess,
            Facility::VoucherType(payment_type()),
        )],
        allow: Vec::new(),
        back_dated_days: 0,
        cut_off: None,
    };
    api.save_security_level(&no_payments).unwrap();
    api.create_user("Asha", "No payments", &pw("asha-pass"))
        .unwrap();
    // The administrator may do everything.
    assert!(api.may(Facility::VoucherType(payment_type()), Action::Create));

    api.sign_out();
    api.sign_in("Kavya", &pw("kavya-pass")).unwrap();
    assert!(!api.may(Facility::Vouchers, Action::Create));
    assert!(!api.may(Facility::VoucherType(payment_type()), Action::Create));
    assert!(!api.may(Facility::AccountsMasters, Action::Create));
    assert!(api.may(
        Facility::Report(ReportFacility::BalanceSheet),
        Action::Display
    ));

    api.sign_out();
    api.sign_in("Asha", &pw("asha-pass")).unwrap();
    assert!(!api.may(Facility::VoucherType(payment_type()), Action::Create));
    assert!(api.may(Facility::Vouchers, Action::Create));
    assert!(api.may(Facility::AccountsMasters, Action::Create));

    // Signed out, nothing is permitted.
    api.sign_out();
    assert!(!api.may(Facility::Reports, Action::Display));

    // With security control off, nothing is refused.
    api.sign_in("Meera", &pw("admin-pass")).unwrap();
    api.disable_security().unwrap();
    assert!(api.may(Facility::VoucherType(payment_type()), Action::Create));
}

// Two programs on one file, each with the administrator signed in. Derived: the first to save gets
// the user number 2; the second worked it out on books without that user, so nothing of its change
// may stay, least of all its password on the first one's user.
#[test]
fn a_user_made_in_another_program_keeps_their_own_password() {
    let (_dir, path, mut one) = setup();
    one.enable_security("Meera", &pw("admin-pass")).unwrap();
    let mut two = Api::open(&path).unwrap();
    two.sign_in("Meera", &pw("admin-pass")).unwrap();

    let ravi = one
        .create_user("Ravi", "Data Entry", &pw("ravi-pass"))
        .unwrap();
    assert_eq!(ravi, UserId(2));
    assert!(
        two.create_user("Kavya", "Auditor", &pw("kavya-pass"))
            .is_err()
    );
    let mut fresh = Api::open(&path).unwrap();
    assert!(fresh.sign_in("Ravi", &pw("kavya-pass")).is_err());
    assert_eq!(fresh.sign_in("Ravi", &pw("ravi-pass")).unwrap().id, ravi);
    // The second program has the newest users now, and its next try gets the next number.
    let kavya = two
        .create_user("Kavya", "Auditor", &pw("kavya-pass"))
        .unwrap();
    assert_eq!(kavya, UserId(3));
    assert!(fresh.sign_in("Kavya", &pw("kavya-pass")).is_ok());
}

// Derived: a password change that is not saved changes no password: the log must hold every change
// that was made (the module's rule), and a refused one was not.
#[test]
fn a_password_change_that_is_not_saved_leaves_the_old_password() {
    let (_dir, path, mut one) = secured();
    let mut two = Api::open(&path).unwrap();
    two.sign_in("Ravi", &pw("ravi-pass")).unwrap();
    value(one.execute(Command::PostVoucher(payment(1, date!(2026 - 05 - 01), 100))));
    assert!(
        two.change_own_password(&pw("ravi-pass"), &pw("new-pass"))
            .is_err()
    );
    let mut fresh = Api::open(&path).unwrap();
    assert!(fresh.sign_in("Ravi", &pw("new-pass")).is_err());
    assert!(fresh.sign_in("Ravi", &pw("ravi-pass")).is_ok());
}

// Derived: "Only active users are allowed to log in to the company" (the ERP 9 security page): the
// program that waits at the sign-in reads the users as they are now, not as it opened them.
#[test]
fn a_user_made_inactive_in_another_program_does_not_sign_in() {
    let (_dir, path, mut one) = secured();
    let mut waiting = Api::open(&path).unwrap();
    one.alter_user(UserId(2), "Data Entry", false).unwrap();
    let refused = waiting.sign_in("Ravi", &pw("ravi-pass")).unwrap_err();
    assert!(refused.to_string().contains("inactive"), "{refused}");
}

// Derived: encrypting the file changes that file only. A backup taken before is the whole company
// as it was, readable by anyone, and so are the raw replies an import left beside the file: both are
// named. A backup taken afterwards is encrypted and is not.
#[test]
fn copies_left_unencrypted_are_named_when_the_company_is_encrypted() {
    let (_dir, path, mut api) = setup();
    assert_eq!(api.plain_copies().unwrap(), Vec::<PathBuf>::new());
    let before = api.back_up_now().unwrap();
    let replies = api.tally_capture_folder();
    std::fs::create_dir(&replies).unwrap();
    let _key = api.encrypt_company("vault-pass").unwrap();
    let after = api.back_up_now().unwrap();
    let copies = api.plain_copies().unwrap();
    assert_eq!(copies.len(), 2, "{copies:?} beside {}", path.display());
    assert!(copies.contains(&before) && copies.contains(&replies));
    assert!(!copies.contains(&after));
}
