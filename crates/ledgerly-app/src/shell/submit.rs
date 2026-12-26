//! Sends one `ledgerly-api` command to the worker and turns the answer into what a screen shows
//! (spec 7, rule D1). A screen holds the [`Ticket`] and polls it each frame; it never waits.
//!
//! A screen shows a booked change only from [`CommandReply::Booked`], which carries the engine's
//! own [`CommandResult`]. The draft on screen is never shown as saved.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ledgerly_api::{Api, Books, Command, CommandResult, SavedVoucher};
use ledgerly_core::{Outcome, Unsupported, VoucherId};

use super::credit_question::{CreditAsked, run_asking};
use super::stand::{Saving, Stand};
use crate::worker::{ApiWorker, Poll, Ticket};

/// The answer to one command, as a screen needs it.
#[derive(Debug)]
pub enum CommandReply {
    /// The engine computed the change and the store saved it.
    Booked(Box<CommandResult>),
    /// The engine does not handle this case yet. Nothing was saved.
    Unsupported(Unsupported),
    /// The engine refused the change, or the store failed. Nothing was saved. The text says why.
    Failed(String),
}

/// Counts the changes after which the shell must fetch the books again: a company opened or
/// created, and every command that saved something. The shell compares [`change_count`] with the
/// value it last saw; screens that show engine figures read it only through
/// [`super::books_print`], to ask for their figures again after a change.
///
/// Each company worker has its own count (its "change domain", [`ChangeDomain`]), entered by the
/// thread that started the worker (the UI thread) and by the worker's own thread, so a change
/// saved through one worker is seen by the screens over that worker and by no other. Before,
/// one process-wide count was shared: under threaded `cargo test`, a change noted by one test's
/// company sent another test's screens back to reading (`s5_ai_screens` failed about one run
/// in three). A change noted on a thread that has entered no domain goes in [`SHARED`], which every
/// thread sees, as every change did before.
static SHARED: AtomicU64 = AtomicU64::new(0);

/// Hands each new change domain its own starting point, so a screen that last saw a count in
/// one domain sees a different count once its thread enters another (a company opened is a
/// change).
static NEXT_DOMAIN: AtomicU64 = AtomicU64::new(1);

/// How far apart the domains' starting points are: no domain notes this many changes.
const DOMAIN_SPAN: u64 = 1 << 32;

thread_local! {
    static DOMAIN: RefCell<Option<ChangeDomain>> = const { RefCell::new(None) };
}

/// One company worker's change count and its notes about vouchers, shared by the threads that
/// entered it.
#[derive(Debug, Clone)]
pub struct ChangeDomain {
    count: Arc<AtomicU64>,
    notes: Arc<Mutex<VecDeque<VoucherNote>>>,
    /// Saves held back until the user answers about a party's credit, oldest first.
    credit: Arc<Mutex<VecDeque<CreditAsked>>>,
    /// Whether a shell looks for held saves here, so that a question about stock is seen.
    asks: Arc<AtomicBool>,
}

/// What the shell's notice says about a voucher (UX review F-08): the same notice whichever
/// screen saved it, because the worker notes it, not the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoucherNote {
    /// A voucher was saved; the engine's facts about it.
    Saved(Box<SavedVoucher>),
    /// A voucher was saved, and its facts could not be read back. The reason is not shown as a
    /// figure.
    SavedUnread(VoucherId),
    /// A saved voucher was altered; the engine's facts after the change (round s32).
    Altered(Box<SavedVoucher>),
    /// A saved voucher was cancelled; the engine's facts as they were before.
    Cancelled(Box<SavedVoucher>),
    /// A saved voucher was deleted; the engine's facts as they were before.
    Deleted(Box<SavedVoucher>),
}

impl ChangeDomain {
    /// A new domain, starting where no other domain's count can be.
    #[must_use]
    pub fn new() -> Self {
        let base = NEXT_DOMAIN
            .fetch_add(1, Ordering::SeqCst)
            .wrapping_mul(DOMAIN_SPAN);
        Self {
            count: Arc::new(AtomicU64::new(base)),
            notes: Arc::default(),
            credit: Arc::default(),
            asks: Arc::default(),
        }
    }

    /// Makes this the calling thread's domain: [`note_changed`] and the shell's change count on
    /// this thread use it from now on.
    pub fn enter(&self) {
        let domain = self.clone();
        DOMAIN.with(|d| *d.borrow_mut() = Some(domain));
    }
}

impl Default for ChangeDomain {
    fn default() -> Self {
        Self::new()
    }
}

/// Tells the shell that the books changed (a company was opened, or a command saved something),
/// so it fetches them again. [`send`] calls this after a saved command; code that runs a saving
/// command on the worker some other way should call it too. The change goes in the calling
/// thread's domain, or in the shared count when the thread has entered none.
pub fn note_changed() {
    DOMAIN.with(|d| match d.borrow().as_ref() {
        Some(domain) => {
            domain.count.fetch_add(1, Ordering::SeqCst);
        }
        None => {
            SHARED.fetch_add(1, Ordering::SeqCst);
        }
    });
}

/// Notes that voucher `id` was saved, for the shell's notice. Call it on the worker, after the post;
/// [`send_voucher`] does. On a thread that has entered no domain there is no shell to tell.
pub fn note_saved(api: &Api, id: VoucherId) {
    let note = match api.saved_voucher(id) {
        Ok(Outcome::Value(saved)) => VoucherNote::Saved(Box::new(saved)),
        Ok(Outcome::Unsupported(_)) | Err(_) => VoucherNote::SavedUnread(id),
    };
    note_voucher(note);
}

/// Queues `note` in the calling thread's domain.
pub(crate) fn note_voucher(note: VoucherNote) {
    DOMAIN.with(|d| {
        if let Some(domain) = d.borrow().as_ref() {
            domain
                .notes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(note);
        }
    });
}

/// Takes the newest note of the calling thread's domain, dropping older ones: the notice has room
/// for one voucher, and the newest save is the one the person is looking at.
pub(crate) fn take_voucher_note() -> Option<VoucherNote> {
    DOMAIN.with(|d| {
        let binding = d.borrow();
        let mut notes = binding
            .as_ref()?
            .notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let newest = notes.pop_back();
        notes.clear();
        newest
    })
}

/// Whether a shell draws the questions of the calling thread's domain. A screen drawn by itself
/// has none, and a save held for its answer would wait for nobody.
pub(super) fn has_shell() -> bool {
    DOMAIN.with(|d| {
        d.borrow()
            .as_ref()
            .is_some_and(|domain| domain.asks.load(Ordering::SeqCst))
    })
}

/// Hands a held save to the shell of the calling thread's domain; back when there is none, so the
/// save is refused rather than left waiting for nobody.
pub(super) fn raise_credit_question(asked: CreditAsked) -> Result<(), CreditAsked> {
    DOMAIN.with(|d| match d.borrow().as_ref() {
        Some(domain) => {
            domain
                .credit
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(asked);
            Ok(())
        }
        None => Err(asked),
    })
}

/// The oldest save of the calling thread's domain that waits for the user. The shell calls it
/// every frame, which is how [`has_shell`] knows there is one.
pub(super) fn take_credit_question() -> Option<CreditAsked> {
    DOMAIN.with(|d| {
        let held = d.borrow();
        let domain = held.as_ref()?;
        domain.asks.store(true, Ordering::SeqCst);
        domain
            .credit
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    })
}

/// The current change count as the calling thread sees it: the shared count plus its domain's.
pub(crate) fn change_count() -> u64 {
    let own = DOMAIN.with(|d| {
        d.borrow()
            .as_ref()
            .map_or(0, |domain| domain.count.load(Ordering::SeqCst))
    });
    SHARED.load(Ordering::SeqCst).wrapping_add(own)
}

/// The answer to a books fetch.
#[derive(Debug)]
pub enum BooksReply {
    /// A copy of the books as the store holds them now, and where they stand.
    Loaded(Box<Books>, ledgerly_api::BooksHead),
    /// The books cannot be read in this build. The text says why. No figure is drawn from them.
    Unsupported(Unsupported),
    /// The books could not be read. The text says why.
    Failed(String),
}

/// Queues a read of the books on the worker and returns the ticket. Never blocks. The worker runs
/// jobs in order, so the copy includes every command sent before this call.
#[must_use]
pub fn fetch_books(worker: &ApiWorker) -> Ticket<BooksReply> {
    worker.run(|api| match api.books() {
        Ok(Outcome::Value(books)) => BooksReply::Loaded(Box::new(books), api.head()),
        Ok(Outcome::Unsupported(unsupported)) => BooksReply::Unsupported(unsupported),
        Err(e) => BooksReply::Failed(e.to_string()),
    })
}

/// The answer to a stored AI tier read: the tier, or the reason it could not be read.
pub type AiTierReply = Result<Option<ledgerly_api::AiTier>, String>;

/// Reads the stored AI tier on the worker (card W4).
pub fn fetch_ai_tier(worker: &ApiWorker) -> Ticket<AiTierReply> {
    worker.run(|api| api.ai_tier().map_err(|e| e.to_string()))
}

/// Reads the lock date in force for the open company on the worker, so the top bar's lock chip
/// and the invoice's period-lock note follow the company file.
pub fn fetch_lock_date(worker: &ApiWorker) -> Ticket<Option<ledgerly_core::Date>> {
    worker.run(|api| api.lock_date())
}

/// Checks a books ticket without blocking. `None` while the worker is still reading.
pub fn settle_books(ticket: &mut Ticket<BooksReply>) -> Option<BooksReply> {
    match ticket.poll() {
        Poll::Pending | Poll::Taken => None,
        Poll::Ready(reply) => Some(reply),
        Poll::Lost => Some(BooksReply::Failed(
            "the engine stopped before it sent the books; open the company again".to_owned(),
        )),
    }
}

/// Queues `cmd` on the worker and returns the ticket for its answer. Never blocks.
///
/// A saved change also tells the shell to fetch the books again (see [`note_changed`]).
#[must_use]
pub fn send(worker: &ApiWorker, cmd: Command) -> Ticket<CommandReply> {
    worker.run(move |api| match api.execute(cmd) {
        Ok(Outcome::Value(result)) => {
            if result.receipt.is_some() {
                note_changed();
            }
            CommandReply::Booked(Box::new(result))
        }
        Ok(Outcome::Unsupported(unsupported)) => CommandReply::Unsupported(unsupported),
        Err(e) => CommandReply::Failed(e.to_string()),
    })
}

/// [`send`] for the alteration of a master a form opened as `opened`: when another user altered or
/// deleted it since, nothing is saved and the reply says so ([`Api::execute_alteration`]).
#[must_use]
pub fn send_master_alteration(
    worker: &ApiWorker,
    opened: ledgerly_model::MasterSnapshot,
    cmd: Command,
) -> Ticket<CommandReply> {
    let tr = crate::i18n::current();
    worker.run(move |api| match api.execute_alteration(&opened, &cmd) {
        Ok(Outcome::Value(result)) => {
            if result.receipt.is_some() {
                note_changed();
            }
            CommandReply::Booked(Box::new(result))
        }
        Ok(Outcome::Unsupported(unsupported)) => CommandReply::Unsupported(unsupported),
        Err(e) => CommandReply::Failed(changed_or(&tr, &e)),
    })
}

/// [`send`] for a party ledger with what its form changes of its credit limit and MSME details, in
/// one commit ([`Api::save_party_ledger`]). `opened` is the ledger altered and those facts, as the
/// form showed them.
#[must_use]
pub fn send_party_ledger(
    worker: &ApiWorker,
    opened: Option<(ledgerly_model::MasterSnapshot, ledgerly_api::PartyTerms)>,
    cmd: Command,
    terms: ledgerly_api::PartyTerms,
) -> Ticket<CommandReply> {
    let tr = crate::i18n::current();
    worker.run(
        move |api| match api.save_party_ledger(opened.as_ref(), &cmd, &terms) {
            Ok(Outcome::Value(result)) => {
                if result.receipt.is_some() {
                    note_changed();
                }
                CommandReply::Booked(Box::new(result))
            }
            Ok(Outcome::Unsupported(unsupported)) => CommandReply::Unsupported(unsupported),
            Err(e) => CommandReply::Failed(changed_or(&tr, &e)),
        },
    )
}

/// `error` in the words of `tr` when another user's change is the reason; the lists are then read
/// again.
pub(crate) fn changed_or(tr: &crate::i18n::Tr, error: &ledgerly_api::ApiError) -> String {
    if let ledgerly_api::ApiError::BooksChanged(change) = error {
        note_changed();
        super::stand::words(tr, change)
    } else {
        error.to_string()
    }
}

/// Saves with `save` what a screen showed as `opened` and `now` reads from the books, only while
/// they still hold that ([`Api::save_if_unchanged`]); otherwise the reason, which calls it by the
/// text under `name`.
///
/// # Errors
/// The words to show.
pub(crate) fn save_opened<T: PartialEq, R>(
    api: &mut Api,
    name: &str,
    opened: &T,
    now: impl FnOnce(&Api) -> Result<T, ledgerly_api::ApiError>,
    save: impl FnOnce(&mut Api) -> Result<R, ledgerly_api::ApiError>,
) -> Result<R, String> {
    save_opened_as(api, &crate::i18n::t(name), opened, now, save)
}

/// [`save_opened`] of what is itself called `name`.
///
/// # Errors
/// The words to show.
pub(crate) fn save_opened_as<T: PartialEq, R>(
    api: &mut Api,
    name: &str,
    opened: &T,
    now: impl FnOnce(&Api) -> Result<T, ledgerly_api::ApiError>,
    save: impl FnOnce(&mut Api) -> Result<R, ledgerly_api::ApiError>,
) -> Result<R, String> {
    api.save_if_unchanged(name, opened, now, save)
        .map_err(|e| changed_or(&crate::i18n::current(), &e))
}

/// Why `voucher` cannot be saved from a screen yet: the company has several GSTINs, the voucher
/// carries GST and it does not say which one it belongs to (round s110). `None` when nothing is
/// missing; a voucher type that cannot be read is left to the engine's own checks.
pub(crate) fn gstin_missing(api: &Api, voucher: &ledgerly_model::Voucher) -> Option<Unsupported> {
    match api.asks_registration(voucher) {
        Ok(Outcome::Value(true)) => Some(Unsupported {
            what: crate::i18n::t("gstin_choice.what"),
            reason: crate::i18n::t("gstin_choice.missing"),
        }),
        Ok(Outcome::Value(false) | Outcome::Unsupported(_)) | Err(_) => None,
    }
}

/// Queues a new voucher on the worker: its TDS and TCS are worked out by the engine
/// ([`ledgerly_api::Api::apply_tax_at_source`]), then `before` runs one command after another, then
/// the voucher is posted. When the engine cannot work out the tax nothing is run and the reply
/// says why; the tax is worked out first so that a refusal leaves nothing written. The run stops at
/// the first command that is not booked, and that command's answer is the ticket's; the commands
/// before it stay saved (each is its own change). Never blocks.
///
/// An item invoice passes the new batches its lines name as `before`.
#[must_use]
pub fn send_voucher(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
) -> Ticket<CommandReply> {
    send_shown_voucher(worker, before, voucher, None)
}

/// [`send_voucher`] from a screen that shows `shown` as the new voucher's number: when another
/// computer took that number first, nothing is saved and the reply names the new number.
#[must_use]
pub fn send_shown_voucher(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
    shown: Option<String>,
) -> Ticket<CommandReply> {
    send_voucher_from(worker, before, voucher, shown, &Stand::default())
}

/// [`send_shown_voucher`] from a screen whose voucher was worked out on the books of `stand`: what
/// was saved elsewhere since is read first, and when it touches the voucher nothing is saved and
/// the reply says what changed (round s110).
#[must_use]
pub fn send_voucher_from(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
    shown: Option<String>,
    stand: &Stand,
) -> Ticket<CommandReply> {
    send_voucher_of(worker, before, voucher, shown, (stand, None))
}

/// [`send_voucher_from`] for a purchase finished from the assistant's `draft` of a bill (round
/// s112): the save records that the draft became it. `another_bill` when the person was told of a
/// purchase with the same supplier and invoice number and saves all the same.
#[must_use]
pub fn send_bill_voucher(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
    shown: Option<String>,
    (stand, draft, another_bill): (&Stand, ledgerly_core::EventSeq, bool),
) -> Ticket<CommandReply> {
    let draft = Some((draft, another_bill));
    send_voucher_of(worker, before, voucher, shown, (stand, draft))
}

fn send_voucher_of(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
    shown: Option<String>,
    (stand, draft): (&Stand, Option<(ledgerly_core::EventSeq, bool)>),
) -> Ticket<CommandReply> {
    // A number the user typed is theirs, not the next one.
    let shown = shown.filter(|_| voucher.number.is_none());
    let saving = Saving::new(stand);
    let mut before = VecDeque::from(before);
    run_asking(worker, move |api| {
        let of = (shown.as_deref(), draft);
        voucher_job(api, &mut before, voucher.clone(), of, &saving).unwrap_or_else(|reply| reply)
    })
}

/// The job [`send_voucher_from`] runs on the worker, and runs again after the user's answer about a
/// party's credit or the stock ([`run_asking`]). `Err` is the reply of a save that stopped.
fn voucher_job(
    api: &mut Api,
    before: &mut VecDeque<Command>,
    voucher: ledgerly_model::Voucher,
    (shown, draft): (Option<&str>, Option<(ledgerly_core::EventSeq, bool)>),
    saving: &Saving,
) -> Result<CommandReply, CommandReply> {
    saving.look_again(api, &voucher)?;
    if let Some(missing) = gstin_missing(api, &voucher) {
        return Err(CommandReply::Unsupported(missing));
    }
    let worked = api.apply_tax_at_source(voucher);
    let voucher = answer(api, worked, saving)?;
    run_before(api, before, &voucher, saving)?;
    let posted = match draft {
        Some((draft, another)) => api.post_from_draft(draft, voucher, shown, another),
        None => api.execute_shown(Command::PostVoucher(voucher), shown),
    };
    let result = answer(api, posted, saving)?;
    if result.receipt.is_some() {
        note_changed();
    }
    if let Some(voucher) = &result.posted {
        note_saved(api, voucher.id);
    }
    saving.saved(api);
    Ok(CommandReply::Booked(Box::new(result)))
}

/// The value of `outcome`, or the reply that stops the save.
fn answer<T>(
    api: &Api,
    outcome: Result<Outcome<T>, ledgerly_api::ApiError>,
    saving: &Saving,
) -> Result<T, CommandReply> {
    match outcome {
        Ok(Outcome::Value(value)) => Ok(value),
        Ok(Outcome::Unsupported(unsupported)) => Err(CommandReply::Unsupported(unsupported)),
        Err(e) => Err(saving.refused(api, &e)),
    }
}

/// Runs the commands a voucher needs first (its new batches). What another program saved while they
/// ran is looked at too: `voucher` was worked out before them.
fn run_before(
    api: &mut Api,
    before: &mut VecDeque<Command>,
    voucher: &ledgerly_model::Voucher,
    saving: &Saving,
) -> Result<(), CommandReply> {
    if before.is_empty() {
        return Ok(());
    }
    let since = api.head();
    // Each command leaves the queue as it is sent, so the job can run again.
    while let Some(cmd) = before.pop_front() {
        let done = api.execute(cmd);
        if answer(api, done, saving)?.receipt.is_some() {
            note_changed();
        }
    }
    saving.look_since(api, since, voucher)
}

/// Sends the alteration of a saved voucher (round s32): `AlterVoucher` for `voucher`, whose id is
/// the stored voucher's. Its TDS and TCS are worked out again first, as a new voucher's are, with
/// its own saved amount left out of the year's earlier sums
/// ([`ledgerly_api::Api::apply_tax_at_source_altered`], round s33); a voucher with neither goes
/// unchanged.
pub fn send_alteration(
    worker: &ApiWorker,
    voucher: ledgerly_model::Voucher,
) -> Ticket<CommandReply> {
    send_alteration_with(worker, Vec::new(), voucher)
}

/// [`send_alteration`] after the commands in `before` (the new batches an altered invoice's lines
/// name, round s33), each run first, in order, as [`send_voucher`] runs them.
pub fn send_alteration_with(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
) -> Ticket<CommandReply> {
    send_alteration_from(worker, before, voucher, &Stand::default())
}

/// [`send_alteration_with`] from a screen whose voucher was opened on the books of `stand`, held as
/// [`send_voucher_from`] holds a new one (round s110).
pub fn send_alteration_from(
    worker: &ApiWorker,
    before: Vec<Command>,
    voucher: ledgerly_model::Voucher,
    stand: &Stand,
) -> Ticket<CommandReply> {
    let saving = Saving::new(stand);
    let mut before = VecDeque::from(before);
    run_asking(worker, move |api| {
        alteration_job(api, &mut before, voucher.clone(), &saving)
    })
}

/// The job [`send_alteration_from`] runs on the worker: the commands in `before`, then the
/// alteration of `voucher` (its TDS or TCS worked out again first), noting what was saved.
pub fn alteration_job(
    api: &mut ledgerly_api::Api,
    before: &mut VecDeque<Command>,
    voucher: ledgerly_model::Voucher,
    saving: &Saving,
) -> CommandReply {
    alter(api, before, voucher, saving).unwrap_or_else(|reply| reply)
}

fn alter(
    api: &mut Api,
    before: &mut VecDeque<Command>,
    voucher: ledgerly_model::Voucher,
    saving: &Saving,
) -> Result<CommandReply, CommandReply> {
    let id = voucher.id;
    saving.look_again(api, &voucher)?;
    if let Some(missing) = gstin_missing(api, &voucher) {
        return Err(CommandReply::Unsupported(missing));
    }
    // The tax is worked out first, so that a refusal leaves nothing written.
    let worked = api.apply_tax_at_source_altered(voucher);
    let voucher = answer(api, worked, saving)?;
    run_before(api, before, &voucher, saving)?;
    let altered = api.execute(Command::AlterVoucher(voucher));
    let result = answer(api, altered, saving)?;
    // An unchanged voucher gives no event and no receipt: nothing was altered, so nothing is
    // noted.
    if result.receipt.is_some() {
        note_changed();
        let note = match api.saved_voucher(id) {
            Ok(Outcome::Value(saved)) => VoucherNote::Altered(Box::new(saved)),
            Ok(Outcome::Unsupported(_)) | Err(_) => VoucherNote::SavedUnread(id),
        };
        note_voucher(note);
    }
    saving.saved(api);
    Ok(CommandReply::Booked(Box::new(result)))
}

/// Checks a ticket without blocking. `None` while the command is still running.
///
/// A ticket whose worker stopped gives a [`CommandReply::Failed`], because nothing is known to be
/// saved and the user must check the books before saving again.
pub fn settle(ticket: &mut Ticket<CommandReply>) -> Option<CommandReply> {
    match ticket.poll() {
        Poll::Pending | Poll::Taken => None,
        Poll::Ready(reply) => Some(reply),
        Poll::Lost => Some(CommandReply::Failed(
            "the engine stopped before it answered; check the books before saving again".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "test code: rule B2 lets tests unwrap and panic"
    )]

    use super::*;

    /// Round s32: Ctrl+A on an untouched alteration sends the stored voucher, and the engine
    /// records nothing for it (`alter_voucher_with` gives no event for an unchanged voucher). The
    /// notice then says nothing was altered: no "Altered" note. A changed voucher is noted.
    /// Seen failing: the untouched save was noted as altered.
    #[test]
    fn an_untouched_alteration_is_not_noted_as_altered() {
        let dir = tempfile::tempdir().unwrap();
        let api = ledgerly_sample::create(
            &dir.path().join("s.ledgerly"),
            ledgerly_core::Clock::Fixed(time::OffsetDateTime::UNIX_EPOCH),
        )
        .unwrap();
        let Outcome::Value(books) = api.books().unwrap() else {
            panic!("books")
        };
        let stored = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some("JV/0032"))
            .unwrap()
            .clone();
        let worker = ApiWorker::spawn(api).unwrap();
        let wait = |mut ticket: Ticket<CommandReply>| loop {
            if let Some(reply) = settle(&mut ticket) {
                return reply;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let reply = wait(send_alteration(&worker, stored.clone()));
        assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
        assert_eq!(take_voucher_note(), None);
        let mut changed = stored;
        changed.narration = "Depreciation for the year, revised".to_owned().into();
        let reply = wait(send_alteration(&worker, changed));
        assert!(matches!(reply, CommandReply::Booked(_)), "{reply:?}");
        assert!(matches!(take_voucher_note(), Some(VoucherNote::Altered(_))));
    }
}
