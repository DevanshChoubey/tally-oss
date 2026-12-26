//! The states of round s111: TDS on an advance with its GST, the bank line's TDS questions, the
//! imported vouchers' button, and the payroll forms' new sections.

use ledgerly_api::Command;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::rules::DeductorOffice;
use ledgerly_core::SignedAmount;
use ledgerly_model::BillWiseConfig;
use ledgerly_sample::tds::{CONTRACT_CHARGES, CONTRACTOR, TDS_ON_CONTRACTS};
use time::macros::date;

use super::{
    Api, BaseVoucherKind, Fixture, Key, Modifiers, NONE, Paise, Path, Shot, line, ok,
    payroll_filed_file, run, shot, tds_file, voucher,
};

const PALETTE: (Key, Modifiers) = (Key::K, Modifiers::COMMAND);
const ENTER: (Key, Modifiers) = (Key::Enter, NONE);

/// The TDS sample with Deccan Civil Contractors kept bill by bill.
pub(super) fn tds_bill_wise_file(dir: &Path) -> Api {
    let mut api = tds_file(dir, true);
    let books = ok(api.books().unwrap());
    let mut party = books.masters.ledgers.get(&CONTRACTOR).unwrap().clone();
    party.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    run(&mut api, Command::AlterLedger(party));
    api
}

/// The TDS sample with two journals of September 2026 posted as an import posts them, with no
/// working: one whose tax is 2% of its bill, and one whose tax is not.
pub(super) fn tds_imported_file(dir: &Path) -> Api {
    let mut api = tds_file(dir, true);
    let rupees = |n: i64| Paise::new(n * 100);
    for (id, day, gross, tax) in [
        (101, date!(2026 - 09 - 21), 50_000, 1_000),
        (102, date!(2026 - 09 - 24), 60_000, 900),
    ] {
        let lines = vec![
            line(CONTRACT_CHARGES, SignedAmount::dr(rupees(gross))),
            line(TDS_ON_CONTRACTS, SignedAmount::cr(rupees(tax))),
            line(CONTRACTOR, SignedAmount::cr(rupees(gross - tax))),
        ];
        run(
            &mut api,
            Command::PostVoucher(voucher(id, BaseVoucherKind::Journal, day, lines)),
        );
    }
    api
}

/// The payroll sample with its tax paid, its office a Government one depositing by book entry.
pub(super) fn payroll_book_entry_file(dir: &Path) -> Api {
    let mut api = payroll_filed_file(dir);
    let mut details = api.deductor_details(TaxKind::Tds).unwrap().unwrap();
    details.office = DeductorOffice::Government;
    details.government_challan = Some(false);
    ok(api
        .set_deductor_details(TaxKind::Tds, Some(&details))
        .unwrap());
    api
}

pub(super) fn shots() -> Vec<Shot> {
    let mut all = advances();
    all.extend(bank_line());
    all.extend(tds());
    all.extend(payroll());
    all
}

/// The mock's payment: `rupees` from the Bhima account to Deccan Civil Contractors on the Advance
/// reference ADV-1, the Alt+J card open with contractors chosen.
fn advance(state: &'static str, rupees: &'static str) -> Shot {
    shot(state, &[(Key::F5, NONE)])
        .on(Fixture::TdsAdvance)
        .type_text("Bhima")
        .press(&[ENTER])
        .type_text("Deccan")
        .press(&[ENTER])
        .type_text(rupees)
        .press(&[ENTER])
        .wait(60)
        .type_text("Advance")
        .press(&[ENTER])
        .type_text("ADV-1")
        .press(&[ENTER; 4])
        .wait(20)
        .press(&[(Key::J, Modifiers::ALT)])
        .wait(20)
        // The tool's first click after the bill-wise details is not taken; the second is.
        .click_named("Payments to contractors")
        .wait(20)
        .click_named("Payments to contractors")
        .wait(10)
}

/// Alt+J on a payment with an Advance reference (rounds s98 and s111).
fn advances() -> Vec<Shot> {
    vec![
        advance("payment.advance-tds", "50000").click_named("Without GST"),
        advance("payment.advance-tds-below", "20000").click_named("Without GST"),
        // 59,000.00 with 9,000.00 of GST in it: the tax is on 50,000.00.
        advance("payment.advance-tds-gst", "59000")
            .click_named("With GST in it")
            .wait(10)
            .click_named("GST in it, as the agreement shows separately")
            .type_text("9000"),
        advance("payment.advance-tds-gst-missing", "59000").click_named("With GST in it"),
    ]
}

/// The dialog of `bank.create-voucher` with its TDS box ticked.
fn bank_tds(state: &'static str) -> Shot {
    let bank = "Bank reconciliation: Saptagiri Commercial Bank A/c";
    shot(state, &[PALETTE])
        .query("Bank Reconciliation")
        .then(&[ENTER])
        .seek("Saptagiri Commercial Bank A/c")
        .press(&[ENTER])
        .wait(30)
        .expect(bank, None)
        .press(&[(Key::J, NONE); 4])
        .press(&[(Key::C, Modifiers::ALT)])
        .wait(5)
        .type_text("Staff welfare")
        .click_named("TDS was deducted from this payment, made before the bill")
        .wait(10)
}

fn bank_line() -> Vec<Shot> {
    vec![
        bank_tds("bank.create-voucher-tds"),
        bank_tds("bank.create-voucher-tds-refused")
            .click_named("Payments to contractors")
            .click_named("With GST in it")
            .wait(5)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30),
    ]
}

/// The TDS sample's screen on the tab of `key`.
fn tds_tab(state: &'static str, on: Fixture, key: Key) -> Shot {
    shot(state, &[PALETTE])
        .on(on)
        .query("TDS and TCS")
        .then(&[ENTER])
        .wait(30)
        .press(&[(key, NONE)])
        .wait(30)
}

fn tds() -> Vec<Shot> {
    vec![
        // The quarter's two imported journals have no working: the button works it out.
        tds_tab("tds.return-imported", Fixture::TdsImported, Key::Num3),
        // One is stored; the other's tax is not as worked out and is named.
        tds_tab("tds.return-imported-done", Fixture::TdsImported, Key::Num3)
            .click_named("Work out tax on imported vouchers")
            .wait(60),
    ]
}

/// The payroll sample's employee creation, the name typed.
fn employee(state: &'static str) -> Shot {
    let mut s = shot(state, &[PALETTE])
        .on(Fixture::Payroll)
        .query("Payroll")
        .then(&[ENTER])
        .wait(30)
        .press(&[(Key::Num7, NONE)])
        .wait(30);
    for _ in 0..4 {
        s = s.press(&[(Key::ArrowRight, Modifiers::ALT)]).wait(10);
    }
    s.press(&[(Key::C, Modifiers::ALT)])
        .wait(10)
        .type_text("Sunita Kale")
}

fn payroll() -> Vec<Shot> {
    vec![
        employee("payroll.employee-previous")
            .click_named_scrolling("1. Tax year (as 2026-27)", "Under")
            .type_text("2026-27")
            .press(&[(Key::Tab, NONE)])
            .type_text("360000")
            .press(&[(Key::Tab, NONE)])
            .type_text("12000")
            .scroll_until_shown("1. Monthly rent", 1, "1. Tax deducted"),
        employee("payroll.employee-claims")
            .click_named_scrolling("1. Place of residence", "Under")
            .wait(10),
        shot("payroll.salary-challan-book-entry", &[PALETTE])
            .on(Fixture::PayrollBookEntry)
            .query("Payroll")
            .then(&[ENTER])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(60)
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[ENTER])
            .wait(10),
    ]
}
