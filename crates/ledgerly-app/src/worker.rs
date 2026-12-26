//! The API worker: one background thread owns the [`Api`], so the UI thread never blocks on the
//! store or the engine (spec section 7, rule D1).
//!
//! A screen calls [`ApiWorker::run`] with a closure over `&mut Api` and keeps the returned
//! [`Ticket`]. Each frame it calls [`Ticket::poll`]; the result arrives once the worker has run the
//! job. Jobs run one at a time, in the order they were submitted, so a later read sees every
//! earlier change.

use std::fmt;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use ledgerly_api::Api;

use crate::shell::submit::ChangeDomain;

/// One unit of work for the worker thread.
type Job = Box<dyn FnOnce(&mut Api) + Send>;

/// Owns the background thread that runs every [`Api`] call.
pub struct ApiWorker {
    /// Sends jobs to the thread. Closed first on shutdown, which ends the thread's loop.
    jobs: Door,
    /// The thread, joined on drop.
    thread: Option<JoinHandle<()>>,
    /// This worker's number, unique in the process ([`ApiWorker::serial`]).
    serial: u64,
    /// Whether the company is open for reading only ([`Api::is_read_only`]).
    read_only: bool,
    /// What the company's last imports did ([`ApiWorker::kept`]).
    kept: crate::screens::kept_import::KeptImports,
    /// How many saves of a form are queued or running ([`ApiWorker::save`]).
    saves: Arc<AtomicUsize>,
}

/// One save of a form, counted until its answer is on its way.
struct Saving(Arc<AtomicUsize>);

impl Saving {
    fn begin(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Saving(Arc::clone(count))
    }
}

impl Drop for Saving {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Another thread's way to the company's thread (round s30: a connection of another computer). It
/// never keeps the company open: once the worker is dropped, [`Door::run`] answers `None`.
#[derive(Clone)]
pub struct Door(Arc<Mutex<Option<Sender<Job>>>>);

impl fmt::Debug for Door {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Door")
    }
}

impl Door {
    /// Queues `job`; `false` when the worker has stopped.
    fn send(&self, job: Job) -> bool {
        let jobs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        jobs.as_ref().is_some_and(|jobs| jobs.send(job).is_ok())
    }

    /// Runs `job` on the company's thread and waits for its answer; `None` when the company was
    /// closed. Never call it on the UI thread.
    pub fn run<R, F>(&self, job: F) -> Option<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Api) -> R + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<R>();
        let queued = self.send(Box::new(move |api| {
            // The other side waits for it, unless its thread ended.
            let _unwanted = tx.send(job(api));
        }));
        if queued { rx.recv().ok() } else { None }
    }
}

/// The number the next worker takes. Starts at 1, so 0 can stand for "no worker".
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

impl fmt::Debug for ApiWorker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiWorker")
            .field("serial", &self.serial)
            .finish_non_exhaustive()
    }
}

impl ApiWorker {
    /// Moves `api` onto a new background thread.
    ///
    /// The worker gets its own change count ([`ChangeDomain`]), which both its thread and the
    /// calling thread enter: call this on the UI thread that shows the company.
    ///
    /// # Errors
    /// The operating system error when the thread cannot be started.
    pub fn spawn(api: Api) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let read_only = api.is_read_only();
        // The company's own change count: the jobs on the worker's thread and the screens on
        // the calling (UI) thread note and read changes in it, and no other company's.
        let domain = ChangeDomain::new();
        let worker_domain = domain.clone();
        let thread = std::thread::Builder::new()
            .name("ledgerly-api".to_owned())
            .spawn(move || {
                worker_domain.enter();
                let mut api = api;
                while let Ok(job) = rx.recv() {
                    job(&mut api);
                }
            })?;
        domain.enter();
        Ok(Self {
            jobs: Door(Arc::new(Mutex::new(Some(tx)))),
            thread: Some(thread),
            serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
            read_only,
            kept: crate::screens::kept_import::KeptImports::default(),
            saves: Arc::default(),
        })
    }

    /// A way for other threads to run jobs on this company.
    #[must_use]
    pub fn door(&self) -> Door {
        self.jobs.clone()
    }

    /// What the last import of each kind did in this company, for its screen when it is opened
    /// again. Every company opened has its own worker, so no other company's is ever shown.
    #[must_use]
    pub fn kept(&self) -> &crate::screens::kept_import::KeptImports {
        &self.kept
    }

    /// Whether the company is open for reading only, because its file or folder cannot be written
    /// (round s111). Every change is then refused with the reason.
    #[must_use]
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// This worker's number: unique among the workers this process started, never 0. Every
    /// company opened gets a new worker, so the number tells two open companies apart even when
    /// their files carry the same company id (UX review F-01).
    #[must_use]
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Makes the worker wait: every job queued after this call stays queued until the returned
    /// [`Hold`] is dropped. The capture tool uses it to keep a screen in its "computing" state
    /// long enough to photograph; nothing in the app calls it.
    #[must_use]
    pub fn hold(&self) -> Hold {
        let (release, wait) = mpsc::channel::<()>();
        let blocked: Job = Box::new(move |_api: &mut Api| {
            // The sender is dropped when the hold ends, which ends the wait with an error; that
            // is the signal, there is no value to read.
            let _released = wait.recv();
        });
        // `false` means the thread has stopped; there is nothing left to hold.
        let _queued = self.jobs.send(blocked);
        Hold { _release: release }
    }

    /// Queues `job` and returns a ticket for its result. Never blocks.
    ///
    /// When the worker has stopped, the ticket reports [`Poll::Lost`].
    pub fn run<R, F>(&self, job: F) -> Ticket<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Api) -> R + Send + 'static,
    {
        self.queue(job, None)
    }

    /// [`ApiWorker::run`] for the save of a form: what is typed until its answer has been shown
    /// waits, and then goes to the form as the save left it (round s111,
    /// `shell/burst.rs`). So a save never replaces later typing, nor closes a form opened
    /// since. For a quick change to the books only: not for an import, a backup, or a save that
    /// may ask the user something.
    pub fn save<R, F>(&self, job: F) -> Ticket<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Api) -> R + Send + 'static,
    {
        self.queue(job, Some(Saving::begin(&self.saves)))
    }

    /// Whether a save of a form is queued or running.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.saves.load(Ordering::Acquire) > 0
    }

    fn queue<R, F>(&self, job: F, saving: Option<Saving>) -> Ticket<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Api) -> R + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<R>();
        // The language is kept per thread, and a job's answer can hold words for the screen (why a
        // save was refused): they are in the language on show when it was asked (round s110).
        let tr = crate::i18n::current();
        let boxed: Job = Box::new(move |api: &mut Api| {
            crate::i18n::set_current(&tr);
            if api.is_read_only() {
                api.say_read_only(&tr.t("readonly.refused"));
            }
            // The screen may have dropped its ticket; then the result is not wanted.
            let _unwanted = tx.send(job(api));
            // Only now, so that whoever sees no save running finds the answer.
            drop(saving);
        });
        // `false` means the thread has stopped; the ticket then reports `Lost`.
        let _queued = self.jobs.send(boxed);
        Ticket { rx, done: false }
    }
}

impl Drop for ApiWorker {
    fn drop(&mut self) {
        // Closing the channel ends the loop after the queued jobs have run.
        *self.jobs.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(thread) = self.thread.take() {
            // A panicked worker has nothing left to clean up.
            let _joined = thread.join();
        }
    }
}

/// A hold on the worker (see [`ApiWorker::hold`]). Dropping it lets the queued jobs run.
#[derive(Debug)]
pub struct Hold {
    /// Dropped with the hold; the worker's wait ends when this side closes.
    _release: Sender<()>,
}

/// The pending result of one job.
#[derive(Debug)]
pub struct Ticket<R> {
    /// Receives the job's result.
    rx: Receiver<R>,
    /// The result was already taken.
    done: bool,
}

/// A ticket answered by hand through its sender, for a job whose reply waits for the user.
pub(crate) fn ticket_pair<R>() -> (Sender<R>, Ticket<R>) {
    let (tx, rx) = mpsc::channel::<R>();
    (tx, Ticket { rx, done: false })
}

/// What [`Ticket::poll`] found.
#[derive(Debug, PartialEq, Eq)]
pub enum Poll<R> {
    /// The job has not finished.
    Pending,
    /// The job's result. Returned once; later polls give [`Poll::Taken`].
    Ready(R),
    /// The result was already returned by an earlier poll.
    Taken,
    /// The worker stopped before the job ran, so no result will come. Show an error; never a
    /// figure.
    Lost,
}

impl<R> Ticket<R> {
    /// Checks for the result without blocking.
    pub fn poll(&mut self) -> Poll<R> {
        if self.done {
            return Poll::Taken;
        }
        match self.rx.try_recv() {
            Ok(result) => {
                self.done = true;
                Poll::Ready(result)
            }
            Err(TryRecvError::Empty) => Poll::Pending,
            Err(TryRecvError::Disconnected) => Poll::Lost,
        }
    }
}
