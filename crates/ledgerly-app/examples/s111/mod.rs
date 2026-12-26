//! The states of round s111: the GSTINs of a company and the row that asks for one on a voucher, a
//! bank line that may be in the books already, and the statements and letters of a party.

use ledgerly_api::{Api, Command};
use ledgerly_app::screens::voucher_entry::UNASSIGNED_VOUCHER_ID;
use ledgerly_core::{Outcome, Paise, SignedAmount};
use ledgerly_model::{BankAllocation, BaseVoucherKind, InstrumentKind};

use super::{
    Fixture, Key, Modifiers, NONE, Path, SI_NARRATION, Shot, date, debtors_ledger,
    godavari_company_file, godavari_invoice, gstin, run, shot, three_lines,
};

/// The company's second GSTIN in the mock (`GSTIN2`), in Karnataka.
const SECOND: &str = "29ZZZZZ0000Z1ZM";
/// The first with the Karnataka code's check character wrong, as the mock's `refused` types it.
const REFUSED: &str = "29ZZZZZ0000Z1ZA";

/// The sample company with Actual and Billed quantities on.
pub(super) fn billed_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are read")
    };
    let mut company = books.company.clone();
    company.features.actual_billed = true;
    match api.alter_company(&company) {
        Ok(Outcome::Value(())) => api,
        other => panic!("the feature is not set: {other:?}"),
    }
}

/// A sale of 12 sprayers of which 10 are billed, and an ordinary line under it.
fn billed() -> Shot {
    let enter = (Key::Enter, NONE);
    godavari_invoice("sales-invoice.billed", "Shree Ganesh", "27", "")
        .type_text("Hand sprayer")
        .press(&[enter])
        .type_text("12")
        .press(&[enter])
        .type_text("10")
        .press(&[enter])
        .type_text("1080")
        .press(&[enter])
        .type_text("Brass nozzle")
        .press(&[enter])
        .type_text("67")
        .press(&[enter, enter])
        .type_text("505")
        .press(&[enter])
        .expect("Sales invoice", None)
        .on(Fixture::GodavariBilled)
}

const PALETTE: (Key, Modifiers) = (Key::K, Modifiers::COMMAND);
const TAB: (Key, Modifiers) = (Key::Tab, NONE);
const BANK_TITLE: &str = "Bank reconciliation: Saptagiri Commercial Bank A/c";

pub(super) fn shots() -> Vec<Shot> {
    let mut all = gstins();
    all.push(in_books());
    all.extend(gstin_rows());
    all.extend(letters());
    all.push(billed());
    all
}

/// The sample company with a second GSTIN in force from 1 Nov 2026, locked to its first day only, so
/// the GSTIN can be recorded on the vouchers of April to October.
pub(super) fn two_gstins_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    run(&mut api, Command::LockPeriod(date!(2026 - 04 - 01)));
    match api.add_gst_registration(&gstin("29ZZZZZ0000Z1Z"), date!(2026 - 11 - 01), false) {
        Ok(Outcome::Value(())) => api,
        other => panic!("the second GSTIN is not added: {other:?}"),
    }
}

/// The sample company with a payment of 2,340.00 to Staff welfare on 16 Nov 2026 whose bank date
/// was given by hand: the amount and the day of the statement's ANNAPURNA CANTEEN line.
pub(super) fn in_books_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are read")
    };
    let named = |name: &str| {
        let mut ledgers = books.masters.ledgers.values();
        ledgers.find(|l| l.name == name).unwrap().id
    };
    let (bank, welfare) = (
        named("Saptagiri Commercial Bank A/c"),
        named("Staff welfare"),
    );
    let types = &books.masters.voucher_types;
    let payment = |v: &&ledgerly_model::Voucher| {
        types.get(&v.type_id).map(|t| t.base) == Some(BaseVoucherKind::Payment)
            && v.ledger_lines.len() == 2
            && v.ledger_lines.iter().any(|l| l.ledger == bank)
    };
    let mut voucher = books.vouchers.values().find(payment).unwrap().clone();
    let on = date!(2026 - 11 - 16);
    voucher.id = UNASSIGNED_VOUCHER_ID;
    voucher.number = None;
    voucher.date = on;
    voucher.party = None;
    voucher.narration = "Canteen, Annapurna".into();
    for line in &mut voucher.ledger_lines {
        line.bills = Vec::new().into();
        line.cost = Vec::new().into();
        if line.ledger == bank {
            line.amount = SignedAmount::cr(Paise::new(234_000));
            line.rare.bank = Some(BankAllocation {
                instrument: InstrumentKind::Upi,
                instrument_number: None,
                instrument_date: None,
                bank_date: Some(on),
                favouring: None,
            });
        } else {
            line.ledger = welfare;
            line.amount = SignedAmount::dr(Paise::new(234_000));
        }
    }
    run(&mut api, Command::PostVoucher(voucher));
    api
}

/// The GSTINs of the company, from Company details.
fn gstins() -> Vec<Shot> {
    const TITLE: &str = "GSTINs of the company";
    let open = |id| {
        shot(id, &[(Key::K, Modifiers::ALT)])
            .wait(30)
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(30)
            .expect(TITLE, None)
    };
    let typed = |id, number| {
        open(id)
            .click_named("GSTIN")
            .type_text(number)
            .press(&[TAB])
            .type_text("1 Nov 2026")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect(TITLE, None)
    };
    let counted = |id| {
        open(id)
            .on(Fixture::GodavariTwoGstins)
            .click_named("From")
            .type_text("1 Apr 2026")
            .press(&[TAB])
            .type_text("31 Oct 2026")
            .press(&[TAB])
            .type_text("27")
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(60)
    };
    vec![
        open("gst-registrations.one"),
        typed("gst-registrations.refused", REFUSED),
        typed("gst-registrations.added", SECOND),
        counted("gst-registrations.counted").expect(TITLE, None),
        counted("gst-registrations.recorded")
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(120)
            .expect(TITLE, None),
    ]
}

/// Alt+C on the ANNAPURNA CANTEEN line, which a voucher given its bank date by hand may stand for.
fn in_books() -> Shot {
    shot("bank.in-books", &[PALETTE])
        .query("Bank Reconciliation")
        .then(&[(Key::Enter, NONE)])
        .seek("Saptagiri Commercial Bank A/c")
        .press(&[(Key::Enter, NONE)])
        .wait(30)
        .expect(BANK_TITLE, None)
        .press(&[(Key::J, NONE); 4])
        .press(&[(Key::C, Modifiers::ALT)])
        .wait(5)
        .type_text("Staff welfare")
        .on(Fixture::GodavariInBooks)
}

/// The row under a voucher's head that asks which GSTIN it belongs to.
fn gstin_rows() -> Vec<Shot> {
    let sale = |id| {
        three_lines(godavari_invoice(id, "Shree Ganesh", "27", "SGT/PO/1131"))
            .press(&[(Key::Enter, NONE)])
            .type_text(SI_NARRATION)
            .on(Fixture::GodavariTwoGstins)
    };
    vec![
        sale("sales-invoice.gstin-choose"),
        sale("sales-invoice.gstin-chosen")
            .press(&[(Key::F3, Modifiers::ALT)])
            .wait(30),
        shot("payment.gstin-choose", &[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("NEFT")
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("6500")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight, Vardhaman Logistics, LR 4471")
            .on(Fixture::GodavariTwoGstins),
    ]
}

/// The statements and letters, from the vouchers of a customer.
fn letters() -> Vec<Shot> {
    const TITLE: &str = "Statements and letters";
    let open = |id| {
        debtors_ledger(id)
            .wait(30)
            .press(&[(Key::L, Modifiers::ALT)])
            .wait(30)
            .expect(TITLE, None)
    };
    let reminder = |id| open(id).press(&[(Key::Num2, NONE)]).wait(10);
    vec![
        open("party-docs.statement"),
        reminder("party-docs.reminder"),
        reminder("party-docs.wording")
            .press(&[(Key::W, Modifiers::ALT)])
            .wait(10),
        open("party-docs.done")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(120),
    ]
}
