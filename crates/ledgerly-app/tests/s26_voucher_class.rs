//! S26: a voucher class of the Journal voucher type for forex gain/loss adjustments.
//!
//! The help's "Account for Forex Gain or Loss"
//! (<https://help.tallysolutions.com/account-for-forex-gain-or-loss/>, read 2026-11-30): alter
//! the Journal voucher type, name a class ("Forex Gain Or Loss"), set "Class for Forex Gain/Loss
//! Adjustments" to Yes and select the forex gain or loss ledger, which is under Indirect Expenses
//! or Indirect Income; in a journal of that class the ledgers with a forex gain or loss are shown,
//! the user selects the ledgers to adjust, and saves. The Voucher Class for Journals page
//! (<https://help.tallysolutions.com/docs/te9rel54/Creating_Masters/Accounts_Info/Voucher_Class_for_Journals.htm>,
//! read the same day) adds that only ledgers with a gain or loss as of the voucher date appear and
//! that the amounts are calculated automatically.
//!
//! Provenance: derived from the forex sample (crates/ledgerly-sample/src/forex.rs) with a
//! Standard Rate of 84 on 21 Nov 2026 added: the Dollar Account's $500 entered at 82 gains
//! 500 x (84 - 82) = 1,000.00; Gulf Agro Imports' bill GAI/01, $1,000 at 83, gains
//! 1,000 x (84 - 83) = 1,000.00. Adjusting Gulf Agro Imports alone posts Gulf Agro Imports Dr
//! 1,000.00 against GAI/01 and Forex Gain/Loss Cr 1,000.00, and leaves the Dollar Account's
//! 1,000.00 to adjust.
//!
//! Seen failing (2026-11-30): the command, the engine check and the draft were written first, in
//! the same change as the master, and these tests passed on their first run. They were then seen
//! failing against two mutations, each restored: (1) `forex_adjustment_of` keeping every ledger
//! whatever `only` held: the subset test found Forex Gain/Loss Cr 2,000.00 (both ledgers) and the
//! no-gain selection drafted a journal; (2) `set_voucher_classes` answering no events without a
//! check: the class was not kept, and the Sales type was not refused ("called `unwrap_err()` on an
//! `Ok` value").

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use ledgerly_api::{Api, ApiError, Command, CurrencyCommand, DatedRates};
use ledgerly_core::{Clock, Decimal, LedgerId, Outcome, Paise, Rate, SignedAmount, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher, VoucherClass};
use time::OffsetDateTime;
use time::macros::date;

fn path(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _removed = std::fs::remove_file(&path);
    path
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

fn ledger(b: &Books, name: &str) -> LedgerId {
    b.masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .unwrap()
        .id
}

fn journal(b: &Books) -> VoucherTypeId {
    b.masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .id
}

/// The forex sample with a Standard Rate of 84 on 21 Nov 2026.
fn forex_company(name: &str) -> Api {
    let mut api = ledgerly_sample::forex::create_with_forex(
        &path(name),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    let usd = *books(&api).masters.currencies.keys().next().unwrap();
    let out = api.execute(Command::Currency(CurrencyCommand::SetRates {
        date: date!(2026 - 11 - 21),
        rates: vec![DatedRates {
            currency: usd,
            standard: Some(Rate(Decimal::from(84))),
            selling: None,
            buying: None,
            tt_buying: None,
        }],
    }));
    assert!(matches!(out, Ok(Outcome::Value(_))), "{out:?}");
    api
}

fn class(forex: LedgerId) -> VoucherClass {
    VoucherClass {
        name: "Forex Gain Or Loss".to_owned(),
        forex_gain_loss: Some(forex),
    }
}

fn set(
    api: &mut Api,
    voucher_type: VoucherTypeId,
    classes: Vec<VoucherClass>,
) -> Result<Outcome<ledgerly_api::CommandResult>, ApiError> {
    api.execute(Command::Currency(CurrencyCommand::SetVoucherClasses {
        voucher_type,
        classes,
    }))
}

fn line(v: &Voucher, l: LedgerId) -> Option<SignedAmount> {
    v.ledger_lines
        .iter()
        .find(|x| x.ledger == l)
        .map(|x| x.amount)
}

#[test]
fn the_journal_type_keeps_a_class_for_forex_gain_loss_adjustments() {
    let mut api = forex_company("s26_vc_save.ledgerly");
    let b = books(&api);
    let forex = ledger(&b, ledgerly_sample::forex::FOREX_LEDGER);
    let jv = journal(&b);
    let out = set(&mut api, jv, vec![class(forex)]);
    assert!(matches!(out, Ok(Outcome::Value(_))), "{out:?}");
    let saved = books(&api)
        .masters
        .voucher_classes
        .get(&jv)
        .cloned()
        .unwrap();
    assert_eq!(saved.classes, vec![class(forex)]);
}

#[test]
fn a_class_on_a_type_that_is_not_a_journal_or_on_a_ledger_outside_indirect_groups_is_refused() {
    let mut api = forex_company("s26_vc_refuse.ledgerly");
    let b = books(&api);
    let forex = ledger(&b, ledgerly_sample::forex::FOREX_LEDGER);
    let sales = b
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales)
        .unwrap()
        .id;
    let err = set(&mut api, sales, vec![class(forex)])
        .unwrap_err()
        .to_string();
    assert!(err.contains("Journal"), "{err}");
    let party = ledger(&b, ledgerly_sample::forex::PARTY);
    let err = set(&mut api, journal(&b), vec![class(party)])
        .unwrap_err()
        .to_string();
    assert!(err.contains("Indirect"), "{err}");
    assert!(books(&api).masters.voucher_classes.is_empty());
}

#[test]
fn a_journal_of_the_class_adjusts_only_the_selected_ledger_and_leaves_the_other() {
    let mut api = forex_company("s26_vc_subset.ledgerly");
    let b = books(&api);
    let forex = ledger(&b, ledgerly_sample::forex::FOREX_LEDGER);
    let party = ledger(&b, ledgerly_sample::forex::PARTY);
    let dollar = ledger(&b, ledgerly_sample::forex::DOLLAR_ACCOUNT);
    let jv = journal(&b);
    let on = date!(2026 - 11 - 21);
    let only = BTreeSet::from([party]);
    let Ok(Outcome::Value(Some(draft))) = api.forex_class_draft(jv, on, forex, &only) else {
        panic!("the class drafts a journal for Gulf Agro Imports");
    };
    let thousand = Paise::new(100_000);
    assert_eq!(line(&draft, party), Some(SignedAmount::dr(thousand)));
    assert_eq!(line(&draft, forex), Some(SignedAmount::cr(thousand)));
    assert_eq!(line(&draft, dollar), None);
    assert_eq!(draft.ledger_lines.len(), 2);
    let party_bills = &draft
        .ledger_lines
        .iter()
        .find(|l| l.ledger == party)
        .unwrap()
        .bills;
    assert_eq!(party_bills.len(), 1);
    assert_eq!(party_bills[0].name, "GAI/01");
    let out = api.execute(Command::PostVoucher(draft));
    assert!(matches!(out, Ok(Outcome::Value(_))), "{out:?}");
    // Gulf Agro Imports is adjusted; the Dollar Account's gain is still there to adjust.
    let Ok(Outcome::Value(Some(rest))) = api.forex_adjustment_draft(on, forex) else {
        panic!("the Dollar Account still has a gain");
    };
    assert_eq!(line(&rest, dollar), Some(SignedAmount::dr(thousand)));
    assert_eq!(line(&rest, party), None);
    assert_eq!(line(&rest, forex), Some(SignedAmount::cr(thousand)));
}

#[test]
fn a_selection_with_no_gain_or_loss_drafts_nothing() {
    let api = forex_company("s26_vc_none.ledgerly");
    let b = books(&api);
    let forex = ledger(&b, ledgerly_sample::forex::FOREX_LEDGER);
    let only = BTreeSet::from([forex]);
    let out = api.forex_class_draft(journal(&b), date!(2026 - 11 - 21), forex, &only);
    assert!(matches!(out, Ok(Outcome::Value(None))), "{out:?}");
}

fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..egui::RawInput::default()
    }
}

/// Runs frames, the first with `input`, until `done` holds.
fn frames_until(
    ctx: &egui::Context,
    screen: &mut ledgerly_app::screens::voucher_entry::VoucherEntryScreen,
    app: &mut ledgerly_app::AppCtx,
    input: Option<egui::RawInput>,
    what: &str,
    done: impl Fn(&ledgerly_app::screens::voucher_entry::VoucherEntryScreen) -> bool,
) {
    use ledgerly_app::Screen;
    let start = std::time::Instant::now();
    let mut input = input;
    loop {
        let out = ctx.run_ui(input.take().unwrap_or_default(), |ui| {
            let _action = screen.ui(ui, app);
        });
        out.drop_without_applying_deltas();
        if done(screen) {
            return;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "timed out: {what}; card {:?}",
            screen.forex_class_shown()
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Presses Ctrl+A until the journal on `forex` is in the books, and returns it.
fn save_until_posted(
    ctx: &egui::Context,
    screen: &mut ledgerly_app::screens::voucher_entry::VoucherEntryScreen,
    app: &mut ledgerly_app::AppCtx,
    forex: LedgerId,
) -> Voucher {
    use egui::{Key, Modifiers};
    let start = std::time::Instant::now();
    loop {
        frames_until(
            ctx,
            screen,
            app,
            Some(press(Key::A, Modifiers::COMMAND)),
            "save",
            |_| true,
        );
        for _ in 0..50 {
            frames_until(ctx, screen, app, None, "posting", |_| true);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut ticket = app.api.as_ref().unwrap().run(move |api: &mut Api| {
            let b = api.books().unwrap().value().unwrap().clone();
            b.vouchers
                .values()
                .find(|v| v.ledger_lines.iter().any(|l| l.ledger == forex))
                .cloned()
        });
        let found = loop {
            if let ledgerly_app::worker::Poll::Ready(v) = ticket.poll() {
                break v;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        if let Some(v) = found {
            return v;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "timed out: the journal was not posted; card {:?}",
            screen.forex_class_shown()
        );
    }
}

/// F7 on a Journal type with the class: the class is asked for first; in it the ledgers with a
/// gain or loss on 21 Nov 2026 are listed with the engine's amounts (hand check in the module
/// note: 1,000.00 Dr each, the Dollar Account first as it was created first), Space selects Gulf
/// Agro Imports, and Ctrl+A posts the engine's journal for it alone.
///
/// Seen failing (2026-11-30) against a mutation of `save_forex_class` that left the draft unposted
/// (no outbox): it timed out waiting for the journal, then restored.
#[test]
fn f7_in_the_class_lists_the_gains_and_saves_the_selected_ledger_only() {
    use egui::{Key, Modifiers};
    use ledgerly_app::screens::voucher_entry::VoucherEntryScreen;
    let mut api = forex_company("s26_vc_screen.ledgerly");
    let b = books(&api);
    let forex = ledger(&b, ledgerly_sample::forex::FOREX_LEDGER);
    let party = ledger(&b, ledgerly_sample::forex::PARTY);
    let jv = journal(&b);
    let out = set(&mut api, jv, vec![class(forex)]);
    assert!(matches!(out, Ok(Outcome::Value(_))), "{out:?}");
    let b = books(&api);
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let Ok(Outcome::Value(mut screen)) =
        VoucherEntryScreen::open(&b, jv, fy, date!(2026 - 11 - 21))
    else {
        panic!("the journal opens");
    };
    let worker = ledgerly_app::worker::ApiWorker::spawn(api).unwrap();
    let mut app = ledgerly_app::AppCtx {
        books: Some(b),
        api: Some(worker),
        ..ledgerly_app::AppCtx::default()
    };
    let ctx = egui::Context::default();
    frames_until(&ctx, &mut screen, &mut app, None, "class asked", |s| {
        s.forex_class_shown().is_some_and(|(c, _)| c.is_none())
    });
    let thousand = SignedAmount::dr(Paise::new(100_000));
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some(press(Key::Enter, Modifiers::NONE)),
        "ledgers listed",
        |s| {
            s.forex_class_shown()
                .is_some_and(|(_, rows)| !rows.is_empty())
        },
    );
    let (class_name, rows) = screen.forex_class_shown().unwrap();
    assert_eq!(class_name.as_deref(), Some("Forex Gain Or Loss"));
    assert_eq!(
        rows,
        vec![
            ("Dollar Account".to_owned(), thousand, false),
            ("Gulf Agro Imports".to_owned(), thousand, false),
        ]
    );
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some(press(Key::J, Modifiers::NONE)),
        "moved",
        |_| true,
    );
    frames_until(
        &ctx,
        &mut screen,
        &mut app,
        Some(press(Key::Space, Modifiers::NONE)),
        "selected",
        |s| {
            s.forex_class_shown()
                .is_some_and(|(_, rows)| rows.iter().any(|r| r.2))
        },
    );
    // The engine's draft of the selection is asked for; Ctrl+A posts it once it is there.
    let v = save_until_posted(&ctx, &mut screen, &mut app, forex);
    assert_eq!(line(&v, party), Some(thousand));
    assert_eq!(line(&v, forex), Some(SignedAmount::cr(Paise::new(100_000))));
    assert_eq!(v.ledger_lines.len(), 2);
    assert_eq!(v.number.as_deref(), Some("JV/0034"));
    // Saved: the listing is asked for again and only the Dollar Account is left.
    frames_until(&ctx, &mut screen, &mut app, None, "listed again", |s| {
        s.forex_class_shown()
            .is_some_and(|(_, rows)| rows.len() == 1)
    });
    assert_eq!(
        screen.forex_class_shown().unwrap().1,
        vec![("Dollar Account".to_owned(), thousand, false)]
    );
}
