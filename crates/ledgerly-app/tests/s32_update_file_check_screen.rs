//! Round s32: checking a downloaded file on the Updates tab (mock `backup.updates-file-matches`
//! and `.updates-file-differs`), as `ledgerly check-update --compare` does.
//!
//! Provenance (`derived`): a downloaded file is the release's when its SHA-256 (FIPS 180-4) is
//! the one the release gives for that file name (`ledgerly-api/tests/s32_update_file_check.rs`).
//! The release is played by a local server; the hashes are computed here from the bytes the test
//! writes. The words are the mock states'.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Key, Modifiers, RawInput};
use ledgerly_api::update_check::{UpdateCheck, UpdateChecker};
use ledgerly_app::screens::backup::{BackupScreen, Tab};
use ledgerly_app::{AppCtx, Screen};
use sha2::{Digest, Sha256};

const NONE: Modifiers = Modifiers::NONE;

/// Held by a test that scripts the file dialog: the answers are one queue for the whole process, and
/// two tests at once were seen taking each other's file (round s110).
static PICKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s32-upd-{name}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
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

fn frame(screen: &mut BackupScreen, app: &mut AppCtx, keys: &[(Key, Modifiers)]) -> String {
    let ctx = egui::Context::default();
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
                egui::vec2(1400.0, 1600.0),
            )),
            ..RawInput::default()
        },
        |ui| {
            let _stay = screen.ui(ui, app);
        },
    );
    let text = drawn_text(&out.shapes);
    out.drop_without_applying_deltas();
    text
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// A server that plays the releases API with `tag` as the latest release, and counts requests.
fn release_server(tag: &str) -> (String, Arc<Mutex<usize>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let setup = b"pretend installer bytes".to_vec();
    let sums = format!("{}  ledgerly-setup.exe\n", hex(&setup));
    let json = format!(
        r#"{{"tag_name":"{tag}","html_url":"{origin}/releases/tag/{tag}","assets":[
 {{"name":"ledgerly-setup.exe","digest":"sha256:{i}","browser_download_url":"{origin}/download/setup.exe"}},
 {{"name":"SHA256SUMS.txt","digest":"sha256:{s}","browser_download_url":"{origin}/download/sums"}}]}}"#,
        i = hex(&setup),
        s = hex(sums.as_bytes()),
    );
    let routes = vec![
        ("/latest".to_owned(), json.into_bytes()),
        ("/download/sums".to_owned(), sums.into_bytes()),
    ];
    let count = Arc::new(Mutex::new(0_usize));
    let seen = Arc::clone(&count);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            *seen.lock().unwrap() += 1;
            reply(stream, &routes);
        }
    });
    (origin, count)
}

fn reply(mut stream: TcpStream, routes: &[(String, Vec<u8>)]) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    let _ = reader.read_line(&mut first);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
    }
    let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
    let (code, body) = routes
        .iter()
        .find(|(p, _)| *p == path)
        .map_or((404, b"{}".to_vec()), |(_, b)| (200, b.clone()));
    let head = format!(
        "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
    let mut rest = Vec::new();
    let _ = reader.read_to_end(&mut rest);
}

fn settle_check(screen: &mut BackupScreen, app: &mut AppCtx) -> String {
    let mut text = frame(screen, app, &[]);
    for _ in 0..3000 {
        if screen.update_result().is_some() && !screen.busy() {
            return frame(screen, app, &[]);
        }
        std::thread::sleep(Duration::from_millis(2));
        text = frame(screen, app, &[]);
    }
    panic!("the check never finished; last frame:\n{text}");
}

/// The Updates tab after a check found release v99.0.0 (one file, `ledgerly-setup.exe`).
fn checked(name: &str) -> (BackupScreen, AppCtx, PathBuf) {
    let (origin, _count) = release_server("v99.0.0");
    let prefs = dir(name);
    let checker = UpdateChecker::with_endpoints(&format!("{origin}/latest"), &[origin.as_str()]);
    let mut screen = BackupScreen::with_update_check(Tab::Updates, Some(prefs.clone()), checker);
    let mut app = AppCtx::default();
    screen.set_update_on(true);
    let _ = frame(&mut screen, &mut app, &[(Key::U, NONE)]);
    let _ = settle_check(&mut screen, &mut app);
    assert!(matches!(
        screen.update_result(),
        Some(UpdateCheck::Available(_))
    ));
    (screen, app, prefs)
}

fn keys(screen: &BackupScreen, app: &AppCtx) -> Vec<(String, String)> {
    screen
        .keys(&app.tr)
        .into_iter()
        .map(|k| (k.keys, k.label))
        .collect()
}

#[test]
fn c_picks_a_downloaded_file_and_says_it_matches_the_release() {
    let _turn = PICKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut screen, mut app, folder) = checked("file-matches");
    assert!(
        keys(&screen, &app).contains(&("C".to_owned(), "Check a downloaded file".to_owned())),
        "{:?}",
        keys(&screen, &app)
    );
    let file = folder.join("ledgerly-setup.exe");
    std::fs::write(&file, b"pretend installer bytes").unwrap();
    ledgerly_app::ui::dialogs::script_open_file(file);
    let text = frame(&mut screen, &mut app, &[(Key::C, NONE)]);
    let text = if text.contains("matches") {
        text
    } else {
        frame(&mut screen, &mut app, &[])
    };
    assert!(
        text.contains("ledgerly-setup.exe matches the release."),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "Its SHA-256 is {}, the release's for that file.",
            hex(b"pretend installer bytes")
        )),
        "{text}"
    );
}

#[test]
fn a_file_with_another_hash_does_not_match_and_says_not_to_run_it() {
    let _turn = PICKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut screen, mut app, folder) = checked("file-differs");
    let file = folder.join("ledgerly-setup.exe");
    std::fs::write(&file, b"tampered bytes").unwrap();
    ledgerly_app::ui::dialogs::script_open_file(file);
    let _ = frame(&mut screen, &mut app, &[(Key::C, NONE)]);
    let text = frame(&mut screen, &mut app, &[]);
    assert!(
        text.contains("ledgerly-setup.exe does not match the release. Do not run it."),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "Its SHA-256 is {}; the release's is {}.",
            hex(b"tampered bytes"),
            hex(b"pretend installer bytes")
        )),
        "{text}"
    );
}

#[test]
fn a_file_the_release_does_not_have_is_said_so() {
    let _turn = PICKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut screen, mut app, folder) = checked("file-other");
    let file = folder.join("other.bin");
    std::fs::write(&file, b"anything").unwrap();
    ledgerly_app::ui::dialogs::script_open_file(file);
    let _ = frame(&mut screen, &mut app, &[(Key::C, NONE)]);
    let text = frame(&mut screen, &mut app, &[]);
    assert!(
        text.contains("other.bin is not a file of release v99.0.0."),
        "{text}"
    );
}

#[test]
fn before_a_check_finds_a_release_there_is_no_c() {
    let (origin, _count) = release_server("v99.0.0");
    let checker = UpdateChecker::with_endpoints(&format!("{origin}/latest"), &[origin.as_str()]);
    let screen = BackupScreen::with_update_check(Tab::Updates, Some(dir("file-none")), checker);
    let app = AppCtx::default();
    assert!(
        !keys(&screen, &app).iter().any(|(k, _)| k == "C"),
        "{:?}",
        keys(&screen, &app)
    );
}
