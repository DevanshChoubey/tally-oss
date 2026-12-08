//! Round s33: a posted payroll voucher is altered with its pay worked out again by the engine
//! (`Api::payroll_alteration`; mock state `payroll.voucher-alter`).
//!
//! Provenance (`derived`):
//! - The product opens a saved voucher in alteration mode ("Open such master or voucher in
//!   alteration mode", <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read
//!   2026-12-06); its payroll auto-fill takes the process, period, employee group and the payroll
//!   (payable, bank or cash) ledger (the payroll voucher help cited in ledgerly-api
//!   `payroll/vouchers.rs`, read 2026-11-30).
//! - An untouched alteration is the stored voucher exactly. Moving the payroll ledger moves the
//!   net salary line to it and changes no figure: the pay is worked from the same masters,
//!   attendance and month.
//! - The payroll sample (ledgerly-sample `payroll.rs`): the Office (Meera Shah) is paid from
//!   April to October 2026 and nothing after; the Factory's November salary has November's PF
//!   and ESI contributions worked from it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::payroll::alter::PayrollChanges;
use ledgerly_api::payroll::rules::Process;
use ledgerly_api::payroll::vouchers::stored_payroll;
use ledgerly_api::{Api, Command};
use ledgerly_core::{Clock, DrCr, Outcome, VoucherId};
use ledgerly_model::{Books, Voucher};
use ledgerly_sample::payroll::{BANK, MEERA, OFFICE, RAVI, SALARY_PAYABLE};
use time::{Month, OffsetDateTime};

fn books_of(api: &Api) -> Books {
    match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn company(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::payroll::create_payroll(
        &dir.path().join("p.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

/// The posted salary voucher of `month` paying `employee`.
fn salary_of(
    books: &Books,
    month: Month,
    employee: ledgerly_api::payroll::rules::masters::EmployeeId,
) -> Voucher {
    books
        .vouchers
        .values()
        .find(|v| {
            stored_payroll(v).unwrap().is_some_and(|r| {
                r.process == Process::Salary
                    && r.from.month() == month
                    && r.workings.iter().any(|w| w.employee == employee)
            })
        })
        .unwrap()
        .clone()
}

fn unchanged(v: &Voucher) -> PayrollChanges {
    PayrollChanges {
        date: v.date,
        ledger: stored_payroll(v).unwrap().unwrap().ledger,
        narration: v.narration.to_string(),
    }
}

fn altered(api: &Api, id: VoucherId, changes: &PayrollChanges) -> Outcome<Voucher> {
    api.payroll_alteration(id, changes)
        .unwrap()
        .map(|a| a.voucher)
}

#[test]
fn an_untouched_payroll_alteration_is_the_stored_voucher() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let october = salary_of(&books, Month::October, MEERA);
    match api
        .payroll_alteration(october.id, &unchanged(&october))
        .unwrap()
    {
        Outcome::Value(a) => {
            assert_eq!(a.voucher, october);
            assert_eq!(a.group, Some(OFFICE));
        }
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    }
}

#[test]
fn a_payroll_voucher_moved_to_the_bank_pays_the_same_net_salary_from_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = company(&dir);
    let books = books_of(&api);
    let october = salary_of(&books, Month::October, MEERA);
    assert_eq!(
        stored_payroll(&october).unwrap().unwrap().ledger,
        SALARY_PAYABLE
    );
    let net = october
        .ledger_lines
        .iter()
        .find(|l| l.ledger == SALARY_PAYABLE)
        .unwrap()
        .amount;
    let changes = PayrollChanges {
        ledger: BANK,
        ..unchanged(&october)
    };
    let v = match altered(&api, october.id, &changes) {
        Outcome::Value(v) => v,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    };
    assert_eq!(v.id, october.id);
    assert_eq!(v.number, october.number);
    assert!(!v.ledger_lines.iter().any(|l| l.ledger == SALARY_PAYABLE));
    let bank = v.ledger_lines.iter().find(|l| l.ledger == BANK).unwrap();
    assert_eq!(bank.amount, net);
    assert_eq!(bank.amount.side, DrCr::Cr);
    let out = api.execute(Command::AlterVoucher(v)).unwrap();
    assert!(matches!(out, Outcome::Value(_)), "{out:?}");
}

#[test]
fn a_salary_its_contributions_were_worked_from_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let november = salary_of(&books, Month::November, RAVI);
    match altered(&api, november.id, &unchanged(&november)) {
        Outcome::Unsupported(u) => {
            assert!(u.reason.contains("PF Contribution"), "{}", u.reason);
        }
        Outcome::Value(_) => panic!("the salary its contributions were worked from was altered"),
    }
}

fn frame(
    screen: &mut dyn ledgerly_app::Screen,
    app: &mut ledgerly_app::AppCtx,
) -> ledgerly_app::ScreenAction {
    let ctx = egui::Context::default();
    let mut action = ledgerly_app::ScreenAction::Stay;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        action = screen.ui(ui, app);
    });
    out.drop_without_applying_deltas();
    action
}

fn worker_books(app: &ledgerly_app::AppCtx) -> Books {
    let mut ticket = app.api.as_ref().unwrap().run(|api: &mut Api| books_of(api));
    let start = std::time::Instant::now();
    loop {
        if let ledgerly_app::worker::Poll::Ready(b) = ticket.poll() {
            return b;
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn enter_on_a_payroll_voucher_opens_its_alteration_and_ctrl_a_saves_the_new_ledger() {
    use ledgerly_app::screens::payroll::PayrollAlterScreen;
    use ledgerly_app::screens::report_view::VoucherViewScreen;
    use ledgerly_app::{AppCtx, ScreenAction};
    let dir = tempfile::tempdir().unwrap();
    let api = company(&dir);
    let books = books_of(&api);
    let october = salary_of(&books, Month::October, MEERA);
    let number = october.number.as_deref().unwrap().to_owned();
    let mut app = AppCtx {
        books: Some(books.clone()),
        api: Some(ledgerly_app::worker::ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    };
    let mut view = VoucherViewScreen::new(october.id).for_alteration();
    match frame(&mut view, &mut app) {
        ScreenAction::Replace(screen) => assert_eq!(
            screen.title(&ledgerly_app::i18n::Tr::default()),
            format!("Payroll voucher alteration {number}")
        ),
        ScreenAction::Stay | ScreenAction::Push(_) | ScreenAction::Pop => {
            panic!("the view hands over: {:?}", view.display_only())
        }
    }
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let mut screen = match PayrollAlterScreen::alter(&books, october.id, fy) {
        Outcome::Value(s) => s,
        Outcome::Unsupported(u) => panic!("{}", u.reason),
    };
    let bank = books.masters.ledgers.get(&BANK).unwrap().name.clone();
    screen.ledger_text = bank;
    screen.save();
    let start = std::time::Instant::now();
    loop {
        if matches!(frame(&mut screen, &mut app), ScreenAction::Pop) {
            break;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "never saved: {:?}",
            screen.notice()
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let after = worker_books(&app);
    let v = after.vouchers.get(&october.id).unwrap();
    assert_eq!(v.number, october.number);
    assert_eq!(stored_payroll(v).unwrap().unwrap().ledger, BANK);
    assert_eq!(after.vouchers.len(), books.vouchers.len());
}
