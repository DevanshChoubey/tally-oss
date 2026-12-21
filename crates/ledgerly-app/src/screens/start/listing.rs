//! What the Start screen and the company switch list, read on a file job (rule D1: a slow or network
//! folder must not hold the window).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::i18n::lit;
use crate::recent::{self, GroupListing, RecentCompany};
use crate::shell::spawn_worded_job;

/// What a list is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Wanted {
    /// The group companies, under companies that are listed already.
    Groups,
    /// The companies opened lately and the group companies: the picker again.
    Picker,
    /// Every company of the data folder and the group companies, with the open one marked: the
    /// switch (F3).
    Switch(Option<PathBuf>),
}

/// The companies of a list.
pub(super) struct Companies {
    /// Top first.
    pub(super) entries: Vec<RecentCompany>,
    /// The row of the company open now.
    pub(super) open_now: Option<usize>,
    /// The row the keyboard starts on.
    pub(super) selected: usize,
}

/// What was read.
pub(super) struct Listed {
    /// The companies, unless only the groups were wanted.
    pub(super) companies: Option<Companies>,
    /// The group companies, A to Z.
    pub(super) groups: Vec<GroupListing>,
}

/// A list on its way.
#[derive(Default)]
pub(super) enum Listing {
    /// Nothing is awaited.
    #[default]
    Done,
    /// Asked for, and started when the screen is first drawn: the language on screen is known then.
    Due(Wanted),
    /// Being read.
    Reading(Receiver<Result<Listed, String>>),
}

impl Listing {
    /// Whether a list is still to come.
    pub(super) fn pending(&self) -> bool {
        match self {
            Listing::Done => false,
            Listing::Due(_) | Listing::Reading(_) => true,
        }
    }

    /// Starts a list that is due, and gives the answer once it is there: what was read, or the
    /// words to show.
    pub(super) fn poll(
        &mut self,
        dir: &Path,
        folder: Option<&Path>,
    ) -> Option<Result<Listed, String>> {
        if let Listing::Due(wanted) = self {
            let wanted = wanted.clone();
            let (dir, folder) = (dir.to_path_buf(), folder.map(Path::to_path_buf));
            match spawn_worded_job(move || Ok(read(wanted, &dir, folder.as_deref()))) {
                Ok(rx) => *self = Listing::Reading(rx),
                Err(why) => {
                    *self = Listing::Done;
                    return Some(Err(why));
                }
            }
        }
        let Listing::Reading(rx) = self else {
            return None;
        };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err(lit("The company files could not be listed; try again."))
            }
        };
        *self = Listing::Done;
        Some(answer)
    }
}

/// Reads the list. Runs on a file job.
fn read(wanted: Wanted, dir: &Path, folder: Option<&Path>) -> Listed {
    let companies = match wanted {
        Wanted::Groups => None,
        Wanted::Picker => {
            let mut entries = recent::load(dir).unwrap_or_default();
            recent::tell_apart(&mut entries);
            Some(Companies {
                entries,
                open_now: None,
                selected: 0,
            })
        }
        Wanted::Switch(open) => {
            let lately = recent::load(dir).unwrap_or_default();
            let mut entries = recent::switch_list(folder, lately);
            let (open_now, selected) = mark_open(&mut entries, open.as_deref());
            Some(Companies {
                entries,
                open_now,
                selected,
            })
        }
    };
    Listed {
        companies,
        groups: recent::group_list(folder),
    }
}

/// Marks the row of the company `open` in the switch. Gives that row, and the row the keyboard
/// starts on: the first that is not the open company.
pub(super) fn mark_open(
    entries: &mut [RecentCompany],
    open: Option<&Path>,
) -> (Option<usize>, usize) {
    let Some(open) = open else { return (None, 0) };
    // The same file can be named two ways (a link, `..`), so the paths are compared as the file
    // system resolves them.
    let same = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let open = same(open);
    let mut marked = None;
    let mut other = None;
    for (i, entry) in entries.iter_mut().enumerate() {
        if same(&entry.path) == open {
            entry.detail = format!("{} · {}", entry.detail, lit("open now"));
            // UX review F-27: the open company's last-opened column says so, with a check, instead
            // of a date or "Not opened yet".
            entry.last_opened = lit("Open now");
            marked = Some(i);
        } else if other.is_none() {
            other = Some(i);
        }
    }
    (marked, other.unwrap_or(0))
}
