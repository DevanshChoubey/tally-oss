//! Round s111: the app opens a company whose folder cannot be written, for reading only, says so
//! above the screen in English and Hindi, and refuses every change with the reason.
//!
//! The tests may run as a user no permission stops, so the folder is not made read-only. Instead
//! something stands where SQLite makes its files beside the company, which stops every user: a link
//! to nowhere for the `-wal` file, so that SQLite cannot open the company where it is, as in a
//! folder that cannot be written; or a folder for the `-shm` file, so that it opens and takes no
//! change, as beside a `-shm` file that may only be read.
//!
//! provenance: derived. The words are those of the language files; the file must keep every byte.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::{Path, PathBuf};

use egui::epaint::ClippedShape;
use egui::{Context, RawInput, Rect, Shape, pos2, vec2};
use ledgerly_api::{Api, ApiError, Command, Password};
use ledgerly_app::i18n::Catalog;
use ledgerly_app::open_company::open_company;
use ledgerly_app::shell::{GatewayScreen, Shell};
use ledgerly_app::worker::{ApiWorker, Poll};
use ledgerly_core::{Clock, Outcome};
use time::OffsetDateTime;
use time::macros::date;

/// What stands in SQLite's way.
#[derive(Debug, Clone, Copy)]
enum Blocked {
    Wal,
    Shm,
}

/// The sample company, which SQLite cannot write.
fn company(dir: &Path, blocked: Blocked) -> PathBuf {
    let path = dir.join("sample.ledgerly");
    drop(ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap());
    match blocked {
        Blocked::Wal => {
            std::os::unix::fs::symlink("/nowhere/at/all", dir.join("sample.ledgerly-wal")).unwrap();
        }
        Blocked::Shm => std::fs::create_dir(dir.join("sample.ledgerly-shm")).unwrap(),
    }
    path
}

fn texts(shapes: &[ClippedShape]) -> String {
    fn walk(shape: &Shape, out: &mut String) {
        if let Shape::Text(t) = shape {
            out.push_str(t.galley.text());
            out.push('\n');
        } else if let Shape::Vec(v) = shape {
            for s in v {
                walk(s, out);
            }
        }
    }
    let mut out = String::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

#[test]
fn a_company_that_cannot_be_written_opens_and_refuses_every_change() {
    refuses_every_change(Blocked::Wal);
    refuses_every_change(Blocked::Shm);
}

fn refuses_every_change(blocked: Blocked) {
    let dir = tempfile::tempdir().unwrap();
    let path = company(dir.path(), blocked);
    let before = std::fs::read(&path).unwrap();
    let (mut api, note) = open_company(&path).unwrap();
    assert!(api.is_read_only(), "{blocked:?}");
    assert_eq!(note, None, "no upgrade and no scheduled backup is tried");
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are computed");
    };
    let mut ledger = books.masters.ledgers.values().next().unwrap().clone();
    "Another name".clone_into(&mut ledger.name);
    let changes: [Result<(), ApiError>; 5] = [
        api.execute(Command::AlterLedger(ledger)).map(|_| ()),
        api.execute(Command::LockPeriod(date!(2026 - 04 - 30)))
            .map(|_| ()),
        api.enable_security("Asha", &Password::new("a password"))
            .map(|_| ()),
        api.encrypt_company("a password").map(|_| ()),
        api.set_gst_filing(ledgerly_api::GstFiling::Quarterly)
            .map(|_| ()),
    ];
    for refused in changes {
        assert!(matches!(refused, Err(ApiError::ReadOnly(_))), "{refused:?}");
    }
    // A backup changes nothing in the company, so it is taken, into a folder that can be written.
    let elsewhere = tempfile::tempdir().unwrap();
    api.back_up_into(elsewhere.path()).unwrap();
    drop(api);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_company_that_can_be_written_is_not_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.ledgerly");
    drop(ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap());
    let api = Api::open(&path).unwrap();
    assert!(!api.is_read_only());
    api.may_save().unwrap();
}

#[test]
fn the_screen_and_the_refusal_say_so_in_english_and_hindi() {
    let dir = tempfile::tempdir().unwrap();
    let path = company(dir.path(), Blocked::Wal);
    let catalog = Catalog::builtin().unwrap();
    for code in ["en", "hi"] {
        let tr = catalog.tr(code);
        let (api, _) = open_company(&path).unwrap();
        let mut shell = Shell::new(Box::new(GatewayScreen::new()));
        shell.set_language(code);
        shell.app_ctx_mut().api = Some(ApiWorker::spawn(api).unwrap());
        let ctx = Context::default();
        let mut drawn = String::new();
        for _ in 0..3 {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0))),
                ..RawInput::default()
            };
            let out = ctx.run_ui(input, |ui| shell.show(ui));
            drawn = texts(&out.shapes);
            out.drop_without_applying_deltas();
        }
        assert!(drawn.contains(&tr.t("readonly.title")), "{code}: {drawn}");

        // A change asked for on this thread is refused in the language on the screen.
        ledgerly_app::i18n::set_current(&tr);
        let worker = shell.app_ctx_mut().api.as_ref().unwrap();
        let mut asked = worker.run(|api| {
            api.execute(Command::LockPeriod(date!(2026 - 04 - 30)))
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        let said = loop {
            match asked.poll() {
                Poll::Ready(said) => break said,
                Poll::Pending => std::thread::sleep(std::time::Duration::from_millis(5)),
                Poll::Taken | Poll::Lost => panic!("the worker stopped"),
            }
        };
        assert_eq!(said, Err(tr.t("readonly.refused")), "{code}");
    }
    assert_ne!(
        catalog.tr("en").t("readonly.text"),
        catalog.tr("hi").t("readonly.text")
    );
}
