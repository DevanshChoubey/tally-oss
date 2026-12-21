//! Round s110: a computer on the network that tries one password after another is made to wait, and
//! the computer that keeps the company never is.
//!
//! Provenance: `derived` from the rule in `sign_in_guesses.rs`: three wrong passwords in a row are
//! free, and after the fourth the next try waits 5 seconds.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

mod s23_fixture;

use std::net::IpAddr;

use ledgerly_api::shared::{Guest, Reply, Request};
use ledgerly_api::{Api, Password};
use s23_fixture::company_file;

/// A computer that has said hello.
fn guest(api: &mut Api, last: u8) -> Guest {
    let mut guest = Guest {
        address: Some(IpAddr::from([192, 168, 1, last])),
        ..Guest::default()
    };
    let hello = Request::Hello {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        computer: format!("DESK-{last}"),
    };
    let welcome = api.answer(&mut guest, hello);
    assert!(
        matches!(welcome, Reply::Welcome { sign_in: true }),
        "{welcome:?}"
    );
    guest
}

fn sign_in(api: &mut Api, guest: &mut Guest, name: &str, password: &str) -> Reply {
    let request = Request::SignIn {
        name: name.to_owned(),
        // As it arrives: the text of a message.
        password: serde_json::from_value(password.into()).unwrap(),
    };
    api.answer(guest, request)
}

fn refused(reply: &Reply, says: &str) {
    let Reply::Refused(why) = reply else {
        panic!("expected a refusal, got {reply:?}");
    };
    assert!(why.contains(says), "{why}");
}

#[test]
fn wrong_passwords_over_the_network_wait_and_the_main_computer_does_not() {
    let (_dir, mut api) = company_file();
    api.enable_security("Meera", &Password::new("admin-pass"))
        .unwrap();
    api.create_user("Asha", "Data Entry", &Password::new("asha-pass"))
        .unwrap();
    api.sign_out();

    let mut desk = guest(&mut api, 7);
    for n in 1..=4 {
        let guess = format!("guess-{n}");
        refused(&sign_in(&mut api, &mut desk, "Meera", &guess), "is wrong");
    }
    // Now a wait, whatever is typed, or a right guess would be told by its answer.
    let waits = "too many wrong passwords";
    refused(&sign_in(&mut api, &mut desk, "Meera", "guess-5"), waits);
    refused(&sign_in(&mut api, &mut desk, "Meera", "admin-pass"), waits);
    // Connecting again is no way round it, and neither is another computer for the same user.
    let mut again = guest(&mut api, 7);
    refused(&sign_in(&mut api, &mut again, "Asha", "asha-pass"), waits);
    let mut other = guest(&mut api, 8);
    refused(&sign_in(&mut api, &mut other, "Meera", "admin-pass"), waits);
    assert_eq!(desk.user, None);

    // Meera signs in on the computer that keeps the company, and Asha from another one, at once.
    api.sign_in("Meera", &Password::new("admin-pass")).unwrap();
    let reply = sign_in(&mut api, &mut other, "Asha", "asha-pass");
    assert!(matches!(reply, Reply::SignedIn(_)), "{reply:?}");
}
