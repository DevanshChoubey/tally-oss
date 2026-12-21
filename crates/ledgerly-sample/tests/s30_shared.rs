//! Round s30: two computers work on one company, at the level of the API.
//!
//! Provenance: `derived` from the product's help, read 2026-12-05: with automatic numbering every
//! user sees the same next number, the first to save gets it, and the next user is told that the
//! number is used and what the new one is, and accepts again
//! (<https://help.tallysolutions.com/use-voucher-numbering-methods/>); each user works on an
//! isolated snapshot (<https://help.tallysolutions.com/tally-prime-server/tally-prime-server-faq/>).
//! A remote user signs in before the company opens: "Enter your Tally.NET ID and Password to login
//! for remote access" (<https://help.tallysolutions.com/tally-prime/connected-services/remote-access-tally/>),
//! and the company opens after the password is entered ("The company opens",
//! <https://help.tallysolutions.com/docs/te9rel65/Banking/login_to_comp_with_tssid.htm>), both read
//! 2026-12-05.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ledgerly_api::password::Password;
use ledgerly_api::shared::{Guest, Keeper, Reply, Request};
use ledgerly_api::{Api, ApiError, Command};
use ledgerly_core::{Clock, EventSeq, Outcome, UserId, VoucherId};
use ledgerly_model::{BaseVoucherKind, Books, Voucher};
use ledgerly_store::shared::Head;
use ledgerly_store::{Actor, Event, SqliteStore};
use time::OffsetDateTime;

/// The keeper in the same process. `cut` is the cable pulled out.
#[derive(Debug, Clone)]
struct Cable {
    api: Arc<Mutex<Api>>,
    guest: Arc<Mutex<Guest>>,
    cut: Arc<AtomicBool>,
}

impl Keeper for Cable {
    fn ask(&mut self, request: &Request) -> Result<Reply, String> {
        if self.cut.load(Ordering::SeqCst) {
            return Err("no answer".to_owned());
        }
        // Through bytes, as over a network.
        let text = serde_json::to_string(request).unwrap();
        let request = serde_json::from_str(&text).unwrap();
        let mut guest = self.guest.lock().unwrap();
        Ok(self.api.lock().unwrap().answer(&mut guest, request))
    }
}

fn kept(stem: &str) -> Arc<Mutex<Api>> {
    let path =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s30_shared_{stem}.ledgerly"));
    let _removed = std::fs::remove_file(&path);
    let api = ledgerly_sample::create(&path, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap();
    Arc::new(Mutex::new(api))
}

/// A cable to `api` on which nothing was said yet.
fn cable(api: &Arc<Mutex<Api>>) -> Cable {
    Cable {
        api: Arc::clone(api),
        guest: Arc::default(),
        cut: Arc::default(),
    }
}

fn hello(version: &str) -> Request {
    Request::Hello {
        version: version.to_owned(),
        computer: "Godown".to_owned(),
    }
}

/// A cable that said hello as this build.
fn greeted(api: &Arc<Mutex<Api>>) -> Cable {
    let mut cable = cable(api);
    let welcome = cable.ask(&hello(env!("CARGO_PKG_VERSION"))).unwrap();
    assert!(matches!(welcome, Reply::Welcome { .. }), "{welcome:?}");
    cable
}

fn join(api: &Arc<Mutex<Api>>) -> (Api, Cable) {
    let cable = greeted(api);
    let copy = Api::open_shared("the counter", Box::new(cable.clone())).unwrap();
    (copy, cable)
}

const START: Head = Head {
    seq: EventSeq(0),
    hash: [0; 32],
};

/// Whether `reply` refuses, with a reason, and carries no data.
fn refused(reply: &Reply) -> bool {
    matches!(reply, Reply::Refused(why) if !why.is_empty())
}

/// Whether `reply` refuses until a user signs in, and carries no data.
fn sign_in_first(reply: &Reply) -> bool {
    matches!(reply, Reply::SignInFirst)
}

fn secured(stem: &str) -> Arc<Mutex<Api>> {
    let host = kept(stem);
    host.lock()
        .unwrap()
        .enable_security("Ravi", &Password::new("godavari-1"))
        .unwrap();
    host
}

fn sign_in(password: &str) -> Request {
    // Through bytes, as the app sends it: a Secret is made only by serde.
    serde_json::from_value(serde_json::json!({
        "SignIn": { "name": "Ravi", "password": password }
    }))
    .unwrap()
}

fn books(api: &Api) -> Books {
    api.books().unwrap().value().unwrap().clone()
}

/// A new contra voucher like one in the sample.
fn contra(books: &Books) -> Voucher {
    let like = books
        .vouchers
        .values()
        .find(|v| {
            books.masters.voucher_types.get(&v.type_id).unwrap().base == BaseVoucherKind::Contra
        })
        .unwrap();
    Voucher {
        id: VoucherId(0),
        number: None,
        ..like.clone()
    }
}

fn post(api: &mut Api, shown: Option<&str>) -> Result<(VoucherId, String), ApiError> {
    let voucher = contra(&books(api));
    match api.execute_shown(Command::PostVoucher(voucher), shown)? {
        Outcome::Value(result) => {
            let v = result.posted.unwrap();
            Ok((v.id, v.number.unwrap().into()))
        }
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

#[test]
fn what_one_computer_saves_the_others_have_after_they_ask() {
    let host = kept("saves");
    let (mut first, _) = join(&host);
    let (mut second, _) = join(&host);
    assert_eq!(books(&first), books(&host.lock().unwrap()));

    let (id, _) = post(&mut first, None).unwrap();
    assert!(books(&host.lock().unwrap()).vouchers.contains_key(&id));
    assert!(
        !books(&second).vouchers.contains_key(&id),
        "its own snapshot"
    );
    assert!(second.catch_up().unwrap());
    assert!(!second.catch_up().unwrap(), "nothing more");

    let (id, _) = post(&mut host.lock().unwrap(), None).unwrap();
    for copy in [&mut first, &mut second] {
        copy.catch_up().unwrap();
        assert!(books(copy).vouchers.contains_key(&id));
        assert_eq!(books(copy), books(&host.lock().unwrap()));
        assert!(copy.verify().unwrap().is_ok());
    }
}

#[test]
fn the_second_to_save_is_told_the_new_number_and_saves_again() {
    let host = kept("numbers");
    let (mut first, _) = join(&host);
    let (mut second, _) = join(&host);
    let v = contra(&books(&first));
    let shown = first.next_voucher_number(v.type_id, v.date).unwrap();
    let shown = shown.value().unwrap().clone().unwrap();
    assert_eq!(
        second
            .next_voucher_number(v.type_id, v.date)
            .unwrap()
            .value()
            .unwrap()
            .as_ref(),
        Some(&shown),
        "both see the same number"
    );

    let (first_id, number) = post(&mut first, Some(&shown)).unwrap();
    assert_eq!(number, shown);
    let Err(ApiError::NumberTaken { shown: was, given }) = post(&mut second, Some(&shown)) else {
        panic!("the number was given twice");
    };
    assert_eq!(was, shown);
    assert_ne!(given, shown);
    let (second_id, number) = post(&mut second, Some(&given)).unwrap();
    assert_eq!(number, given);
    assert_ne!(first_id, second_id, "two vouchers");
    assert_eq!(books(&second), books(&host.lock().unwrap()));
}

#[test]
fn a_lost_computer_is_said_and_nothing_is_saved_until_it_is_back() {
    let host = kept("lost");
    let (mut copy, cable) = join(&host);
    let before = books(&copy);
    cable.cut.store(true, Ordering::SeqCst);
    assert!(matches!(post(&mut copy, None), Err(ApiError::Shared(_))));
    assert!(copy.keeper_lost());
    assert_eq!(books(&copy), before, "the books can still be read");
    cable.cut.store(false, Ordering::SeqCst);
    post(&mut copy, None).unwrap();
    assert!(!copy.keeper_lost());
}

#[test]
fn a_password_is_checked_where_the_company_is_kept() {
    let host = kept("users");
    let right = Password::new("godavari-1");
    host.lock()
        .unwrap()
        .enable_security("Ravi", &right)
        .unwrap();
    assert!(matches!(
        Api::open_shared_signed_in(
            "the counter",
            Box::new(greeted(&host)),
            "Ravi",
            &Password::new("wrong")
        ),
        Err(ApiError::SignInRefused(_))
    ));
    let mut copy =
        Api::open_shared_signed_in("the counter", Box::new(greeted(&host)), "Ravi", &right)
            .unwrap();
    let (id, _) = post(&mut copy, None).unwrap();
    // The computer that keeps the company has its own user signed in, and keeps them.
    assert!(books(&host.lock().unwrap()).vouchers.contains_key(&id));
    copy.sign_out();
    assert!(matches!(copy.books(), Err(ApiError::SignInRequired)));
    assert!(matches!(
        copy.change_own_password(&right, &Password::new("x")),
        Err(ApiError::SignInRequired)
    ));
    copy.sign_in("Ravi", &right).unwrap();
    assert!(matches!(
        copy.change_own_password(&right, &Password::new("x")),
        Err(ApiError::Shared(_))
    ));
}

#[test]
fn a_computer_that_is_not_signed_in_saves_nothing() {
    let host = kept("guest");
    let (mut copy, cable) = join(&host);
    let at_join = books(&copy);
    host.lock()
        .unwrap()
        .enable_security("Ravi", &Password::new("godavari-1"))
        .unwrap();
    // Made on the copy as it was before security was switched on.
    let error = post(&mut copy, None).unwrap_err();
    assert!(matches!(error, ApiError::SignInRequired), "{error}");
    // Nor does one that does not check for itself.
    let mut cable = cable;
    let path = host.lock().unwrap().company_file().to_owned();
    let at = SqliteStore::open(&path).unwrap().head().unwrap();
    let request = Request::Save {
        at,
        events: vec![Event::PeriodLocked {
            until: time::Date::from_ordinal_date(2026, 1).unwrap(),
        }],
        actor: Actor::User(UserId(1)),
        reason: None,
    };
    assert!(matches!(cable.ask(&request), Ok(Reply::Refused(_))));
    assert_eq!(books(&host.lock().unwrap()), at_join);
}

#[test]
fn backups_and_encryption_are_made_where_the_company_is_kept() {
    let host = kept("backup");
    let (mut copy, _) = join(&host);
    assert!(matches!(copy.back_up_now(), Err(ApiError::Shared(_))));
    assert!(copy.run_scheduled_backup().unwrap().is_none());
    assert!(matches!(
        copy.encrypt_company("x"),
        Err(ApiError::Shared(_))
    ));
}

#[test]
fn a_secured_company_gives_nothing_before_a_user_signs_in() {
    let host = secured("reads");
    let mut cable = cable(&host);
    let welcome = cable.ask(&hello(env!("CARGO_PKG_VERSION"))).unwrap();
    assert!(
        matches!(welcome, Reply::Welcome { sign_in: true }),
        "{welcome:?}"
    );
    for request in [Request::Open, Request::Since(START)] {
        let reply = cable.ask(&request).unwrap();
        assert!(
            sign_in_first(&reply),
            "{request:?} before sign-in: {reply:?}"
        );
    }
    let wrong = cable.ask(&sign_in("wrong")).unwrap();
    assert!(refused(&wrong), "{wrong:?}");
    assert!(sign_in_first(&cable.ask(&Request::Open).unwrap()));

    let ok = cable.ask(&sign_in("godavari-1")).unwrap();
    assert!(matches!(ok, Reply::SignedIn(_)), "{ok:?}");
    assert!(matches!(cable.ask(&Request::Open), Ok(Reply::Company(_))));
    assert!(matches!(
        cable.ask(&Request::Since(START)),
        Ok(Reply::Records(r)) if !r.is_empty()
    ));

    cable.ask(&Request::SignOut).unwrap();
    for request in [Request::Open, Request::Since(START)] {
        let reply = cable.ask(&request).unwrap();
        assert!(
            sign_in_first(&reply),
            "{request:?} after sign-out: {reply:?}"
        );
    }
}

#[test]
fn nothing_is_answered_before_hello() {
    let host = kept("unhello");
    let mut cable = cable(&host);
    for request in [Request::Open, Request::Since(START), Request::SignOut] {
        let reply = cable.ask(&request).unwrap();
        assert!(refused(&reply), "{request:?} before hello: {reply:?}");
    }
    let secured = secured("unhello-secured");
    let mut cable = self::cable(&secured);
    let reply = cable.ask(&sign_in("godavari-1")).unwrap();
    assert!(refused(&reply), "sign-in before hello: {reply:?}");
}

#[test]
fn nothing_is_answered_after_a_refused_hello() {
    let host = kept("old");
    let mut cable = cable(&host);
    let reply = cable.ask(&hello("0.0.1")).unwrap();
    assert!(refused(&reply), "{reply:?}");
    for request in [Request::Open, Request::Since(START)] {
        let reply = cable.ask(&request).unwrap();
        assert!(
            refused(&reply),
            "{request:?} after a refused hello: {reply:?}"
        );
    }
}

#[test]
fn without_security_a_greeted_computer_reads_as_before() {
    let host = kept("open");
    let mut cable = cable(&host);
    let welcome = cable.ask(&hello(env!("CARGO_PKG_VERSION"))).unwrap();
    assert!(
        matches!(welcome, Reply::Welcome { sign_in: false }),
        "{welcome:?}"
    );
    assert!(matches!(cable.ask(&Request::Open), Ok(Reply::Company(_))));
    assert!(matches!(
        cable.ask(&Request::Since(START)),
        Ok(Reply::Records(_))
    ));
    let copy = Api::open_shared("the counter", Box::new(cable)).unwrap();
    assert_eq!(books(&copy), books(&host.lock().unwrap()));
}

#[test]
fn a_secured_company_opens_only_signed_in() {
    let host = secured("open-signed");
    let refused = Api::open_shared("the counter", Box::new(greeted(&host)));
    assert!(
        matches!(refused, Err(ApiError::SignInRequired)),
        "{refused:?}"
    );
    let copy = Api::open_shared_signed_in(
        "the counter",
        Box::new(greeted(&host)),
        "Ravi",
        &Password::new("godavari-1"),
    )
    .unwrap();
    // Signed in already: the copy reads without asking again.
    assert_eq!(books(&copy), books(&host.lock().unwrap()));
    assert_eq!(copy.signed_in().map(|u| u.name), Some("Ravi".to_owned()));
}

#[test]
fn a_joined_computer_signs_in_when_the_keeper_switches_security_on() {
    let host = kept("secured-later");
    let (mut copy, _) = join(&host);
    let right = Password::new("godavari-1");
    host.lock()
        .unwrap()
        .enable_security("Ravi", &right)
        .unwrap();
    // The copy never saw security switched on: the keeper gives it nothing more until a user
    // signs in, and the copy says so.
    assert!(matches!(copy.catch_up(), Err(ApiError::SignInRequired)));
    let user = copy.sign_in("Ravi", &right).unwrap();
    assert_eq!(user.name, "Ravi");
    assert!(copy.security_enabled(), "the copy has the newest books");
    let (id, _) = post(&mut copy, None).unwrap();
    assert!(books(&host.lock().unwrap()).vouchers.contains_key(&id));
}

/// Provenance: derived. "Only active users are allowed to log in to the company"
/// (<https://help.tallysolutions.com/docs/te9rel66/Data_Management/security-tally.htm>, read
/// 2026-12-21). A user made inactive while signed in on another computer is a user no more: the
/// keeper gives that computer nothing further, whether the change was made in the keeper's own
/// program or by another program on the same file.
#[test]
fn a_user_made_inactive_while_signed_in_gets_nothing_more() {
    for by_another_program in [false, true] {
        let host = secured(if by_another_program {
            "inactive-elsewhere"
        } else {
            "inactive"
        });
        let password = Password::new("counter-1");
        let user = host
            .lock()
            .unwrap()
            .create_user("Asha", "Data Entry", &password)
            .unwrap();
        let mut cable = greeted(&host);
        let request = serde_json::from_value(serde_json::json!({
            "SignIn": { "name": "Asha", "password": "counter-1" }
        }))
        .unwrap();
        assert!(matches!(cable.ask(&request), Ok(Reply::SignedIn(id)) if id == user));
        assert!(matches!(
            cable.ask(&Request::Since(START)),
            Ok(Reply::Records(_))
        ));

        if by_another_program {
            let path = host.lock().unwrap().company_file().to_owned();
            let mut other = Api::open(&path).unwrap();
            other.sign_in("Ravi", &Password::new("godavari-1")).unwrap();
            other.alter_user(user, "Data Entry", false).unwrap();
        } else {
            host.lock()
                .unwrap()
                .alter_user(user, "Data Entry", false)
                .unwrap();
        }
        for request in [Request::Open, Request::Since(START)] {
            let reply = cable.ask(&request).unwrap();
            assert!(sign_in_first(&reply), "{request:?}: {reply:?}");
        }
    }
}
