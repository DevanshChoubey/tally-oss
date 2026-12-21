//! Round s49: printing to a device from the print preview.
//!
//! Provenance (`derived`):
//! - TallyPrime help, "How to Print Invoices/Reports" (help.tallysolutions.com/print-invoices-reports/,
//!   read 2026-12-07, last updated 2026-11-20): "In the Print Configuration screen, select
//!   Printer." and "Press P (Print) to print the invoice."
//! - CUPS man pages `lpstat(1)` and `lp(1)` (2022-05-02, read 2026-12-07): `lpstat -e` lists the
//!   destinations, `lpstat -d` "Shows the current default destination", `lp -d` "Prints files to
//!   the named printer", `-t` "Sets the job name", and a file name of "-" prints standard input.
//! - The words are the mock's (`printPanel`, `profit-and-loss.print-sent`, `.print-send-failed`,
//!   `.print-no-printer`). Stand-in `lp` and `lpstat` scripts play the print service, so nothing
//!   reaches a real printer.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::{
    Api, Company, EntityKind, Features, NegativeStockPolicy, PageLayout, PrintedDocument,
};
use ledgerly_app::printer::Spooler;
use ledgerly_app::screens::print_job::PrintJob;
use ledgerly_app::screens::report_view::Notice;
use ledgerly_app::worker::ApiWorker;
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::Address;
use time::OffsetDateTime;
use time::macros::date;

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s49-print-{name}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Fictional Traders".to_owned(),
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

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A stand-in print service in `dir`: `lpstat` lists `listed` with `default`, and `lp` keeps its
/// arguments and standard input and answers as `lp_body` says.
fn service(dir: &Path, listed: &str, default: &str, lp_body: &str) -> Spooler {
    let lpstat = dir.join("lpstat");
    script(
        &lpstat,
        &format!("case \"$1\" in -e) printf '{listed}' ;; -d) printf '{default}' ;; esac"),
    );
    let lp = dir.join("lp");
    script(
        &lp,
        &format!(
            "printf '%s|' \"$@\" > '{}'\ncat > '{}'\n{lp_body}",
            dir.join("lp-args").display(),
            dir.join("lp-stdin").display()
        ),
    );
    Spooler::with_commands(lp, lpstat)
}

fn document() -> PrintedDocument {
    PrintedDocument {
        pdf: b"%PDF-1.4 two copies of one page".to_vec(),
        pages: vec![PageLayout {
            images: Vec::new(),
            width: 595,
            height: 842,
            items: Vec::new(),
        }],
        copies: 2,
        marks: Vec::new(),
    }
}

fn worker(dir: &Path) -> ApiWorker {
    let api = Api::create(
        &dir.join("fictional.ledgerly"),
        &company(),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap();
    ApiWorker::spawn(api).unwrap()
}

fn drawn_text(shapes: &[ClippedShape]) -> String {
    fn walk(shape: &Shape, out: &mut String) {
        if let Shape::Text(text) = shape {
            out.push_str(text.galley.text());
            out.push('\n');
        } else if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, out);
            }
        }
    }
    let mut out = String::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// One frame of the preview with `keys` pressed; the text drawn.
fn frame(ctx: &egui::Context, job: &mut PrintJob, keys: &[(Key, Modifiers)]) -> String {
    let events = keys
        .iter()
        .map(|&(key, modifiers)| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        })
        .collect();
    let out = ctx.run_ui(
        RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            ..RawInput::default()
        },
        |ui| {
            let _action = job.draw_preview(ui);
        },
    );
    let text = drawn_text(&out.shapes);
    out.drop_without_applying_deltas();
    text
}

/// Starts the print and ticks until the preview shows `wanted`; the text drawn.
fn open_preview(
    job: &mut PrintJob,
    worker: &ApiWorker,
    ctx: &egui::Context,
    wanted: &str,
) -> String {
    job.start(worker, "Trial balance", |_api, _setup| {
        Ok(Outcome::Value(document()))
    });
    for _ in 0..3000 {
        let _notice = job.tick();
        let text = frame(ctx, job, &[]);
        if text.contains(wanted) {
            return text;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the preview never showed {wanted:?}");
}

fn wait_notice(job: &mut PrintJob) -> Notice {
    for _ in 0..3000 {
        if let Some(notice) = job.tick() {
            return notice;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("no notice");
}

#[test]
fn p_sends_the_pdf_as_rendered_to_the_default_printer_and_says_the_request() {
    let dir = dir("sent");
    let spooler = service(
        &dir,
        "Accounts_Inkjet\\nOffice_Laser\\n",
        "system default destination: Office_Laser\\n",
        "echo 'request id is Office_Laser-12 (1 file(s))'",
    );
    let worker = worker(&dir);
    let ctx = egui::Context::default();
    let mut job = PrintJob::with_picker(Box::new(|_| None)).with_spooler(Some(spooler));
    let text = open_preview(&mut job, &worker, &ctx, "Office_Laser (default)");
    for words in [
        "Printer",
        "Print sends these pages, with their copies, to the printer. Save as PDF writes them to a folder you choose.",
        "Save as PDF",
    ] {
        assert!(text.contains(words), "missing {words:?}:\n{text}");
    }
    let _text = frame(&ctx, &mut job, &[(Key::P, Modifiers::NONE)]);
    let notice = wait_notice(&mut job);
    assert_eq!(
        notice,
        Notice::Info(
            "Sent to the printer. Trial balance went to Office_Laser as request Office_Laser-12. \
             The printer's own queue shows when it is printed."
                .to_owned()
        )
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("lp-args")).unwrap(),
        "-d|Office_Laser|-t|Trial balance|-|",
        "no copies option: the PDF already holds both copies"
    );
    assert_eq!(std::fs::read(dir.join("lp-stdin")).unwrap(), document().pdf);
}

#[test]
fn a_job_the_service_refuses_is_said_in_its_own_words() {
    let dir = dir("refused");
    let spooler = service(
        &dir,
        "Office_Laser\\n",
        "no system default destination\\n",
        "echo 'lp: The printer or class does not exist.' >&2\nexit 1",
    );
    let worker = worker(&dir);
    let ctx = egui::Context::default();
    let mut job = PrintJob::with_picker(Box::new(|_| None)).with_spooler(Some(spooler));
    let _text = open_preview(&mut job, &worker, &ctx, "Office_Laser");
    let _text = frame(&ctx, &mut job, &[(Key::P, Modifiers::NONE)]);
    assert_eq!(
        wait_notice(&mut job),
        Notice::Error(
            "Trial balance was not sent to the printer. The print service said: lp: The printer \
             or class does not exist. Choose another printer, or Save as PDF."
                .to_owned()
        )
    );
}

#[test]
fn with_no_printer_set_up_print_is_off_and_p_sends_nothing() {
    let dir = dir("none");
    let spooler = service(&dir, "", "no system default destination\\n", "echo sent");
    let worker = worker(&dir);
    let ctx = egui::Context::default();
    let mut job = PrintJob::with_picker(Box::new(|_| None)).with_spooler(Some(spooler));
    let text = open_preview(&mut job, &worker, &ctx, "None set up");
    assert!(
        text.contains(
            "No printer is set up on this computer. Save as PDF writes the pages to a folder you choose."
        ),
        "{text}"
    );
    let _text = frame(&ctx, &mut job, &[(Key::P, Modifiers::NONE)]);
    for _ in 0..50 {
        assert_eq!(job.tick(), None);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!dir.join("lp-args").exists(), "nothing was sent");
    assert!(job.preview().is_some(), "the preview stays open");
}

#[test]
fn with_no_print_service_the_card_says_why() {
    let dir = dir("no-service");
    let worker = worker(&dir);
    let ctx = egui::Context::default();
    let missing = Spooler::with_commands(dir.join("no-lp"), dir.join("no-lpstat"));
    let mut job = PrintJob::with_picker(Box::new(|_| None)).with_spooler(Some(missing));
    let text = open_preview(
        &mut job,
        &worker,
        &ctx,
        "Printing on paper needs the system's print service, which could not be asked:",
    );
    // Round s50 changed this assertion (it was `contains("could not be run")`, our English
    // wrapper around the operating system's error): a missing service is now our own message.
    assert!(
        text.contains("the system's print service is not installed on this computer"),
        "{text}"
    );
}

// Round s50 (CI failure on runners without CUPS): the print service is asked on a file thread,
// which drew our own English wrapper ("lpstat could not be run (No such file or directory (os
// error 2))") into a Hindi screen. A print service that is not installed is our own message,
// in the language of the screen, with no operating-system text.
// provenance: derived: the words are the catalog's own (assets/i18n/hi.toml).
#[test]
fn a_print_service_that_is_not_installed_is_said_in_the_screens_language() {
    let dir = dir("not-installed-hi");
    let worker = worker(&dir);
    let ctx = egui::Context::default();
    let hi = ledgerly_app::i18n::Catalog::builtin().unwrap().tr("hi");
    ledgerly_app::i18n::set_current(&hi);
    let missing = Spooler::with_commands(dir.join("no-lp"), dir.join("no-lpstat"));
    let mut job = PrintJob::with_picker(Box::new(|_| None)).with_spooler(Some(missing));
    let words = hi.t("print.device.not_installed");
    let text = open_preview(&mut job, &worker, &ctx, &words);
    ledgerly_app::i18n::set_current(&ledgerly_app::i18n::Tr::default());
    assert!(!text.contains("could not be run"), "{text}");
    assert!(!text.contains("os error"), "{text}");
    assert!(!text.contains("no-lpstat"), "{text}");
}
