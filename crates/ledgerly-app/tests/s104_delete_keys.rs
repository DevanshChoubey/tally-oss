//! Round s104: Alt+D on a voucher of a type that renumbers, driven by keys.
//!
//! Sources, read 2026-12-20: help.tallysolutions.com/use-voucher-numbering-methods/ (Renumber
//! Vouchers closes the gap: deleting 2 from 1, 2, 3 leaves 1, 2; Retain Original Voucher No.
//! leaves 1, 3) and help.tallysolutions.com/keyboard-shortcuts-tally-prime/ (Alt+D "To delete a
//! voucher/master"). The question's words are ours: the pages give none.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{Api, Command, EwbAnswer};
use ledgerly_app::screens::report_view::VoucherViewScreen;
use ledgerly_app::shell::{Shell, WelcomeScreen};
use ledgerly_core::{Clock, VoucherId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, NumberingMethod, Renumbering, RestartPeriod, VoucherType};
use time::OffsetDateTime;
use time::macros::{date, datetime};

fn press(key: Key) -> RawInput {
    RawInput {
        events: vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: if key == Key::D {
                Modifiers::ALT
            } else {
                Modifiers::NONE
            },
        }],
        ..RawInput::default()
    }
}

fn frame(ctx: &egui::Context, shell: &mut Shell, input: RawInput) {
    let out = ctx.run_ui(input, |ui| shell.show(ui));
    out.drop_without_applying_deltas();
}

fn until(ctx: &egui::Context, shell: &mut Shell, what: &str, done: impl Fn(&mut Shell) -> bool) {
    let start = Instant::now();
    loop {
        frame(ctx, shell, RawInput::default());
        if done(shell) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "did not happen within 20 seconds: {what}; question {:?}",
            shell.voucher_question_text()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Four vouchers AJ/1 to AJ/4 of a type that renumbers, an e-way bill on the fourth when `held`.
fn four_vouchers(path: &std::path::Path, held: bool) -> Vec<VoucherId> {
    let _removed = std::fs::remove_file(path);
    let mut api: Api =
        ledgerly_sample::create(path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let journal = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Journal)
        .unwrap()
        .clone();
    let mut kind = VoucherType {
        id: VoucherTypeId(0),
        name: "Adjust K".to_owned(),
        tally: None,
        renumber: Renumbering::Renumber,
        ..journal
    };
    "AJ/".clone_into(&mut kind.numbering.prefix);
    kind.numbering.suffix.clear();
    kind.numbering.method = NumberingMethod::Automatic;
    kind.numbering.width = 0;
    kind.numbering.restart = RestartPeriod::Never;
    kind.numbering.series.clear();
    kind.numbering.prevent_renumbering = false;
    let _created = api
        .execute(Command::CreateVoucherType(kind))
        .unwrap()
        .value()
        .unwrap();
    let books = api.books().unwrap().value().unwrap().clone();
    let ty = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.name == "Adjust K")
        .unwrap()
        .id;
    let mut ids = Vec::new();
    for _ in 0..4 {
        let mut v = books
            .vouchers
            .values()
            .rfind(|v| books.masters.voucher_types[&v.type_id].base == BaseVoucherKind::Journal)
            .unwrap()
            .clone();
        v.id = VoucherId(0);
        v.type_id = ty;
        v.number = None;
        v.rare.series = None;
        v.date = date!(2026 - 12 - 05);
        let posted = api
            .execute(Command::PostVoucher(v))
            .unwrap()
            .value()
            .unwrap();
        ids.push(posted.posted.unwrap().id);
    }
    if held {
        let answer = EwbAnswer {
            ewb_no: 123_456_789_012,
            generated_at: datetime!(2026-12-06 10:00 +05:30),
            valid_until: None,
        };
        api.record_ewb(ids[3], &answer).unwrap().value().unwrap();
    }
    ids
}

/// A shell on the company with the second voucher open, and the vouchers' ids.
fn open_on_second(stem: &str, held: bool) -> (egui::Context, Shell, Vec<VoucherId>) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("s104_delete_keys");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{stem}.ledgerly"));
    let ids = four_vouchers(&path, held);
    let clock = Clock::Fixed(OffsetDateTime::UNIX_EPOCH);
    let mut welcome = WelcomeScreen::with_clock(clock);
    welcome.set_open_path(path.to_string_lossy());
    welcome.start_open();
    let ctx = egui::Context::default();
    let mut shell = Shell::new(Box::new(welcome));
    until(&ctx, &mut shell, "the company opens", |s| {
        s.app_ctx_mut().books.is_some()
    });
    let view = VoucherViewScreen::new(ids[1]);
    shell
        .tabs_mut()
        .active_stack_mut()
        .unwrap()
        .push(Box::new(view));
    frame(&ctx, &mut shell, RawInput::default());
    (ctx, shell, ids)
}

fn numbers(shell: &mut Shell, ids: &[VoucherId]) -> Vec<Option<String>> {
    let books = shell.app_ctx_mut().books.clone().unwrap();
    ids.iter()
        .map(|id| {
            books
                .vouchers
                .get(id)
                .and_then(|v| v.number.as_deref().map(str::to_owned))
        })
        .collect()
}

fn asked(ctx: &egui::Context, shell: &mut Shell) -> (String, String) {
    frame(ctx, shell, press(Key::D));
    until(ctx, shell, "the question is ready", |s| {
        s.voucher_question_text()
            .is_some_and(|(_, body)| body != "Reading the voucher.")
    });
    shell.voucher_question_text().unwrap()
}

#[test]
fn alt_d_says_how_many_numbers_change_and_enter_closes_the_gap() {
    // derived (use-voucher-numbering-methods: 1, 2, 3 with 2 deleted becomes 1, 2): AJ/2 deleted
    // from AJ/1 to AJ/4 makes the old AJ/3 into AJ/2 and the old AJ/4 into AJ/3, so two vouchers
    // change number, the first from AJ/3 to AJ/2 and the last from AJ/4 to AJ/3.
    let (ctx, mut shell, ids) = open_on_second("close", false);
    let (title, body) = asked(&ctx, &mut shell);
    assert_eq!(title, "Delete this voucher?");
    assert!(body.contains("Vouchers that change number: 2."), "{body}");
    assert!(body.contains("The first goes from AJ/3 to AJ/2"), "{body}");
    assert!(body.contains("the last from AJ/4 to AJ/3"), "{body}");
    assert_eq!(
        numbers(&mut shell, &ids),
        ["AJ/1", "AJ/2", "AJ/3", "AJ/4"].map(|n| Some(n.to_owned()))
    );
    frame(&ctx, &mut shell, press(Key::Enter));
    until(&ctx, &mut shell, "the voucher leaves the books", |s| {
        numbers(s, &ids)[1].is_none()
    });
    assert_eq!(
        numbers(&mut shell, &ids),
        vec![
            Some("AJ/1".to_owned()),
            None,
            Some("AJ/2".to_owned()),
            Some("AJ/3".to_owned())
        ]
    );
}

#[test]
fn a_held_number_asks_and_enter_deletes_and_keeps_the_later_numbers() {
    // derived (use-voucher-numbering-methods, Retain: 1, 2, 3 with 2 deleted leaves 1, 3): AJ/4 has
    // an e-way bill, so the gap cannot close. The question names AJ/4; Enter deletes AJ/2 alone
    // and AJ/3, AJ/4 stay as they are.
    let (ctx, mut shell, ids) = open_on_second("keep", true);
    let (title, body) = asked(&ctx, &mut shell);
    assert_eq!(title, "Numbers cannot move");
    assert!(
        body.contains("voucher 'AJ/4' has an e-invoice or e-way bill record"),
        "{body}"
    );
    assert!(
        body.contains("leave the later numbers as they are"),
        "{body}"
    );
    frame(&ctx, &mut shell, press(Key::Enter));
    until(&ctx, &mut shell, "the voucher leaves the books", |s| {
        numbers(s, &ids)[1].is_none()
    });
    assert_eq!(
        numbers(&mut shell, &ids),
        vec![
            Some("AJ/1".to_owned()),
            None,
            Some("AJ/3".to_owned()),
            Some("AJ/4".to_owned())
        ]
    );
}

#[test]
fn escape_on_the_choice_goes_back_and_writes_nothing() {
    // derived: Esc answers "Go back": the question closes and every number is as it was.
    let (ctx, mut shell, ids) = open_on_second("back", true);
    let _question = asked(&ctx, &mut shell);
    frame(&ctx, &mut shell, press(Key::Escape));
    assert_eq!(shell.voucher_question_text(), None);
    frame(&ctx, &mut shell, RawInput::default());
    assert_eq!(
        numbers(&mut shell, &ids),
        ["AJ/1", "AJ/2", "AJ/3", "AJ/4"].map(|n| Some(n.to_owned()))
    );
}
