//! Wave 2 (S-H): the receipt and payment screens in single-entry layout.
//!
//! Every expected value is derived by hand and the derivation is written next to it. Provenance:
//! `derived` for amounts and sides, the mock `design/mock-v2/index.html` (payment and receipt
//! screen layout, lines 1380-1411) for the layout, and `crates/ledgerly-app/assets/keymap-classic.toml`
//! (lines 20-22 for the voucher keys, line 40 for save) for the keys. The single-entry model
//! follows the mock; the Tally documentation for receipt single entry is not yet checked (the
//! receipt claim is unverified, see the report).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeMap;

use ledgerly_app::Screen;
use ledgerly_app::keymap::{self, Action};
use ledgerly_app::screens::voucher_entry::{
    DraftRow, EntryKind, Field, VoucherDraft, VoucherEntryScreen,
};
use ledgerly_core::{
    Date, DrCr, FinancialYear, GroupId, LedgerId, Outcome, Paise, SignedAmount, StateCode,
    VoucherTypeId,
};
use ledgerly_model::{
    Address, BaseVoucherKind, BillWiseConfig, Books, Company, EntityKind, Features, Group, Ledger,
    Masters, NegativeStockPolicy, NumberingConfig, NumberingMethod, ReservedGroup, RestartPeriod,
    VoucherType,
};
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const RENT: LedgerId = LedgerId(5);
const SHREE: LedgerId = LedgerId(4);
const BILLWISE: LedgerId = LedgerId(6);

const T_JOURNAL: VoucherTypeId = VoucherTypeId(1);
const T_PAYMENT: VoucherTypeId = VoucherTypeId(2);
const T_RECEIPT: VoucherTypeId = VoucherTypeId(7);
const GROUP: GroupId = GroupId(1);
const CASH_GROUP: GroupId = GroupId(2);

const TODAY: Date = date!(2026 - 11 - 21);

fn ledger(id: LedgerId, name: &str) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(GROUP),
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

fn voucher_type(id: VoucherTypeId, name: &str, base: BaseVoucherKind) -> VoucherType {
    VoucherType {
        id,
        name: name.to_owned(),
        base,
        abbreviation: name.chars().take(3).collect(),
        numbering: NumberingConfig {
            method: NumberingMethod::Automatic,
            prevent_renumbering: false,
            prefix: String::new(),
            suffix: String::new(),
            width: 4,
            restart: RestartPeriod::Yearly,
            series: Vec::new(),
            start: 1,
            prefill_zero: true,
        },
        active: true,
        tally: None,
        print_after_save: false,
        renumber: ledgerly_model::Renumbering::Retain,
    }
}

/// S22: a payment's or receipt's account lists only cash and bank ledgers, so the fixture puts
/// `ledgers` under a reserved group (Cash-in-Hand, Bank Accounts) inside Current Assets, as in a
/// real company.
fn reserve(
    masters: &mut Masters,
    id: GroupId,
    name: &str,
    reserved: ReservedGroup,
    ledgers: &[LedgerId],
) {
    masters.groups.insert(
        id,
        Group {
            ineligible_itc: None,
            id,
            name: name.to_owned(),
            aliases: Vec::new(),
            parent: Some(GROUP),
            reserved: Some(reserved),
            nature: None,
            affects_gross_profit: false,
            tally: None,
        },
    );
    for ledger in ledgers {
        if let Some(l) = masters.ledgers.get_mut(ledger) {
            l.group = Some(id);
        }
    }
}

fn books() -> Books {
    let mut masters = Masters::default();
    masters.groups.insert(
        GROUP,
        Group {
            ineligible_itc: None,
            id: GROUP,
            name: "Current Assets".to_owned(),
            aliases: Vec::new(),
            parent: None,
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            tally: None,
        },
    );
    let mut billwise = ledger(BILLWISE, "Kaveri Packaging");
    billwise.bill_wise = Some(BillWiseConfig {
        default_credit_days: Some(30),
    });
    for l in [
        ledger(CASH, "Cash"),
        ledger(SHREE, "Shree Stationers"),
        ledger(RENT, "Rent"),
        billwise,
    ] {
        masters.ledgers.insert(l.id, l);
    }
    reserve(
        &mut masters,
        CASH_GROUP,
        "Cash-in-Hand",
        ReservedGroup::CashInHand,
        &[CASH],
    );
    for t in [
        voucher_type(T_JOURNAL, "Journal", BaseVoucherKind::Journal),
        voucher_type(T_PAYMENT, "Payment", BaseVoucherKind::Payment),
        voucher_type(T_RECEIPT, "Receipt", BaseVoucherKind::Receipt),
    ] {
        masters.voucher_types.insert(t.id, t);
    }
    Books {
        company: Company {
            ineligible_itc_default: None,
            id: ledgerly_core::CompanyId(1),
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
        },
        masters,
        vouchers: BTreeMap::new().into(),
        postings: Vec::new().into(),
        stock_moves: Vec::new().into(),
    }
}

fn fy() -> FinancialYear {
    FinancialYear::april(2026).unwrap()
}

fn open(books: &Books, t: VoucherTypeId) -> VoucherEntryScreen {
    match VoucherEntryScreen::open(books, t, fy(), TODAY).unwrap() {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("unexpectedly unsupported: {u:?}"),
    }
}

fn row(ledger: LedgerId, side: DrCr, amount: &str) -> DraftRow {
    DraftRow {
        ledger: Some(ledgerly_app::screens::voucher_entry::LedgerRef::Chosen(
            ledger,
        )),
        ledger_text: String::new(),
        side,
        amount_text: amount.to_owned(),
        ..DraftRow::empty(DrCr::Dr)
    }
}

#[test]
fn payment_account_is_credited_and_receipt_account_debited() {
    // derived: a payment takes money out of the cash or bank account, so that account is
    // credited; a receipt brings money in, so it is debited.
    let pay = VoucherDraft::new(T_PAYMENT, EntryKind::Payment, "15-4".to_owned());
    assert!(pay.is_single_entry());
    assert_eq!(pay.rows[0].side, DrCr::Cr);

    let rec = VoucherDraft::new(T_RECEIPT, EntryKind::Receipt, "15-4".to_owned());
    assert!(rec.is_single_entry());
    assert_eq!(rec.rows[0].side, DrCr::Dr);

    // Journal stays double entry: the first line is a debit and there is no account line.
    let jn = VoucherDraft::new(T_JOURNAL, EntryKind::Journal, "15-4".to_owned());
    assert!(!jn.is_single_entry());
    assert_eq!(jn.rows[0].side, DrCr::Dr);
}

#[test]
fn the_account_amount_is_the_total_of_the_particulars() {
    // derived: 1000.00 + 250.50 = 1250.50 rupees = 125050 paise. The account line holds no
    // amount of its own; its amount is the particulars total.
    let d = VoucherDraft {
        status: ledgerly_model::VoucherStatus::Regular,
        type_id: T_PAYMENT,
        kind: EntryKind::Payment,
        date_text: "15-4".to_owned(),
        narration: String::new(),
        mode_text: String::new(),
        inst_no_text: String::new(),
        inst_date_text: String::new(),
        double_entry: false,
        number_text: String::new(),
        number_prefill: None,
        registration: ledgerly_app::screens::gstin_choice::GstinChoice::default(),
        rows: vec![
            DraftRow::empty(DrCr::Cr),
            row(RENT, DrCr::Dr, "1000"),
            row(SHREE, DrCr::Dr, "250.50"),
        ],
    };
    assert_eq!(d.particulars_total(), Ok(Some(Paise::new(125_050))));
    assert_eq!(d.line_amount(0), Ok(Some(Paise::new(125_050))));
    // The account is credited with that total, so the lines balance.
    assert_eq!(
        d.balance(),
        Ok(ledgerly_app::screens::voucher_entry::Balance::Balanced)
    );
}

#[test]
fn enter_after_the_account_goes_to_the_particulars() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_PAYMENT);
    assert_eq!(s.focus(), Field::Ledger(0));

    s.set_ledger_text(0, "cash");
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1));
    assert_eq!(s.error_text(), None);
}

#[test]
fn enter_on_an_empty_first_particular_is_an_error() {
    let b = books();
    let m = &b.masters;
    let mut s = open(&b, T_PAYMENT);
    s.set_ledger_text(0, "cash");
    s.submit(m);
    assert_eq!(s.focus(), Field::Ledger(1));

    // Nothing typed on the first particular: Enter must refuse, not skip to the narration.
    s.submit(m);
    assert!(s.error_text().is_some());
    assert_eq!(s.focus(), Field::Ledger(1));
}

#[test]
fn save_is_ctrl_a_in_the_classic_keymap() {
    // keymap-classic.toml line 40: save = ["Ctrl+A", "Ctrl+S"]. The screen reads the key from the
    // keymap; this checks the label the page head shows.
    let map = keymap::classic();
    assert_eq!(map.shortcut_label(Action::Save), Some("Ctrl+A".to_owned()));
}

#[test]
fn the_payment_subtitle_says_single_entry_with_its_key() {
    // keymap-classic.toml line 21: new-payment = ["F5"].
    let b = books();
    let s = open(&b, T_PAYMENT);
    assert_eq!(
        s.subtitle(&ledgerly_app::i18n::Tr::default()),
        Some("F5 · single entry: pick the cash or bank account once, then the ledgers".to_owned())
    );
    assert_eq!(s.page_title(&ledgerly_app::i18n::Tr::default()), "Payment");
}

#[test]
fn a_bill_wise_particular_needs_its_bill_details_in_single_entry_and_on_a_journal() {
    // Changed in s9: payment and receipt now have the bill-wise details (the mock's popup,
    // design/mock-v2/index.html lines 1398-1403), so a bill-wise particular is no longer refused
    // outright there, but it is still never saved without them. derived: a draft whose details
    // were not accepted gives `BillsNeeded` for its line (the sheet numbers a payment's particulars
    // from 1, under the account: line 1, changed in s30 from the row's own index); accepted with nothing typed the
    // whole 10 is On Account (one allocation of the line's amount); a double-entry journal has no
    // such details, so the same ledger there is still Unsupported.
    let b = books();
    let mut d = VoucherDraft {
        status: ledgerly_model::VoucherStatus::Regular,
        type_id: T_PAYMENT,
        kind: EntryKind::Payment,
        date_text: "15-4".to_owned(),
        narration: String::new(),
        rows: vec![row(CASH, DrCr::Cr, "10"), row(BILLWISE, DrCr::Dr, "10")],
        mode_text: String::new(),
        inst_no_text: String::new(),
        inst_date_text: String::new(),
        double_entry: false,
        number_text: String::new(),
        number_prefill: None,
        registration: ledgerly_app::screens::gstin_choice::GstinChoice::default(),
    };
    let err = d
        .build_voucher(&b.masters, fy(), b.company.books_begin)
        .unwrap_err();
    assert_eq!(
        err,
        ledgerly_app::screens::voucher_entry::DraftError::BillsNeeded { line: 1 }
    );
    d.rows[1].bills_done = true;
    let ledgerly_core::Outcome::Value(v) = d
        .build_voucher(&b.masters, fy(), b.company.books_begin)
        .unwrap()
    else {
        panic!("accepted details build");
    };
    let bills = &v.ledger_lines[1].bills;
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].amount.amount, ledgerly_core::Paise::new(1000));
    // Changed in s25: a journal has the bill-wise details too (the mock's `journal.bill-wise`),
    // so the same line is no longer Unsupported there. derived: not accepted, it is
    // `BillsNeeded` for line 2; accepted with nothing typed, the whole 10 is On Account.
    let mut journal = VoucherDraft {
        type_id: T_PAYMENT,
        kind: EntryKind::Journal,
        ..d
    };
    journal.rows[1].bills_done = false;
    assert_eq!(
        journal
            .build_voucher(&b.masters, fy(), b.company.books_begin)
            .unwrap_err(),
        ledgerly_app::screens::voucher_entry::DraftError::BillsNeeded { line: 2 }
    );
    journal.rows[1].bills_done = true;
    let ledgerly_core::Outcome::Value(v) = journal
        .build_voucher(&b.masters, fy(), b.company.books_begin)
        .unwrap()
    else {
        panic!("accepted details build on a journal");
    };
    let bills = &v.ledger_lines[1].bills;
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].kind, ledgerly_model::BillRefKind::OnAccount);
    assert_eq!(bills[0].amount.amount, ledgerly_core::Paise::new(1000));
}
