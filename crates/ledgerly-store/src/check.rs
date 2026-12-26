//! The check of a whole company file: what `verify` says and what a backup must pass.
//!
//! [`verify_store`] does four things and puts everything it finds in one [`VerifyReport`]:
//!
//! 1. SQLite's own `PRAGMA integrity_check`, which reads every page of the tables and indexes and
//!    finds pages, rows and index entries that do not fit together;
//! 2. [`crate::verify::verify_chain`]: every event read, decoded and hashed again, the chain and
//!    the checkpoints;
//! 3. the company record against the log or its seal (the `company_seal` module);
//! 4. the tables of masters, vouchers and postings against a replay of the log, on a file that
//!    keeps them. SQLite has no checksums, so the first step does not see an altered amount in a
//!    row that is otherwise whole; this one does. It is left out when the log did not pass, since
//!    there is then nothing to compare with.
//!
//! # What is not checked
//!
//! The password hashes, the time of creation and the switches in `meta`, and the unused
//! `stock_moves` table. A company record never changed since a build from before the seal created
//! the file, until the next entry seals it. And everything [`crate::verify`] lists under its
//! limits: this is a check for damage and for clumsy changes, not proof against a person who can
//! rewrite the whole file.
//!
//! # Cost
//!
//! The time grows in proportion to the file. Every page is read, and the log is read and decoded
//! twice, the second time on several threads: about one opening of the company more than checking
//! the chain alone. The memory is that of the masters and vouchers of an open company; the stored
//! rows are compared one at a time.

use std::collections::BTreeMap;

use ledgerly_core::{EventSeq, VoucherId};
use ledgerly_model::shared_rows::SharedMap;
use ledgerly_model::{MasterSnapshot, Masters, Voucher};
use rusqlite::{Connection, ErrorCode};

use crate::backup::{MasterKey, master_key, side_text};
use crate::commit::COMPANY_RECORD_KEY;
use crate::verify::{ChainProblem, Scan, VerifyReport};
use crate::{Event, SqliteStore, StoreError};

/// The most differences named, and the most lines asked of SQLite's check.
const NAMED: usize = 5;

/// Checks the whole file of `store`, as the module documentation says. Nothing is changed.
///
/// Damage is not an error: it comes back in the report. When a part of the file cannot be read,
/// the report counts the events before it.
///
/// # Errors
/// [`StoreError::Sqlite`] when the disk fails or the file is locked, so that nothing can be said.
pub fn verify_store(store: &SqliteStore) -> Result<VerifyReport, StoreError> {
    // One transaction, so that a change another program saves meanwhile is seen by every step or
    // by none.
    let _one_moment = store.conn.unchecked_transaction()?;
    let (report, _) = examine(store, &mut |_| ())?;
    Ok(report)
}

/// The last change of the company record in the log: its event and the record, as JSON.
pub(crate) type CompanyChange = Option<(EventSeq, String)>;

/// [`verify_store`] inside the caller's transaction, showing `see` every event that can be read.
/// Gives the last change of the company record too.
pub(crate) fn examine(
    store: &SqliteStore,
    see: &mut dyn FnMut(&Event),
) -> Result<(VerifyReport, CompanyChange), StoreError> {
    let mut scan = Scan::default();
    let mut found = Vec::new();
    if let Some(detail) = damage_or(integrity(&store.conn), &mut found)?.flatten() {
        found.push(ChainProblem::FileDamaged { detail });
    }
    let mut last_change: CompanyChange = None;
    let read = scan.read(store, &mut |seq, event| {
        see(event);
        if let Event::SettingChanged { key, after, .. } = event
            && key == COMPANY_RECORD_KEY
        {
            last_change = Some((seq, after.clone()));
        }
    });
    damage_or(read, &mut found)?;
    let company = crate::company_seal::problem(store, last_change.as_ref());
    let company = damage_or(company, &mut found)?.flatten();
    found.extend(company);
    if scan.problems.is_empty() && found.is_empty() {
        let tables = tables_problem(store);
        let tables = damage_or(tables, &mut found)?.flatten();
        found.extend(tables);
    }
    scan.problems.append(&mut found);
    let report = scan.report();
    tracing::debug!(
        events = report.events_checked,
        problems = report.problems.len(),
        "company file checked"
    );
    Ok((report, last_change))
}

/// [`verify_store`] for a copy that is kept only when it passes.
///
/// # Errors
/// [`StoreError::ChainBroken`] or [`StoreError::Damaged`] when it does not; those of
/// [`verify_store`].
pub(crate) fn check_copy(store: &SqliteStore) -> Result<(), StoreError> {
    match verify_store(store)?.refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// The value, or `None` with the damage the error speaks of added to `found`. An error that says
/// nothing about the content of the file stays an error.
fn damage_or<T>(
    result: Result<T, StoreError>,
    found: &mut Vec<ChainProblem>,
) -> Result<Option<T>, StoreError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if is_damage(&e) => {
            found.push(ChainProblem::FileDamaged {
                detail: e.to_string(),
            });
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Whether an error met while reading rows means that what is stored is wrong.
fn is_damage(error: &StoreError) -> bool {
    if matches!(error, StoreError::Encoding(_)) {
        return true;
    }
    let StoreError::Sqlite(error) = error else {
        return false;
    };
    match error.sqlite_error_code() {
        Some(code) => matches!(code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase),
        // Not from SQLite: a column does not hold the type or the text it must.
        None => true,
    }
}

/// What SQLite's integrity check finds, in one line.
fn integrity(conn: &Connection) -> Result<Option<String>, StoreError> {
    let mut stmt = conn.prepare(&format!("PRAGMA integrity_check({NAMED})"))?;
    let lines = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok((lines != ["ok"]).then(|| lines.join("; ")))
}

/// The first differences found, and how many more there are.
#[derive(Default)]
struct Differences {
    named: Vec<String>,
    more: usize,
}

impl Differences {
    fn add(&mut self, what: impl FnOnce() -> String) {
        if self.named.len() < NAMED {
            self.named.push(what());
        } else {
            self.more = self.more.saturating_add(1);
        }
    }

    fn problem(self) -> Option<ChainProblem> {
        if self.named.is_empty() {
            return None;
        }
        let mut named = self.named;
        if self.more > 0 {
            named.push(format!("and {} more", self.more));
        }
        Some(ChainProblem::TablesDiffer {
            detail: named.join("; "),
        })
    }
}

/// Compares the tables beside the log with a replay of it, when the file keeps them.
fn tables_problem(store: &SqliteStore) -> Result<Option<ChainProblem>, StoreError> {
    if !crate::commit::projections_enabled(&store.conn)? {
        return Ok(None);
    }
    let replayed = match crate::load::replay(store, |_| ()) {
        Ok(replayed) => replayed,
        Err(StoreError::Encoding(detail)) => {
            return Ok(Some(ChainProblem::TablesDiffer { detail }));
        }
        Err(e) => return Err(e),
    };
    let mut differences = Differences::default();
    compare_masters(&store.conn, &replayed.masters, &mut differences)?;
    compare_vouchers(&store.conn, &replayed.vouchers, &mut differences)?;
    compare_postings(&store.conn, &replayed.vouchers, &mut differences)?;
    Ok(differences.problem())
}

fn compare_masters(
    conn: &Connection,
    masters: &Masters,
    differences: &mut Differences,
) -> Result<(), StoreError> {
    let mut left: BTreeMap<MasterKey, MasterSnapshot> = crate::backup::rebuilt_masters(masters);
    let mut stmt = conn.prepare("SELECT kind, id, snapshot FROM masters ORDER BY kind, id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (kind, id): (String, i64) = (row.get(0)?, row.get(1)?);
        let blob: Vec<u8> = row.get(2)?;
        let stored = ciborium::from_reader::<MasterSnapshot, _>(blob.as_slice()).ok();
        let same = stored.is_some_and(|stored| {
            let key = master_key(&stored);
            u64::try_from(id) == Ok(key.1) && left.remove(&key).is_some_and(|want| want == stored)
        });
        if !same {
            differences.add(|| format!("{kind} {id} differs"));
        }
    }
    // One that differs under its own key was taken out above; one stored under another key was not.
    for (kind, id) in left.keys() {
        differences.add(|| format!("{kind} {id} is not stored as the log has it"));
    }
    Ok(())
}

fn compare_vouchers(
    conn: &Connection,
    vouchers: &SharedMap<VoucherId, Voucher>,
    differences: &mut Differences,
) -> Result<(), StoreError> {
    let mut stmt = conn.prepare("SELECT id, date, snapshot FROM vouchers ORDER BY id")?;
    let mut rows = stmt.query([])?;
    let mut in_log = 0_usize;
    while let Some(row) = rows.next()? {
        let (id, date): (i64, String) = (row.get(0)?, row.get(1)?);
        let blob: Vec<u8> = row.get(2)?;
        let want = u64::try_from(id)
            .ok()
            .and_then(|id| vouchers.get(&VoucherId(id)));
        let Some(want) = want else {
            differences.add(|| format!("voucher {id} is not in the log"));
            continue;
        };
        in_log = in_log.saturating_add(1);
        let same = date == want.date.to_string()
            && ciborium::from_reader::<Voucher, _>(blob.as_slice()).is_ok_and(|v| v == *want);
        if !same {
            differences.add(|| format!("voucher {id} differs"));
        }
    }
    // The id is the table's key, so no voucher was counted twice.
    let missing = vouchers.len().saturating_sub(in_log);
    if missing > 0 {
        differences.add(|| format!("{missing} vouchers of the log are missing"));
    }
    Ok(())
}

fn compare_postings(
    conn: &Connection,
    vouchers: &SharedMap<VoucherId, Voucher>,
    differences: &mut Differences,
) -> Result<(), StoreError> {
    let mut stmt = conn.prepare(
        "SELECT voucher_id, date, ledger_id, paise, side FROM postings \
         ORDER BY voucher_id, line_no",
    )?;
    let mut rows = stmt.query([])?;
    let mut next = || -> Result<Option<(i64, StoredPosting)>, StoreError> {
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let posting = (row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?);
        Ok(Some((row.get(0)?, posting)))
    };
    let mut row = next()?;
    let mut wanted = Vec::new();
    for (id, voucher) in vouchers {
        // Rows before this voucher belong to none the log has.
        while let Some((stray, _)) = &row
            && u64::try_from(*stray).map_or(true, |stray| stray < id.0)
        {
            differences.add(|| format!("a posting names voucher {stray}, which is not in the log"));
            row = next()?;
        }
        wanted.clear();
        crate::load::postings_of(voucher, &mut wanted).map_err(StoreError::Encoding)?;
        let mut wanted = wanted.iter();
        let mut same = true;
        while let Some((at, stored)) = &row
            && u64::try_from(*at) == Ok(id.0)
        {
            same &= wanted.next().is_some_and(|want| {
                let (date, ledger, paise, side) = stored;
                *date == want.date.to_string()
                    && u64::try_from(*ledger) == Ok(want.ledger.0)
                    && *paise == want.amount.amount.get()
                    && side == side_text(want.amount.side)
            });
            row = next()?;
        }
        if !same || wanted.next().is_some() {
            differences.add(|| format!("the postings of voucher {} differ", id.0));
        }
    }
    while let Some((stray, _)) = &row {
        differences.add(|| format!("a posting names voucher {stray}, which is not in the log"));
        row = next()?;
    }
    Ok(())
}

/// Date, ledger, paise and side of a stored posting.
type StoredPosting = (String, i64, i64, String);
