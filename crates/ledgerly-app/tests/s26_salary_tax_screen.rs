//! S26: the income tax tab's salary tax (mock `payroll.income-tax`, `payroll.salary-tax-pay`,
//! `payroll.salary-challan`, `payroll.form138`, `payroll.form138-written` and
//! `payroll.form138-refused`, design/mock-v2/index.html `SCREENS.payroll`).
//!
//! provenance: derived, by hand, on the `PayrollFiled` sample
//! (`ledgerly_sample::payroll::create_payroll_filed`, worked in
//! crates/ledgerly-sample/tests/s26_payroll_filed_sample.rs):
//! * Meera Shah's tax is 13,867.00 a month from April to October (1,66,400 / 12 = 13,866.67,
//!   rounded up to the rupee, `s26_payroll_screen.rs`). April to September are paid by payment
//!   vouchers 12 to 17, one a month, on the 7th of the next month at BSR 0004329 with challans
//!   00101 to 00106 (`SALARY_CHALLANS`, typed into the sample, not worked out). They are the
//!   sample's only vouchers of the Payment type, posted in month order, and a voucher number is
//!   one more than the highest of its type (crates/ledgerly-engine/src/numbering.rs), so they
//!   are numbered 1 to 6: quarter 2 shows 4, 5 and 6 (07-08, 07-09 and 07-10-2026; challans
//!   00104, 00105, 00106) with nothing pending.
//! * Quarter 3 has no payment; October's 13,867.00 (31-10-2026) is pending. The payment posted
//!   on the sample's day, 21-11-2026, is payment 7, crediting the bank 13,867.00.
//! * Its challan is typed: BSR 0004329, challan 00107 of 21-11-2026, interest and fee 0.00.
//! * Before the challan is entered, the quarter 3 file is refused, naming payment 7 (as
//!   `Api::form_138_file` says, crates/ledgerly-api/src/payroll/form138.rs). After it, the file
//!   is `PNEK07788D_138_Q3_2026-27.txt` (TAN PNEK07788D, quarter 3 of 2026-27) with one
//!   deductee row: Meera's 1,56,250.00 paid and 13,867.00 deducted (DD fields 20, 24 and 25);
//!   Ravi Patil and Arjun Rao had salary and no tax in the quarter, so they are named as left
//!   out.
//!
//! Seen failing: with `SalaryTaxTab`, its forms and the data in place but neither its keys nor
//! its card wired into the screen, the test failed on its first assertion: no "Salary tax paid
//! for the quarter" among the painted texts. The quarter 4 test failed on its unwrap of the
//! statement form, which Ctrl+E did not yet open.
//!
//! Later, each seen failing before its change: before the forms answered from the keyboard,
//! Down in the statement form left the earlier-quarter answer at None where Some(false) was
//! expected; held behind a busy worker, the payment's total drew no skeleton
//! (`skeleton::shown` was empty, not `["Loading Total"]`); before the forms took the shared
//! form and pick keys (`ui::form`, `ui::pick`), the first Enter on the statement form left the
//! earlier-quarter answer at None where Some(false) was expected, and the hints read Tab Next
//! field and Up/Down Choose where Enter Next field was expected.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    reason = "test code: rule B2 lets tests unwrap and panic; one flow from payment to file"
)]

use std::path::PathBuf;

use egui::epaint::ClippedShape;
use egui::{Event, Key, Modifiers, RawInput, Shape};
use ledgerly_api::Api;
use ledgerly_app::screens::payroll::{PayrollScreen, PayrollTab};
use ledgerly_app::worker::ApiWorker;
use ledgerly_app::{AppCtx, Screen};
use ledgerly_core::{Clock, Outcome};
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Path(_)
            | Shape::Rect(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Band(_)
            | Shape::Callback(_) => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn file(name: &str) -> Api {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut api = ledgerly_sample::payroll::create_payroll_filed(&path, clock).unwrap();
    // The company's clock agrees with the screen's today (21 Nov 2026), as the system clock does
    // for both in the running app; the statement file's creation date comes from this clock.
    api.set_clock(Clock::Fixed(datetime!(2026-11-21 04:30 UTC)));
    api
}

fn app(api: Api) -> AppCtx {
    let books = match api.books().unwrap() {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    AppCtx {
        tr: ledgerly_app::i18n::Tr::default(),
        books: Some(books),
        api: Some(ApiWorker::spawn(api).unwrap()),
        ..AppCtx::default()
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn plain(k: Key) -> Event {
    key(k, Modifiers::NONE)
}

thread_local! {
    /// One context for the whole flow, so the keyboard focus and the pick fields' lists carry
    /// from one key to the next, as in the window.
    static CTX: egui::Context = egui::Context::default();
}

/// Runs frames until the screen has its figures; `events` go in one frame, then frames run
/// until the screen is settled again, and two more so a focus move lands. Returns what the last
/// frame painted.
fn settle(screen: &mut PayrollScreen, app: &mut AppCtx, events: &[Event]) -> Vec<String> {
    let ctx = CTX.with(Clone::clone);
    let mut tail = 2;
    let mut painted = Vec::new();
    let mut delivered = events.is_empty();
    for _ in 0..2000 {
        let send = !delivered && !screen.busy();
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1400.0),
            )),
            events: if send { events.to_vec() } else { Vec::new() },
            ..RawInput::default()
        };
        let out = ctx.run_ui(input, |ui| {
            let _action = screen.ui(ui, app);
        });
        painted = texts(&out.shapes);
        out.drop_without_applying_deltas();
        if send {
            delivered = true;
            continue;
        }
        if delivered && !screen.busy() {
            if tail == 0 {
                break;
            }
            tail -= 1;
            continue;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    painted
}

fn has(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p == text)
}

fn contains(painted: &[String], text: &str) -> bool {
    painted.iter().any(|p| p.contains(text))
}

fn assert_all(painted: &[String], wanted: &[&str]) {
    for text in wanted {
        assert!(has(painted, text), "no \"{text}\" in {painted:?}");
    }
}

#[test]
fn salary_tax_is_paid_its_challan_entered_and_the_form_138_file_written() {
    let mut app = app(file("s26_salary_tax_screen.ledgerly"));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    let painted = settle(&mut s, &mut app, &[plain(Key::Num6)]);
    assert_eq!(s.tab(), PayrollTab::IncomeTax);
    assert_all(
        &painted,
        &[
            "Salary tax paid for the quarter",
            "7 Aug 2026",
            "7 Sep 2026",
            "7 Oct 2026",
            "0004329",
            "00104",
            "00105",
            "00106",
            "Nothing pending for the quarter.",
        ],
    );
    let bsr = painted.iter().filter(|p| *p == "0004329").count();
    assert_eq!(bsr, 3, "{painted:?}");

    // Quarter 3: nothing paid yet, October pending.
    let painted = settle(&mut s, &mut app, &[plain(Key::Q)]);
    assert!(
        has(
            &painted,
            "No salary tax payment covers deductions of October to December 2026."
        ),
        "{painted:?}"
    );
    assert!(
        contains(&painted, "Pending: Meera Shah, 31 Oct 2026, 13,867.00."),
        "{painted:?}"
    );

    // Alt+C: the payment of the quarter's pending tax, from the bank, dated today. Once its
    // transaction type is typed (round s32), the engine's total is asked; while it is (the worker
    // held), the total is a skeleton named for it, and no figure stands in for it (round s28:
    // loading states use the skeleton module).
    settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    "NEFT".clone_into(&mut s.salary_tax_mut().pay_form_mut().unwrap().mode);
    let hold = app.api.as_ref().unwrap().hold();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        let events = Vec::new();
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 1400.0),
                )),
                events,
                ..RawInput::default()
            },
            |ui| {
                let _action = s.ui(ui, &mut app);
            },
        );
        out.drop_without_applying_deltas();
    }
    assert_eq!(
        ledgerly_app::ui::skeleton::shown(&ctx),
        vec!["Loading Total".to_owned()]
    );
    drop(hold);
    let painted = settle(&mut s, &mut app, &[]);
    let f = s.salary_tax().pay_form().unwrap();
    assert_eq!(
        (f.from.as_str(), f.to.as_str(), f.date.as_str()),
        ("01-10-2026", "31-12-2026", "21-11-2026")
    );
    let painted = if has(&painted, "13,867.00") {
        painted
    } else {
        settle(&mut s, &mut app, &[])
    };
    assert_all(
        &painted,
        &[
            "Salary tax payment",
            "Krishna Sahakari Bank A/c",
            "Dr TDS on Salary, Cr Krishna Sahakari Bank A/c",
            "31 Oct 2026",
        ],
    );
    let pending = painted.iter().filter(|p| *p == "13,867.00").count();
    // Meera's Form 24Q row and the quarter's tax total beside the form, then in the form the
    // pending row and the engine's total.
    assert_eq!(pending, 4, "{painted:?}");

    // Ctrl+A posts it.
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Salary tax payment 7 posted: 13,867.00."));
    assert!(s.salary_tax().pay_form().is_none());
    assert!(has(&painted, "21 Nov 2026"), "{painted:?}");
    assert!(
        has(&painted, "Nothing pending for the quarter."),
        "{painted:?}"
    );

    // Ctrl+E before the challan is entered: refused, naming the payment.
    settle(&mut s, &mut app, &[key(Key::E, Modifiers::COMMAND)]);
    // The hints name the shared form keys (mock payroll.form138: "Enter Next field"), and no
    // Up/Down of its own.
    let tr = ledgerly_app::i18n::Tr::default();
    let hints: Vec<(String, String)> = s.keys(&tr).into_iter().map(|h| (h.keys, h.label)).collect();
    assert_eq!(
        hints,
        [
            ("Enter", "Next field"),
            ("Ctrl+A", "Write"),
            ("Esc", "Cancel")
        ]
        .map(|(k, l)| (k.to_string(), l.to_string()))
    );
    let q = s.salary_tax_mut().statement_form_mut().unwrap();
    assert_eq!(q.sequence, "1");
    assert_eq!(q.earlier_regular, None);
    // Not answered: nothing is asked of the engine.
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(
        s.notice(),
        Some("Answer every question of the statement file first.")
    );
    // The shared form keys (ui::form, ui::pick): the sequence field has the keyboard; Enter
    // moves to the earlier-quarter pick field, which lists No and Yes with No highlighted;
    // Enter chooses No. Shift+Enter goes back, Down and Enter choose Yes; back again, Up and
    // Enter, No.
    let answer = |s: &PayrollScreen| s.salary_tax().statement_form().unwrap().earlier_regular;
    let shift_enter = key(Key::Enter, Modifiers::SHIFT);
    settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(answer(&s), None);
    settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(answer(&s), Some(false));
    settle(&mut s, &mut app, std::slice::from_ref(&shift_enter));
    settle(&mut s, &mut app, &[plain(Key::ArrowDown)]);
    settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(answer(&s), Some(true));
    settle(&mut s, &mut app, &[shift_enter]);
    settle(&mut s, &mut app, &[plain(Key::ArrowUp)]);
    settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert_eq!(answer(&s), Some(false));
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(
        s.notice(),
        Some(
            "Statement file not written: Form 138: salary tax payment 7: enter the BSR code, \
             challan number and challan date"
        )
    );
    settle(&mut s, &mut app, &[plain(Key::Escape)]);
    assert!(s.salary_tax().statement_form().is_none());

    // Enter: the challan of payment 7.
    let painted = settle(&mut s, &mut app, &[plain(Key::Enter)]);
    assert!(has(&painted, "Challan of payment 7"), "{painted:?}");
    let c = s.salary_tax_mut().challan_form_mut().unwrap();
    assert_eq!(c.label, "7");
    c.bsr = "0004329".to_owned();
    c.number = "00107".to_owned();
    c.date = "21-11-2026".to_owned();
    c.interest = "0.00".to_owned();
    c.fee = "0.00".to_owned();
    let painted = settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Challan saved on salary tax payment 7."));
    assert!(has(&painted, "00107"), "{painted:?}");

    // Ctrl+E, No, Ctrl+A: the file is written where the save dialog says.
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s26_salary_tax_q3.txt");
    let _removed = std::fs::remove_file(&out);
    settle(&mut s, &mut app, &[key(Key::E, Modifiers::COMMAND)]);
    s.salary_tax_mut()
        .statement_form_mut()
        .unwrap()
        .earlier_regular = Some(false);
    ledgerly_app::ui::dialogs::script_save_file(out.clone());
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let notice = s.notice().unwrap().to_owned();
    assert!(notice.starts_with("Statement file written to "), "{notice}");
    assert!(
        notice.ends_with(
            "Check it with the file validation utility before filing. Left out (no tax deducted \
             in the quarter): Ravi Patil, Arjun Rao."
        ),
        "{notice}"
    );
    assert!(s.salary_tax().statement_form().is_none());
    let text = std::fs::read_to_string(&out).unwrap();
    let dd: Vec<Vec<&str>> = text
        .split("\r\n")
        .map(|r| r.split('^').collect::<Vec<_>>())
        .filter(|f| f.get(1) == Some(&"DD"))
        .collect();
    assert_eq!(dd.len(), 1, "{text}");
    assert_eq!(dd[0][7], "ZZZZZ0103Z");
    assert_eq!(dd[0][8], "Meera Shah");
    assert_eq!(dd[0][19], "156250.00");
    assert_eq!(dd[0][23], "13867.00");
    assert_eq!(dd[0][24], "13867.00");
}

#[test]
fn quarter_4_names_why_no_file_is_written() {
    let mut app = app(file("s26_salary_tax_q4.ledgerly"));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[plain(Key::Num6)]);
    settle(&mut s, &mut app, &[plain(Key::Q)]);
    settle(&mut s, &mut app, &[plain(Key::Q)]);
    settle(&mut s, &mut app, &[key(Key::E, Modifiers::COMMAND)]);
    s.salary_tax_mut()
        .statement_form_mut()
        .unwrap()
        .earlier_regular = Some(true);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    let notice = s.notice().unwrap();
    assert!(
        notice.starts_with("Statement file not written: Form 138: the Q4 file"),
        "{notice}"
    );
}

/// Round s32 (mocks `payroll.salary-tax-pay-no-mode`, `payroll.salary-tax-pay`): the salary tax
/// payment from a bank ledger records its transaction type, Inst No. and Inst date in the bank
/// line's allocation (help.tallysolutions.com/record-payment-transactions/, read 2026-12-06). No
/// fetched page names a default, so the form opens with none, shows no total and refuses Ctrl+A
/// until one is typed. Seen failing: the form had no transaction type field (compile error).
#[test]
fn the_salary_tax_payment_asks_the_transaction_type_and_records_it() {
    let mut app = app(file("s32_salary_tax_mode.ledgerly"));
    let mut s = PayrollScreen::new(date!(2026 - 11 - 21));
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[plain(Key::Num6)]);
    settle(&mut s, &mut app, &[plain(Key::Q)]);
    let painted = settle(&mut s, &mut app, &[key(Key::C, Modifiers::ALT)]);
    assert_eq!(s.salary_tax().pay_form().unwrap().mode, "");
    let ask = "Type the transaction type of the payment from the bank: Cheque, NEFT, RTGS, IMPS, \
               UPI, Card or Other.";
    assert!(has(&painted, ask), "{painted:?}");
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert!(
        s.notice().is_some_and(|n| n.contains(ask)),
        "{:?}",
        s.notice()
    );
    assert!(s.salary_tax().pay_form().is_some(), "the form stays open");
    let f = s.salary_tax_mut().pay_form_mut().unwrap();
    "rtgs".clone_into(&mut f.mode);
    "SBIN526157".clone_into(&mut f.inst_no);
    settle(&mut s, &mut app, &[]);
    settle(&mut s, &mut app, &[key(Key::A, Modifiers::COMMAND)]);
    assert_eq!(s.notice(), Some("Salary tax payment 7 posted: 13,867.00."));
    let mut ticket = app.api.as_ref().unwrap().run(|api| {
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books")
        };
        // The payment just posted holds the largest voucher id.
        books.vouchers.values().max_by_key(|v| v.id).and_then(|v| {
            v.ledger_lines
                .iter()
                .find_map(|l| l.bank.as_deref().cloned())
        })
    });
    let bank = loop {
        match ticket.poll() {
            ledgerly_app::worker::Poll::Ready(r) => break r.unwrap(),
            ledgerly_app::worker::Poll::Pending => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            ledgerly_app::worker::Poll::Taken | ledgerly_app::worker::Poll::Lost => {
                panic!("no answer")
            }
        }
    };
    assert_eq!(bank.instrument, ledgerly_model::InstrumentKind::Rtgs);
    assert_eq!(bank.instrument_number.as_deref(), Some("SBIN526157"));
    assert_eq!(bank.instrument_date, None);
    assert_eq!(bank.bank_date, None);
}
