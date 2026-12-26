//! One company worked on from several computers (round s30).
//!
//! Behaviour from the product's help, read 2026-12-05: several users load one company at once and
//! each works on an isolated snapshot
//! (<https://help.tallysolutions.com/tally-prime-server/tally-prime-server-faq/>); with automatic
//! numbering the first to save gets the number, and the next user is told "Voucher Number 1 already
//! used! The new number will be 2!" and accepts again
//! (<https://help.tallysolutions.com/use-voucher-numbering-methods/>).
//!
//! One computer keeps the file; its [`Api`] answers the others ([`Api::answer`]). Another computer
//! opens a copy ([`Api::open_shared`]): an ordinary [`Api`] over a store in memory, whose changes
//! are saved by the keeper, and only while both stand at the same record
//! ([`ledgerly_store::shared`]). Passwords are checked by the keeper; a copy holds no hash of one.
//! Nothing here opens a connection: [`Keeper`] is how a copy reaches the keeper ([`crate::lan`] is
//! the one over the network, opened only when the user asks).

use std::fmt;
use std::time::Instant;

use ledgerly_core::{EventSeq, OffsetDateTime, UserId};
use ledgerly_store::StoreError;
use ledgerly_store::shared::Head;
use ledgerly_store::{Actor, AuditMeta, AuditRecord, CommitReceipt, Event, SqliteStore, Store};
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::facade::Api;
use crate::password::Password;
use crate::sign_in_guesses::Try;
use crate::users::UserAccount;

/// The most records one answer carries. A copy that is further behind asks again.
const PAGE: usize = 2000;

/// What a copy asks the computer that keeps the file.
#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    /// The first thing said. Both computers must work out the same figures, so both run one build.
    Hello {
        /// The build that asks.
        version: String,
        /// The computer's name, for the list of computers connected.
        computer: String,
    },
    /// The company, whole.
    Open,
    /// Checks a user's password.
    SignIn {
        /// The user's name.
        name: String,
        /// The password.
        password: Secret,
    },
    /// Nobody is signed in on that computer any more.
    SignOut,
    /// The records after this one.
    Since(Head),
    /// Saves a change worked out on the books as they stand at `at`.
    Save {
        /// Where the copy stands.
        at: Head,
        /// The change.
        events: Vec<Event>,
        /// Who made it, as the copy sees it.
        actor: Actor,
        /// Why, when the audit record says so.
        reason: Option<String>,
    },
}

/// A password on its way to the keeper. Its text is never shown.
#[derive(Serialize, Deserialize)]
pub struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// The keeper's answer.
#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    /// The hello is taken. `sign_in`: the company uses security control, so a user signs in
    /// before anything of it is given.
    Welcome {
        /// Whether a user must sign in first.
        sign_in: bool,
    },
    /// The company, whole.
    Company(Vec<u8>),
    /// The password is right; the user's number.
    SignedIn(UserId),
    /// Records the copy does not have yet, oldest first: what it asked for, or what it saved.
    Records(Vec<AuditRecord>),
    /// Another computer saved first. Nothing was saved.
    Moved,
    /// The copy is of other books (a backup was restored): it must be opened again.
    Replaced,
    /// Not done: the company uses security control and nobody has signed in on that computer.
    /// Nothing of the company is given.
    SignInFirst,
    /// Not done, and why.
    Refused(String),
}

/// How a copy reaches the computer that keeps the file.
pub trait Keeper: fmt::Debug + Send {
    /// Asks and waits for the answer.
    ///
    /// # Errors
    /// Why there is no answer, in words for the user. The change may or may not have been saved.
    fn ask(&mut self, request: &Request) -> Result<Reply, String>;
}

/// Another computer, as the keeper knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guest {
    /// Its address, when the connection has one.
    pub address: Option<std::net::IpAddr>,
    /// Its name.
    pub computer: String,
    /// When it connected, by this computer's clock.
    pub since: Option<OffsetDateTime>,
    /// Who signed in on it.
    pub user: Option<UserId>,
    /// Their name.
    pub user_name: Option<String>,
}

/// A copy's way to its keeper.
#[derive(Debug)]
pub(crate) struct Upstream {
    keeper: Box<dyn Keeper>,
    lost: bool,
}

impl Upstream {
    fn ask(&mut self, request: &Request) -> Result<Reply, ApiError> {
        let answer = self.keeper.ask(request);
        self.lost = answer.is_err();
        match answer {
            Ok(Reply::Refused(why)) | Err(why) => Err(ApiError::Shared(why)),
            Ok(Reply::SignInFirst) => Err(ApiError::SignInRequired),
            Ok(Reply::Replaced) => Err(ApiError::Shared(
                "the books of this company were replaced on the computer that keeps it; open it \
                 again"
                    .to_owned(),
            )),
            Ok(reply) => Ok(reply),
        }
    }
}

fn unexpected() -> ApiError {
    ApiError::Shared("the other computer gave an answer this one does not know".to_owned())
}

impl Api {
    /// Opens the company another computer keeps. `name` says where it is, in words.
    ///
    /// # Errors
    /// [`ApiError::Shared`] when the keeper does not answer or refuses; as [`Api::open`] otherwise.
    pub fn open_shared(name: &str, keeper: Box<dyn Keeper>) -> Result<Self, ApiError> {
        let upstream = Upstream {
            keeper,
            lost: false,
        };
        Self::open_upstream(name, upstream)
    }

    /// Opens the company another computer keeps, signing `user` in with `password` first: a company
    /// with security control gives nothing of itself before a user signs in.
    ///
    /// # Errors
    /// [`ApiError::SignInRefused`] for a wrong name or password; as [`Api::open_shared`] otherwise.
    pub fn open_shared_signed_in(
        name: &str,
        keeper: Box<dyn Keeper>,
        user: &str,
        password: &Password,
    ) -> Result<Self, ApiError> {
        let mut upstream = Upstream {
            keeper,
            lost: false,
        };
        let request = Request::SignIn {
            name: user.to_owned(),
            password: Secret(password.expose().to_owned()),
        };
        let id = match upstream.ask(&request) {
            Ok(Reply::SignedIn(id)) => id,
            Ok(_) => return Err(unexpected()),
            Err(ApiError::Shared(why)) if !upstream.lost => {
                return Err(ApiError::SignInRefused(why));
            }
            Err(e) => return Err(e),
        };
        let mut api = Self::open_upstream(name, upstream)?;
        let account = api.known_user(id)?;
        api.session.signed_in = Some(account.id);
        api.set_actor(Actor::User(account.id));
        Ok(api)
    }

    fn open_upstream(name: &str, mut upstream: Upstream) -> Result<Self, ApiError> {
        let Reply::Company(image) = upstream.ask(&Request::Open)? else {
            return Err(unexpected());
        };
        let mut api = Self::from_store(SqliteStore::from_snapshot(name, &image)?)?;
        api.upstream = Some(upstream);
        Ok(api)
    }

    /// Whether another computer keeps this company.
    #[must_use]
    pub fn is_shared_copy(&self) -> bool {
        self.upstream.is_some()
    }

    /// Whether the signed-in user may share this company with other computers.
    ///
    /// # Errors
    /// [`ApiError::Shared`] for a company another computer keeps, [`ApiError::Security`] for a user
    /// who is not an administrator of a company with security control.
    pub fn may_share(&self) -> Result<(), ApiError> {
        self.guard_kept_here("share it")?;
        self.guard_admin_when_secured("share the company with other computers")
    }

    /// Whether the computer that keeps this company did not answer the last time it was asked.
    #[must_use]
    pub fn keeper_lost(&self) -> bool {
        self.upstream.as_ref().is_some_and(|u| u.lost)
    }

    /// Brings the books up to date with what was saved elsewhere: by the other computers, for a
    /// copy, and by another program on the same file, for a company kept here (round s110). `true`
    /// when there was something. When there was nothing it costs one question to the keeper, or one
    /// read of the newest record.
    ///
    /// # Errors
    /// [`ApiError::Shared`] when the keeper does not answer; the copy stays as it was.
    /// [`ApiError::Store`] when the file cannot be read.
    pub fn catch_up(&mut self) -> Result<bool, ApiError> {
        if self.upstream.is_none() {
            return self.follow_file();
        }
        let mut changed = false;
        while let Some(upstream) = self.upstream.as_mut() {
            let Reply::Records(records) = upstream.ask(&Request::Since(self.at))? else {
                return Err(unexpected());
            };
            if records.is_empty() {
                break;
            }
            self.take_records(&records)?;
            changed = true;
        }
        Ok(changed)
    }

    /// Adds the keeper's records to the copy and to the books.
    fn take_records(&mut self, records: &[AuditRecord]) -> Result<CommitReceipt, ApiError> {
        let Some(last) = records.last() else {
            return Err(unexpected());
        };
        self.store_mut().append_records(records)?;
        let events: Vec<Event> = records.iter().map(|r| r.event.clone()).collect();
        let receipt = CommitReceipt {
            seqs: records.iter().map(|r| r.seq).collect(),
            last_hash: last.hash,
        };
        self.settle(&events, &receipt)?;
        Ok(receipt)
    }

    /// Saves `events` on the books they were worked out on: here, or by the keeper. The books then
    /// hold them.
    ///
    /// # Errors
    /// [`StoreError::Moved`] when another writer was first: nothing was saved, and the books here
    /// are not the newest. The errors of [`ledgerly_store::Store::commit`] and [`ApiError::Shared`].
    pub(crate) fn save(
        &mut self,
        events: &[Event],
        meta: &AuditMeta,
    ) -> Result<CommitReceipt, ApiError> {
        self.may_save()?;
        let at = self.at;
        let Some(upstream) = self.upstream.as_mut() else {
            let receipt = self.store_mut().commit_at(at, events, meta)?;
            self.settle(events, &receipt)?;
            return Ok(receipt);
        };
        let request = Request::Save {
            at,
            events: events.to_vec(),
            actor: meta.actor.clone(),
            reason: meta.reason.clone(),
        };
        match upstream.ask(&request)? {
            Reply::Records(records) => self.take_records(&records),
            Reply::Moved => Err(StoreError::Moved.into()),
            Reply::Welcome { .. }
            | Reply::Company(_)
            | Reply::SignedIn(_)
            | Reply::Replaced
            | Reply::SignInFirst
            | Reply::Refused(_) => Err(unexpected()),
        }
    }

    /// Reads what was saved by another writer (another program on this file, or another computer).
    pub(crate) fn read_newest(&mut self) -> Result<(), ApiError> {
        if self.upstream.is_some() {
            self.catch_up().map(|_| ())
        } else {
            self.reload()
        }
    }

    /// Asks the keeper whether the password is right. `None` when the company is kept here.
    pub(crate) fn ask_keeper_to_sign_in(
        &mut self,
        name: &str,
        password: &Password,
    ) -> Option<Result<UserId, ApiError>> {
        let upstream = self.upstream.as_mut()?;
        let request = Request::SignIn {
            name: name.to_owned(),
            password: Secret(password.expose().to_owned()),
        };
        Some(match upstream.ask(&request) {
            Ok(Reply::SignedIn(user)) => Ok(user),
            Ok(_) => Err(unexpected()),
            Err(ApiError::Shared(why)) if !upstream.lost => Err(ApiError::SignInRefused(why)),
            Err(e) => Err(e),
        })
    }

    /// Tells the keeper that nobody is signed in here any more.
    pub(crate) fn tell_keeper_signed_out(&mut self) {
        if let Some(upstream) = self.upstream.as_mut()
            && let Err(e) = upstream.ask(&Request::SignOut)
        {
            tracing::warn!(error = %e, "the keeper was not told of a sign-out");
        }
    }

    /// Refuses `what` on a copy: the computer that keeps the file does it.
    pub(crate) fn guard_kept_here(&self, what: &str) -> Result<(), ApiError> {
        if self.upstream.is_some() {
            return Err(ApiError::Shared(format!(
                "{what} on the computer that keeps this company"
            )));
        }
        Ok(())
    }

    /// Answers another computer. What it may do is what its signed-in user may do.
    pub fn answer(&mut self, guest: &mut Guest, request: Request) -> Reply {
        // The users, and what each may do, are those of the file as it is now: another program on
        // it may have made one inactive.
        if let Err(e) = self.catch_up() {
            return Reply::Refused(e.to_string());
        }
        let own = std::mem::replace(&mut self.session.signed_in, guest.user);
        let reply = self.answer_as(guest, request);
        self.session.signed_in = own;
        reply.unwrap_or_else(|e| Reply::Refused(e.to_string()))
    }

    /// What a guest may not ask yet, with its user as the signed-in one ([`Api::answer`]): anything before a hello this build took, and the company's
    /// data before a user signs in on a company with security control. The product's remote user
    /// signs in before the company opens ("Enter your Tally.NET ID and Password to login for remote
    /// access", <https://help.tallysolutions.com/tally-prime/connected-services/remote-access-tally/>,
    /// read 2026-12-05).
    fn may_ask(&self, guest: &Guest, request: &Request) -> Option<Reply> {
        if guest.since.is_none() {
            return match request {
                Request::Hello { .. } => None,
                Request::Open
                | Request::SignIn { .. }
                | Request::SignOut
                | Request::Since(_)
                | Request::Save { .. } => Some(Reply::Refused(
                    "this computer has not said which version of Ledgerly it runs; join the \
                     company again"
                        .to_owned(),
                )),
            };
        }
        match request {
            Request::Open | Request::Since(_)
                // A user made inactive while signed in there gets nothing more either.
                if self.guard_signed_in().is_err() =>
            {
                Some(Reply::SignInFirst)
            }
            Request::Hello { .. }
            | Request::Open
            | Request::SignIn { .. }
            | Request::SignOut
            | Request::Since(_)
            | Request::Save { .. } => None,
        }
    }

    fn answer_as(&mut self, guest: &mut Guest, request: Request) -> Result<Reply, ApiError> {
        if let Some(refused) = self.may_ask(guest, &request) {
            return Ok(refused);
        }
        match request {
            Request::Hello { version, computer } => {
                let own = env!("CARGO_PKG_VERSION");
                if version != own {
                    return Ok(Reply::Refused(format!(
                        "the computer that keeps this company runs Ledgerly {own} and this one runs \
                         {version}; put the same version on both"
                    )));
                }
                guest.computer = computer;
                guest.since = Some(self.clock().now());
                Ok(Reply::Welcome {
                    sign_in: self.security_enabled(),
                })
            }
            Request::Open => Ok(Reply::Company(self.store().snapshot()?)),
            Request::SignIn { name, password } => {
                let user = self.check_guest_password(guest, &name, &Password::new(password.0))?;
                guest.user = Some(user.id);
                guest.user_name = Some(user.name);
                Ok(Reply::SignedIn(user.id))
            }
            Request::SignOut => {
                guest.user = None;
                guest.user_name = None;
                Ok(Reply::Records(Vec::new()))
            }
            Request::Since(at) => self.records_after(at),
            Request::Save {
                at,
                events,
                actor,
                reason,
            } => self.save_for(at, &events, &actor, reason),
        }
    }

    /// [`Api::check_password`] for a guest: after a few wrong ones it is not looked at before a
    /// wait is over (`sign_in_guesses.rs`). Requests are answered one at a time, so a computer that
    /// connects several times gets no more tries.
    fn check_guest_password(
        &mut self,
        guest: &Guest,
        name: &str,
        password: &Password,
    ) -> Result<UserAccount, ApiError> {
        let tried = Try::new(guest.address, &guest.computer, name);
        if let Some(wait) = self.session.guesses.wait(&tried, Instant::now()) {
            // Rounded up, so that a try after that many seconds is answered.
            let seconds = wait.as_millis().div_ceil(1000);
            return Err(ApiError::SignInRefused(format!(
                "there were too many wrong passwords from this computer or for this user; wait \
                 {seconds} seconds and try again, or sign in on the computer that keeps the company"
            )));
        }
        let checked = self.check_password(name, password);
        match &checked {
            Ok(_) => self.session.guesses.right(&tried),
            Err(ApiError::SignInRefused(_)) => {
                self.session.guesses.wrong(&tried, Instant::now());
            }
            // The password was not looked at.
            Err(_) => {}
        }
        checked
    }

    /// The records after `at`, when the log holds `at` itself.
    fn records_after(&self, at: Head) -> Result<Reply, ApiError> {
        let mut records = self.store().events(at.seq, PAGE)?;
        if at.seq == EventSeq(0) {
            return Ok(Reply::Records(records));
        }
        if records
            .first()
            .is_none_or(|r| r.seq != at.seq || r.hash != at.hash)
        {
            return Ok(Reply::Replaced);
        }
        records.remove(0);
        Ok(Reply::Records(records))
    }

    fn save_for(
        &mut self,
        at: Head,
        events: &[Event],
        actor: &Actor,
        reason: Option<String>,
    ) -> Result<Reply, ApiError> {
        // Another program on this file may have saved since.
        if at != self.at && self.store().head()? != self.at {
            self.reload()?;
        }
        if at != self.at {
            return Ok(Reply::Moved);
        }
        self.guard_change(events, actor)?;
        let mut meta = crate::facade::audit_meta(actor, self.clock());
        meta.reason = reason;
        let receipt = match self.save(events, &meta) {
            Err(ApiError::Store(StoreError::Moved)) => return Ok(Reply::Moved),
            other => other?,
        };
        let Some(first) = receipt.seqs.first() else {
            return Ok(Reply::Records(Vec::new()));
        };
        Ok(Reply::Records(self.store().events(*first, events.len())?))
    }
}
