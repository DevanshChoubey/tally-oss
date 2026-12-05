//! Round s30: a company shared over a connection, on this computer's own address (127.0.0.1).
//!
//! Provenance: `derived` from the module's rules (`ledgerly_api::lan`): only a computer with the
//! code says or reads anything, and a lost connection is made again at the next question.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ledgerly_api::lan::{Code, JoinError, Line, Sharing, share};
use ledgerly_api::password::Password;
use ledgerly_api::{Api, ApiError};
use ledgerly_core::Clock;
use time::OffsetDateTime;

fn kept(stem: &str) -> Arc<Mutex<Api>> {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s30_lan_{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    Arc::new(Mutex::new(api))
}

fn shared(api: &Arc<Mutex<Api>>, listener: TcpListener, code: Code) -> Sharing {
    let api = Arc::clone(api);
    share(
        listener,
        code,
        Arc::new(move |mut guest, request| {
            let reply = api.lock().unwrap().answer(&mut guest, request);
            Some((guest, reply))
        }),
    )
    .unwrap()
}

fn name(api: &Api) -> String {
    api.books().unwrap().value().unwrap().company.name.clone()
}

fn rename(api: &mut Api) {
    let mut company = api.books().unwrap().value().unwrap().company.clone();
    "Godavari Pumps".clone_into(&mut company.name);
    api.alter_company(&company).unwrap();
}

fn listener() -> TcpListener {
    TcpListener::bind(("127.0.0.1", 0)).unwrap()
}

fn at(sharing: &Sharing) -> String {
    format!("127.0.0.1:{}", sharing.port())
}

#[test]
fn a_code_is_read_as_people_type_it() {
    let code = Code::new();
    let text = code.text();
    assert_eq!(text.len(), 24, "five groups of four");
    assert_eq!(Code::read(&text), Some(code.clone()));
    assert_eq!(
        Code::read(&text.replace('-', " ").to_lowercase()),
        Some(code)
    );
    assert_eq!(Code::read("7KQ4-M2XD-9RTB-HC6W-3PN"), None, "too short");
    assert_eq!(
        Code::read("7KQ4-M2XD-9RTB-HC6W-3PN0"),
        None,
        "no 0 in a code"
    );
    assert_ne!(Code::new(), Code::new());
}

#[test]
fn another_computer_opens_the_company_and_works_on_it() {
    let host = kept("works");
    let sharing = shared(&host, listener(), Code::new());
    let line = Line::connect(&at(&sharing), sharing.code().clone(), "Godown").unwrap();
    let mut copy = Api::open_shared("the counter", Box::new(line)).unwrap();
    assert!(copy.is_shared_copy());
    assert_eq!(copy.books().unwrap(), host.lock().unwrap().books().unwrap());
    let guests: Vec<String> = sharing
        .guests()
        .into_iter()
        .map(|(_, g)| g.computer)
        .collect();
    assert_eq!(guests, ["Godown"]);

    rename(&mut copy);
    assert_eq!(name(&host.lock().unwrap()), "Godavari Pumps");
}

#[test]
fn a_wrong_code_is_not_accepted() {
    let host = kept("code");
    let sharing = shared(&host, listener(), Code::new());
    let joined = Line::connect(&at(&sharing), Code::new(), "Godown");
    assert_eq!(joined.unwrap_err(), JoinError::WrongCode);
    assert_eq!(sharing.guests().len(), 0);
    let nobody = listener().local_addr().unwrap().to_string();
    let joined = Line::connect(&nobody, Code::new(), "Godown");
    assert_eq!(joined.unwrap_err(), JoinError::NoAnswer);
}

#[test]
fn a_connection_is_made_again_after_it_is_lost() {
    let host = kept("again");
    let first = shared(&host, listener(), Code::new());
    let (port, code) = (first.port(), first.code().clone());
    let line = Line::connect(&at(&first), code.clone(), "Godown").unwrap();
    let mut copy = Api::open_shared("the counter", Box::new(line)).unwrap();
    drop(first);
    assert!(matches!(copy.catch_up(), Err(ApiError::Shared(_))));
    assert!(copy.keeper_lost());

    rename(&mut host.lock().unwrap());
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let _second = shared(&host, listener, code);
    assert!(copy.catch_up().unwrap());
    assert!(!copy.keeper_lost());
    assert_eq!(name(&copy), "Godavari Pumps");
}

/// Nothing of the company can be read off the wire.
#[test]
fn what_passes_over_the_network_is_sealed() {
    let host = kept("sealed");
    let sharing = shared(&host, listener(), Code::new());
    let tap = listener();
    let tapped = tap.local_addr().unwrap().to_string();
    let real = at(&sharing);
    let seen = std::thread::spawn(move || {
        let (caller, _) = tap.accept().unwrap();
        let keeper = TcpStream::connect(real).unwrap();
        let up = std::thread::spawn({
            let (mut from, mut to) = (caller.try_clone().unwrap(), keeper.try_clone().unwrap());
            move || {
                let _ended = std::io::copy(&mut from, &mut to);
                let _closed = to.shutdown(std::net::Shutdown::Both);
            }
        });
        let (mut from, mut to) = (keeper, caller);
        let mut seen = Vec::new();
        let mut part = vec![0; 65536];
        while let Ok(n @ 1..) = from.read(&mut part) {
            seen.extend_from_slice(&part[..n]);
            to.write_all(&part[..n]).unwrap();
        }
        let _closed = to.shutdown(std::net::Shutdown::Both);
        up.join().unwrap();
        seen
    });
    let line = Line::connect(&tapped, sharing.code().clone(), "Godown").unwrap();
    let copy = Api::open_shared("the counter", Box::new(line)).unwrap();
    drop(copy);
    drop(sharing);
    let seen = seen.join().unwrap();
    assert!(seen.len() > 100_000, "the company went over");
    for word in ["Godavari", "SQLite format"] {
        assert!(
            !seen.windows(word.len()).any(|w| w == word.as_bytes()),
            "{word}"
        );
    }
}

/// With security control on, the sign-in is said again on every new connection, after the hello.
#[test]
fn a_signed_in_computer_stays_signed_in_when_the_connection_is_made_again() {
    let host = kept("again-secured");
    let right = Password::new("godavari-1");
    host.lock()
        .unwrap()
        .enable_security("Ravi", &right)
        .unwrap();
    let first = shared(&host, listener(), Code::new());
    let (port, code) = (first.port(), first.code().clone());
    let line = Line::connect(&at(&first), code.clone(), "Godown").unwrap();
    assert!(line.sign_in_needed());
    let mut copy =
        Api::open_shared_signed_in("the counter", Box::new(line), "Ravi", &right).unwrap();
    drop(first);
    assert!(matches!(copy.catch_up(), Err(ApiError::Shared(_))));

    rename(&mut host.lock().unwrap());
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let second = shared(&host, listener, code);
    assert!(copy.catch_up().unwrap());
    assert_eq!(name(&copy), "Godavari Pumps");
    let users: Vec<Option<String>> = second
        .guests()
        .into_iter()
        .map(|(_, g)| g.user_name)
        .collect();
    assert_eq!(users, [Some("Ravi".to_owned())]);
}

#[test]
fn a_company_without_security_needs_no_sign_in() {
    let host = kept("no-sign-in");
    let sharing = shared(&host, listener(), Code::new());
    let line = Line::connect(&at(&sharing), sharing.code().clone(), "Godown").unwrap();
    assert!(!line.sign_in_needed());
}
