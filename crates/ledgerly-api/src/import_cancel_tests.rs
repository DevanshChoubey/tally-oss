//! Round s110: an import that cancels a voucher asks what cancelling it here asks, and refuses what
//! only the user may decide; and a voucher the guards refuse does not end an import.
//!
//! Provenance: `derived`. Each record below holds a receipt of Rs 100 as it was: an IRN registers
//! it, a challan paid its tax, a match cleared it at the bank. Cancelled by an import it would be
//! gone and the record would stay, so each refuses. The figures and names are fictional.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_core::{
    BankStatementId, Clock, CompanyId, LedgerId, Outcome, Paise, SignedAmount, StateCode, VoucherId,
};
use ledgerly_model::edoc::{EDocEvent, IrnDocument, IrnRecord, IrnSource};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankMatch, BaseVoucherKind, Company, EntityKind, Features, Ledger, LedgerLine,
    LineRare, MatchKind, NegativeStockPolicy, ReservedGroup, TaxDetails, TaxLedgerKind, Voucher,
    VoucherMode, VoucherRare, VoucherStatus,
};
use ledgerly_store::Event;
use time::OffsetDateTime;
use time::macros::date;

use crate::payroll::form138::{SALARY_CHALLAN_KEY, SalaryChallan, SalaryCover};
use crate::tds::TaxKind;
use crate::tds::payment::{CHALLAN_KEY, Challan, CoveredDeduction};
use crate::{
    AdjustmentKind, AdjustmentReason, Api, Command, ITC_ADJUSTMENT_KEY, ITC_ADJUSTMENT_REASON_KEY,
    SheetPlan, XmlImport,
};

const BANK: LedgerId = LedgerId(101);
const FEES: LedgerId = LedgerId(102);
const HELD: VoucherId = VoucherId(1);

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

fn ledger(id: LedgerId, name: &str, group: ReservedGroup) -> Ledger {
    let group = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(group))
        .unwrap();
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group.id),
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

/// Rs 100 of fees received at the bank.
fn receipt(id: VoucherId) -> Voucher {
    let line = |ledger, amount| LedgerLine {
        rare: LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    };
    let kind = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Receipt)
        .unwrap();
    let amount = Paise::new(10_000);
    Voucher {
        id,
        type_id: kind.id,
        number: Some(id.0.to_string().into()),
        rare: VoucherRare::new(),
        date: date!(2026 - 05 - 02),
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "".into(),
        ledger_lines: vec![
            line(BANK, SignedAmount::dr(amount)),
            line(FEES, SignedAmount::cr(amount)),
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

/// Another voucher that holds `value` under `key`.
fn payment(key: &str, value: String) -> Event {
    let mut v = receipt(VoucherId(2));
    v.rare.extra.insert(key.to_owned(), value);
    Event::VoucherPosted(v)
}

/// A company with a bank and a fees ledger.
fn open(dir: &Path) -> Api {
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = Api::create(&dir.join("c.ledgerly"), &company(), clock).unwrap();
    for l in [
        ledger(BANK, "City Bank", ReservedGroup::BankAccounts),
        ledger(FEES, "Fees", ReservedGroup::IndirectIncomes),
    ] {
        api.execute(Command::CreateLedger(l)).unwrap();
    }
    api
}

/// Why an import may not cancel the receipt once `event` is recorded.
fn refusal(event: Option<Event>) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    let mut api = open(dir.path());
    let actor = api.actor().clone();
    let posted = Event::VoucherPosted(receipt(HELD));
    api.commit_as(&[posted], &actor).unwrap();
    if let Some(event) = event {
        api.commit_as(&[event], &actor).unwrap();
    }
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let before = books.vouchers.get(&HELD).unwrap();
    let after = ledgerly_engine::vouchers::cancelled_form(before);
    match api
        .import_guards(&Command::AlterVoucher(after), &books)
        .unwrap()
    {
        Outcome::Value(_) => None,
        Outcome::Unsupported(u) => Some(u.reason),
    }
}

#[test]
fn a_voucher_nothing_holds_may_be_cancelled() {
    assert_eq!(refusal(None), None);
}

#[test]
fn an_active_irn_refuses() {
    let irn = "a".repeat(64);
    let event = Event::EDocRecorded(EDocEvent::IrnRecorded {
        voucher: HELD,
        record: IrnRecord {
            irn: irn.clone(),
            ack_no: 1,
            ack_at: OffsetDateTime::UNIX_EPOCH,
            signed_qr: None,
            source: IrnSource::Manual,
            document: IrnDocument {
                doc_type: "INV".to_owned(),
                doc_no: "1".to_owned(),
                doc_date: date!(2026 - 05 - 02),
                total: Paise::new(10_000),
                json: "{}".to_owned(),
            },
            ewb: None,
        },
    });
    assert!(refusal(Some(event)).unwrap().contains(&irn));
}

#[test]
fn a_deduction_paid_by_a_challan_refuses() {
    let challan = Challan {
        tax: TaxKind::Tds,
        period_from: date!(2026 - 05 - 01),
        period_to: date!(2026 - 05 - 31),
        bsr_code: None,
        challan_number: None,
        challan_date: None,
        cheque_number: None,
        cheque_date: None,
        covers: vec![CoveredDeduction {
            voucher: HELD,
            duty_ledger: FEES,
            amount: Paise::new(1_000),
            nature: None,
        }],
        deposit: None,
    };
    let event = payment(CHALLAN_KEY, serde_json::to_string(&challan).unwrap());
    let why = refusal(Some(event)).unwrap();
    assert!(why.contains("stat payment 2"), "{why}");
}

#[test]
fn a_salary_whose_tax_is_paid_refuses() {
    let challan = SalaryChallan {
        period_from: date!(2026 - 05 - 01),
        period_to: date!(2026 - 05 - 31),
        bsr_code: None,
        challan_number: None,
        challan_date: None,
        interest: Paise::ZERO,
        fee: Paise::ZERO,
        covers: vec![SalaryCover {
            voucher: HELD,
            employee: ledgerly_payroll::masters::EmployeeId(1),
            amount: Paise::new(1_000),
        }],
    };
    let event = payment(SALARY_CHALLAN_KEY, serde_json::to_string(&challan).unwrap());
    let why = refusal(Some(event)).unwrap();
    assert!(why.contains("salary tax payment 2"), "{why}");
}

#[test]
fn a_bank_match_refuses() {
    let event = Event::MatchConfirmed(BankMatch {
        statement: BankStatementId(1),
        statement_lines: vec![4],
        vouchers: vec![HELD],
        kind: MatchKind::Manual,
        bank_date: date!(2026 - 05 - 03),
        ledger: Some(BANK),
    });
    let why = refusal(Some(event)).unwrap();
    assert!(why.contains("statement line 4"), "{why}");
}

const INPUT_IGST: LedgerId = LedgerId(103);

/// [`open`] with an input IGST ledger and no credit reversed, so no reclaim has room.
fn nothing_reversed(dir: &Path) -> Api {
    let mut api = open(dir);
    let mut igst = ledger(INPUT_IGST, "Input IGST", ReservedGroup::DutiesAndTaxes);
    igst.tax = Some(TaxDetails {
        kind: TaxLedgerKind::Igst,
        rate_percent: None,
    });
    api.execute(Command::CreateLedger(igst)).unwrap();
    api
}

fn saved(api: &Api) -> usize {
    match api.books().unwrap() {
        Outcome::Value(b) => b.vouchers.len(),
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

// derived: of three vouchers the second reclaims Rs 100 of credit and none was reversed, so there is
// nothing to reclaim: it is listed, and the first and the third are in the books.
#[test]
fn a_reclaim_above_what_was_reversed_does_not_end_an_xml_import() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = nothing_reversed(dir.path());
    let voucher = |kind: &str, number: &str, debit: &str, marks: &str| {
        let line = |name: &str, deemed: &str, amount: &str| {
            format!(
                "<LEDGERENTRIES.LIST><LEDGERNAME>{name}</LEDGERNAME>\
                 <ISDEEMEDPOSITIVE>{deemed}</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT>\
                 </LEDGERENTRIES.LIST>"
            )
        };
        format!(
            "<VOUCHER VCHTYPE=\"{kind}\"><GUID>{number}</GUID><DATE>20260502</DATE>\
             <VOUCHERTYPENAME>{kind}</VOUCHERTYPENAME><VOUCHERNUMBER>{number}</VOUCHERNUMBER>\
             {marks}{}{}</VOUCHER>",
            line(debit, "Yes", "-100.00"),
            line("Fees", "No", "100.00"),
        )
    };
    let marks = format!(
        "<{ITC_ADJUSTMENT_KEY}>{}</{ITC_ADJUSTMENT_KEY}>\
         <{ITC_ADJUSTMENT_REASON_KEY}>{}</{ITC_ADJUSTMENT_REASON_KEY}>",
        AdjustmentKind::Reclaim.mark(),
        AdjustmentReason::Other.mark(),
    );
    let body = [
        voucher("Receipt", "R-1", "City Bank", ""),
        voucher("Journal", "J-1", "Input IGST", &marks),
        voucher("Receipt", "R-2", "City Bank", ""),
    ]
    .concat();
    let file = dir.path().join("vouchers.xml");
    std::fs::write(
        &file,
        format!(
            "<ENVELOPE><BODY><IMPORTDATA><REQUESTDATA><TALLYMESSAGE>{body}</TALLYMESSAGE>\
             </REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"
        ),
    )
    .unwrap();
    let s = match api
        .import_tally_xml_file(XmlImport::default_transactions(), &file)
        .unwrap()
    {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!((s.created, s.errors), (2, 1), "{s}");
    assert!(s.exceptions[0].object.contains("J-1"), "{s}");
    assert!(s.exceptions[0].reason.contains("reclaim"), "{s}");
    assert_eq!(saved(&api), 2);
}

// derived: the same three as rows 2, 4 and 6 of a sheet.
#[test]
fn a_reclaim_above_what_was_reversed_does_not_end_a_sheet_import() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = nothing_reversed(dir.path());
    let unnumbered = || {
        let mut v = receipt(VoucherId(0));
        v.number = None;
        v
    };
    let mut reclaim = unnumbered();
    reclaim.type_id = default_voucher_types()
        .into_iter()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id;
    reclaim.ledger_lines[0].ledger = INPUT_IGST;
    for (key, mark) in [
        (ITC_ADJUSTMENT_KEY, AdjustmentKind::Reclaim.mark()),
        (ITC_ADJUSTMENT_REASON_KEY, AdjustmentReason::Other.mark()),
    ] {
        reclaim.rare.extra.insert(key.to_owned(), mark.to_owned());
    }
    let plan = SheetPlan {
        vouchers: vec![(2, unnumbered()), (4, reclaim), (6, unnumbered())],
        ..SheetPlan::default()
    };
    let s = match api.run_plan(plan).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    assert_eq!((s.created, s.exceptions.len()), (2, 1), "{s:?}");
    assert_eq!(s.exceptions[0].row, 4);
    assert_eq!(saved(&api), 2);
}
