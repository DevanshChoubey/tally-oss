//! S23: exporting the company to the XML import form and reading it back (gap report blocker 6).
//!
//! Provenance. Every figure is `derived` by hand: the company is built here from fictional
//! masters and vouchers, and the expectation is that the S22 file import
//! (<https://help.tallysolutions.com/import-data-from-xml-or-json/>, read 2026-11-27) reads the
//! exported files back into the same books: the same groups under the same parents, the same
//! ledgers with the same opening balances and bill-wise settings, and the same vouchers with the
//! same lines and bills, compared by name. Nothing is `observed`: no file from here was given to
//! the other program, so whether it accepts them is `pending`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::fmt::Debug;
use std::path::Path;

use ledgerly_api::{
    Api, ApiError, Command, MasterBehaviour, Password, VoucherBehaviour, XmlImport,
};
use ledgerly_core::{
    Clock, CompanyId, DrCr, GroupId, LedgerId, Outcome, Paise, Period, SignedAmount, StateCode,
    VoucherId,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Books, Company,
    EntityKind, Features, Group, Ledger, LedgerLine, NegativeStockPolicy, ReservedGroup, Voucher,
    VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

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
        name: "Round Trip Traders".to_owned(),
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

fn new_company(dir: &Path, name: &str) -> Api {
    ok(Api::create_company(&dir.join(name), &company(), clock()))
}

fn reserved(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn vtype(base: BaseVoucherKind) -> ledgerly_core::VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == base)
        .unwrap()
        .id
}

const BRANCH: GroupId = GroupId(500);
const ASHA: LedgerId = LedgerId(100);
const KIRAN: LedgerId = LedgerId(101);
const SALES: LedgerId = LedgerId(102);
const RENT: LedgerId = LedgerId(103);
const BANK: LedgerId = LedgerId(104);

fn ledger(id: LedgerId, name: &str, group: GroupId, opening: SignedAmount) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group),
        opening,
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

fn line(ledger: LedgerId, side: DrCr, paise: i64, bills: Vec<BillAllocation>) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount: SignedAmount {
            amount: Paise::new(paise),
            side,
        },
        bills: bills.into(),
        cost: Vec::new().into(),
    }
}

fn bill(kind: BillRefKind, name: &str, amount: SignedAmount) -> BillAllocation {
    BillAllocation {
        kind,
        name: name.to_owned(),
        due_date: None,
        credit_days: None,
        amount,
    }
}

fn voucher(
    base: BaseVoucherKind,
    number: &str,
    date: time::Date,
    status: VoucherStatus,
    lines: Vec<LedgerLine>,
) -> Voucher {
    Voucher {
        id: VoucherId(u64::from(number.bytes().map(u32::from).sum::<u32>())),
        type_id: vtype(base),
        number: Some(number.to_owned().into()),
        rare: ledgerly_model::VoucherRare::new(),
        date,
        status,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: format!("voucher {number}").into(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// Company A: a Branch Debtors group under Sundry Debtors; Asha (bill-wise, Rs 1,500 Dr opening)
/// and Kiran (not bill-wise) under it; Sales, Rent and a bank ledger with Rs 20,000.50 Dr opening;
/// a sale to Asha of Rs 1,000 with a New Ref bill, a receipt of Rs 600 against it, a rent payment
/// of Rs 2,500.75, and an optional journal.
fn company_a(dir: &Path) -> Api {
    let mut api = new_company(dir, "a.ledgerly");
    ok(api.execute(Command::CreateGroup(Group {
        id: BRANCH,
        name: "Branch Debtors".to_owned(),
        aliases: Vec::new(),
        parent: Some(reserved(ReservedGroup::SundryDebtors)),
        reserved: None,
        nature: None,
        affects_gross_profit: false,
        ineligible_itc: None,
        tally: None,
    })));
    let mut asha = ledger(
        ASHA,
        "Asha Traders",
        BRANCH,
        SignedAmount::dr(Paise::new(150_000)),
    );
    asha.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    let kiran = ledger(KIRAN, "Kiran & Sons", BRANCH, SignedAmount::dr(Paise::ZERO));
    let sales = ledger(
        SALES,
        "Sales",
        reserved(ReservedGroup::SalesAccounts),
        SignedAmount::cr(Paise::ZERO),
    );
    let rent = ledger(
        RENT,
        "Rent",
        reserved(ReservedGroup::IndirectExpenses),
        SignedAmount::dr(Paise::ZERO),
    );
    let bank = ledger(
        BANK,
        "City Bank",
        reserved(ReservedGroup::BankAccounts),
        SignedAmount::dr(Paise::new(2_000_050)),
    );
    for l in [asha, kiran, sales, rent, bank] {
        ok(api.execute(Command::CreateLedger(l)));
    }
    post_vouchers(&mut api);
    api
}

/// The four vouchers of company A.
fn post_vouchers(api: &mut Api) {
    let sale = voucher(
        BaseVoucherKind::Sales,
        "S-1",
        date!(2026 - 05 - 02),
        VoucherStatus::Regular,
        vec![
            line(
                ASHA,
                DrCr::Dr,
                100_000,
                vec![bill(
                    BillRefKind::New,
                    "S-1",
                    SignedAmount::dr(Paise::new(100_000)),
                )],
            ),
            line(SALES, DrCr::Cr, 100_000, Vec::new()),
        ],
    );
    let receipt = voucher(
        BaseVoucherKind::Receipt,
        "R-1",
        date!(2026 - 05 - 20),
        VoucherStatus::Regular,
        vec![
            line(BANK, DrCr::Dr, 60_000, Vec::new()),
            line(
                ASHA,
                DrCr::Cr,
                60_000,
                vec![bill(
                    BillRefKind::Against,
                    "S-1",
                    SignedAmount::cr(Paise::new(60_000)),
                )],
            ),
        ],
    );
    let payment = voucher(
        BaseVoucherKind::Payment,
        "P-1",
        date!(2026 - 06 - 01),
        VoucherStatus::Regular,
        vec![
            line(RENT, DrCr::Dr, 250_075, Vec::new()),
            line(BANK, DrCr::Cr, 250_075, Vec::new()),
        ],
    );
    let optional = voucher(
        BaseVoucherKind::Journal,
        "J-1",
        date!(2026 - 06 - 15),
        VoucherStatus::Optional,
        vec![
            line(KIRAN, DrCr::Dr, 12_345, Vec::new()),
            line(SALES, DrCr::Cr, 12_345, Vec::new()),
        ],
    );
    let sale = Voucher {
        party: Some(ASHA),
        ..sale
    };
    let receipt = Voucher {
        party: Some(ASHA),
        ..receipt
    };
    for v in [sale, receipt, payment, optional] {
        ok(api.execute(Command::PostVoucher(v)));
    }
}

fn books(api: &Api) -> Books {
    ok(api.books())
}

/// An amount as signed paise, debit positive: a zero has no side.
fn signed(a: SignedAmount) -> i64 {
    match a.side {
        DrCr::Dr => a.amount.get(),
        DrCr::Cr => -a.amount.get(),
    }
}

/// Books compared by name: groups with their parents, ledgers with group, opening and bill-wise
/// setting, and vouchers with type, date, number, status, narration, lines and bills.
///
/// `imported` reads a voucher's number from `extra["VOUCHERNUMBER"]`: the import FAQ
/// (<https://help.tallysolutions.com/import-data-faq/>, read 2026-11-27) says a voucher type with
/// automatic numbering numbers imported vouchers itself, and the S22 import keeps the file's
/// number there.
fn by_name(b: &Books, imported: bool) -> (Vec<String>, Vec<String>, Vec<String>) {
    let group = |id: Option<GroupId>| {
        id.and_then(|id| b.masters.groups.get(&id))
            .map_or_else(|| "Primary".to_owned(), |g| g.name.clone())
    };
    let ledger = |id: LedgerId| b.masters.ledgers[&id].name.clone();
    let mut groups: Vec<String> = b
        .masters
        .groups
        .values()
        .map(|g| format!("{} < {}", g.name, group(g.parent)))
        .collect();
    groups.sort();
    let mut ledgers: Vec<String> = b
        .masters
        .ledgers
        .values()
        .map(|l| {
            format!(
                "{} < {} opening {} bill-wise {} cost {}",
                l.name,
                group(l.group),
                signed(l.opening),
                l.bill_wise.is_some(),
                l.cost_centres_applicable
            )
        })
        .collect();
    ledgers.sort();
    let mut vouchers: Vec<String> = b
        .vouchers
        .values()
        .map(|v| {
            let lines: Vec<String> = v
                .ledger_lines
                .iter()
                .map(|l| format!("{} {:?} bills {:?}", ledger(l.ledger), l.amount, l.bills))
                .collect();
            format!(
                "{} {} {:?} {:?} {:?} '{}' {lines:?}",
                v.date,
                b.masters.voucher_types[&v.type_id].name,
                if imported {
                    v.rare.extra.get("VOUCHERNUMBER").cloned()
                } else {
                    v.number.as_deref().map(str::to_owned)
                },
                v.status,
                v.mode,
                v.narration
            )
        })
        .collect();
    vouchers.sort();
    (groups, ledgers, vouchers)
}

#[test]
fn an_exported_company_reads_back_into_a_new_company_as_the_same_books() {
    let dir = tempfile::tempdir().unwrap();
    let a = company_a(dir.path());
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    let summary = ok(a.export_tally_xml(&out));
    // derived: 4 vouchers were posted and none has inventory lines.
    assert_eq!(summary.vouchers, 4);
    assert_eq!(summary.left_out, Vec::new());

    let mut b = new_company(dir.path(), "b.ledgerly");
    let masters = ok(b.import_tally_xml_file(
        XmlImport::Masters(MasterBehaviour::ModifyWithNewData),
        &summary.masters_path,
    ));
    assert_eq!(masters.errors, 0, "{:?}", masters.exceptions);
    let vouchers = ok(b.import_tally_xml_file(
        XmlImport::Transactions(VoucherBehaviour::default()),
        &summary.vouchers_path,
    ));
    assert_eq!(vouchers.errors, 0, "{:?}", vouchers.exceptions);
    assert_eq!(vouchers.created, 4);

    let (ga, la, va) = by_name(&books(&a), false);
    let (gb, lb, vb) = by_name(&books(&b), true);
    assert_eq!(gb, ga);
    assert_eq!(lb, la);
    assert_eq!(vb, va);
}

#[test]
fn what_the_form_cannot_carry_is_listed_not_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = company_a(dir.path());
    let mut v = voucher(
        BaseVoucherKind::Sales,
        "S-2",
        date!(2026 - 07 - 01),
        VoucherStatus::Regular,
        vec![
            line(KIRAN, DrCr::Dr, 5_000, Vec::new()),
            line(SALES, DrCr::Cr, 5_000, Vec::new()),
        ],
    );
    v.reference = Some("PO-77".into());
    // Round s79: the reference is written and read back, so it is no longer left out; the supply
    // date still is.
    v.rare.supply_date = Some(date!(2026 - 06 - 30));
    v.party = Some(KIRAN);
    ok(a.execute(Command::PostVoucher(v)));
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    let summary = ok(a.export_tally_xml(&out));
    assert_eq!(summary.vouchers, 5);
    assert!(
        summary
            .left_out
            .iter()
            .any(|l| l.object.contains("S-2") && l.reason.contains("supply or payment date")),
        "{:?}",
        summary.left_out
    );
    assert!(
        !summary
            .left_out
            .iter()
            .any(|l| l.reason.contains("supplier reference")),
        "{:?}",
        summary.left_out
    );
}

// Round s110, derived: a budget is in no master or voucher, so the files cannot hold it and the list
// says so. Taken away again it is not in the list.
#[test]
fn records_that_are_no_master_or_voucher_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = company_a(dir.path());
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    assert_eq!(ok(a.export_tally_xml(&out)).left_out, Vec::new());
    let year = Period::new(date!(2026 - 04 - 01), date!(2027 - 03 - 31)).unwrap();
    ok(a.add_budget("Year plan", None, year));
    let listed: Vec<String> = ok(a.export_tally_xml(&out))
        .left_out
        .into_iter()
        .map(|l| l.object)
        .collect();
    assert_eq!(listed, ["budgets"]);
    ok(a.remove_budget("Year plan"));
    assert_eq!(ok(a.export_tally_xml(&out)).left_out, Vec::new());
}

// Round s110, derived: the vouchers cannot be written, as a folder has their name, so the masters of
// the earlier export stay as they were and no part of a file is left.
#[test]
fn an_export_that_fails_leaves_the_earlier_files_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let a = company_a(dir.path());
    let out = dir.path().join("export");
    std::fs::create_dir_all(out.join("vouchers.xml")).unwrap();
    std::fs::write(out.join("masters.xml"), "earlier").unwrap();
    match a.export_tally_xml(&out) {
        Err(ApiError::FileExport { path, .. }) => assert_eq!(path, out.join("vouchers.xml")),
        other => panic!("expected the export to fail, got {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(out.join("masters.xml")).unwrap(),
        "earlier"
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
}

#[test]
fn a_user_without_the_right_to_print_reports_cannot_export() {
    // derived: Data Entry is a predefined level; a level whose Disallow list holds Print of
    // reports cannot write the export, which holds every figure in the books.
    let dir = tempfile::tempdir().unwrap();
    let mut a = company_a(dir.path());
    let admin = Password::new("admin pass 1");
    a.enable_security("Admin", &admin).unwrap();
    let mut level = ledgerly_api::security::SecurityLevel::predefined()
        .into_iter()
        .find(|l| l.name == ledgerly_api::security::DATA_ENTRY)
        .unwrap();
    level.name = "No Print".to_owned();
    level.disallow.push(ledgerly_api::security::Rule {
        facility: ledgerly_api::security::Facility::Reports,
        access: ledgerly_api::security::Access::Print,
    });
    a.save_security_level(&level).unwrap();
    a.create_user("Clerk", "No Print", &Password::new("clerk pass 1"))
        .unwrap();
    a.sign_out();
    a.sign_in("Clerk", &Password::new("clerk pass 1")).unwrap();
    let out = dir.path().join("export");
    std::fs::create_dir(&out).unwrap();
    assert!(matches!(
        a.export_tally_xml(&out),
        Err(ApiError::AccessDenied(_))
    ));
    assert!(!out.join(ledgerly_api::MASTERS_FILE).exists());
}
