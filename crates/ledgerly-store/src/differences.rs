//! Every difference between the event log and the tables kept beside it, with what each of the two
//! says (round s111). [`crate::repair`] shows them before it changes anything.
//!
//! # Which of the two is newer
//!
//! A stored row has no version, no time and no reference to the event it came from, so a row that
//! differs can be older than the log, changed from outside, or all that is left of an entry the log
//! lost. That it equals an earlier state in the log proves nothing either: an entry may have
//! changed it back. So every such row is taken as possibly newer ([`Difference::may_be_newer`]).
//!
//! One thing can be told. The program writes a voucher's row and its postings together, both from
//! the voucher. When the voucher's own record is the one the log makes and only its postings, or
//! the date and status kept beside it for sorting, differ, no entry of the program left them so.

use std::collections::BTreeMap;

use ledgerly_model::{MasterSnapshot, Posting, Voucher};
use rusqlite::Connection;

use crate::StoreError;
use crate::backup::{MasterKey, rebuilt_masters, side_text};
use crate::load::{Replay, postings_of};

/// What a table holds of something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored<T> {
    /// No row.
    Nothing,
    /// A row whose bytes are not one.
    Unreadable,
    /// This.
    Row(T),
}

/// A row of the postings table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPosting {
    /// The date, as text.
    pub date: String,
    /// The ledger's id.
    pub ledger: i64,
    /// The amount in paise.
    pub paise: i64,
    /// `Dr` or `Cr`.
    pub side: String,
}

/// One difference between the log and the tables. `log` is what the log makes, `None` for nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    /// A master.
    Master {
        /// The kind in the table.
        kind: String,
        /// The id in the table.
        id: i64,
        /// What the log makes.
        log: Option<Box<MasterSnapshot>>,
        /// What the table holds.
        table: Stored<Box<MasterSnapshot>>,
    },
    /// A voucher. Its postings differ with it and are not listed again.
    Voucher {
        /// The id in the table.
        id: i64,
        /// What the log makes.
        log: Option<Box<Voucher>>,
        /// What the table holds.
        table: Stored<Box<Voucher>>,
    },
    /// The date or status written beside a voucher whose record is right.
    Columns {
        /// The voucher.
        voucher: Box<Voucher>,
        /// The date in the table.
        date: String,
        /// The status in the table.
        status: String,
    },
    /// The postings of a voucher whose record is right.
    Postings {
        /// The voucher.
        voucher: Box<Voucher>,
        /// What the table holds.
        table: Vec<StoredPosting>,
    },
    /// Postings of a voucher that neither the log nor the table of vouchers has.
    StrayPostings {
        /// The voucher they name.
        voucher: i64,
        /// What the table holds.
        table: Vec<StoredPosting>,
    },
    /// The company record.
    Company {
        /// The record the log holds, as JSON.
        log: Option<String>,
        /// What the file holds.
        table: Stored<Box<ledgerly_model::Company>>,
    },
}

impl Difference {
    /// Whether the table may hold something newer than the log, as the module documentation says.
    #[must_use]
    pub fn may_be_newer(&self) -> bool {
        match self {
            Difference::Master { .. }
            | Difference::Voucher { .. }
            | Difference::StrayPostings { .. }
            | Difference::Company { .. } => true,
            Difference::Columns { .. } | Difference::Postings { .. } => false,
        }
    }
}

/// What the tables hold that the log never had, by kind and id. `known` says whether the log ever had
/// what a difference is about.
pub(crate) fn only_in_tables(
    differences: &[Difference],
    known: impl Fn(&Difference) -> bool,
) -> Vec<String> {
    differences
        .iter()
        .filter(|d| !known(d))
        .filter_map(|d| match d {
            Difference::Master { kind, id, .. } => Some(format!("{kind} {id}")),
            Difference::Voucher { id, .. } => Some(format!("voucher {id}")),
            Difference::StrayPostings { voucher, .. } => {
                Some(format!("postings of voucher {voucher}"))
            }
            Difference::Columns { .. }
            | Difference::Postings { .. }
            | Difference::Company { .. } => None,
        })
        .collect()
}

/// The differences of the masters, vouchers and postings, in that order.
pub(crate) fn of_tables(conn: &Connection, log: &Replay) -> Result<Vec<Difference>, StoreError> {
    let mut out = Vec::new();
    masters(conn, rebuilt_masters(&log.masters), &mut out)?;
    vouchers(conn, log, &mut out)?;
    Ok(out)
}

fn masters(
    conn: &Connection,
    log: BTreeMap<MasterKey, MasterSnapshot>,
    out: &mut Vec<Difference>,
) -> Result<(), StoreError> {
    let mut left = BTreeMap::new();
    for ((kind, id), snapshot) in log {
        left.insert((kind.to_owned(), sql_id(id)?), snapshot);
    }
    let mut stmt = conn.prepare("SELECT kind, id, snapshot FROM masters ORDER BY kind, id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let key: (String, i64) = (row.get(0)?, row.get(1)?);
        let blob: Vec<u8> = row.get(2)?;
        let log = left.remove(&key);
        let table = ciborium::from_reader::<MasterSnapshot, _>(blob.as_slice()).ok();
        if log.is_some() && log == table {
            continue;
        }
        out.push(Difference::Master {
            kind: key.0,
            id: key.1,
            log: log.map(Box::new),
            table: table.map_or(Stored::Unreadable, |t| Stored::Row(Box::new(t))),
        });
    }
    out.extend(
        left.into_iter()
            .map(|((kind, id), snapshot)| Difference::Master {
                kind,
                id,
                log: Some(Box::new(snapshot)),
                table: Stored::Nothing,
            }),
    );
    Ok(())
}

fn sql_id(id: u64) -> Result<i64, StoreError> {
    i64::try_from(id).map_err(|_| StoreError::Encoding(format!("id {id} does not fit a row")))
}

/// A row of the vouchers table: id, date, status and record.
type VoucherRow = (i64, String, String, Vec<u8>);

/// Walks the vouchers of the log and the two tables side by side, all in the order of the ids.
fn vouchers(conn: &Connection, log: &Replay, out: &mut Vec<Difference>) -> Result<(), StoreError> {
    let mut stmt = conn.prepare("SELECT id, date, status, snapshot FROM vouchers ORDER BY id")?;
    let mut rows = stmt.query([])?;
    let mut next = || -> Result<Option<VoucherRow>, StoreError> {
        Ok(match rows.next()? {
            Some(row) => Some((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            None => None,
        })
    };
    let mut stmt = conn.prepare(
        "SELECT voucher_id, date, ledger_id, paise, side FROM postings \
         ORDER BY voucher_id, line_no",
    )?;
    let mut rows = stmt.query([])?;
    let mut next_line = || -> Result<Option<(i64, StoredPosting)>, StoreError> {
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let line = StoredPosting {
            date: row.get(1)?,
            ledger: row.get(2)?,
            paise: row.get(3)?,
            side: row.get(4)?,
        };
        Ok(Some((row.get(0)?, line)))
    };
    let mut wanted = log.vouchers.iter().peekable();
    let mut row = next()?;
    let mut line = next_line()?;
    loop {
        let in_log = wanted.peek().map(|(id, _)| sql_id(id.0)).transpose()?;
        let ids = [
            in_log,
            row.as_ref().map(|r| r.0),
            line.as_ref().map(|l| l.0),
        ];
        let Some(id) = ids.into_iter().flatten().min() else {
            return Ok(());
        };
        let voucher = wanted
            .next_if(|_| in_log == Some(id))
            .map(|(_, voucher)| voucher);
        let stored = if row.as_ref().is_some_and(|r| r.0 == id) {
            std::mem::replace(&mut row, next()?)
        } else {
            None
        };
        let mut lines = Vec::new();
        while line.as_ref().is_some_and(|l| l.0 == id) {
            lines.extend(std::mem::replace(&mut line, next_line()?).map(|(_, line)| line));
        }
        out.extend(one_voucher(id, voucher, stored, lines)?);
    }
}

fn one_voucher(
    id: i64,
    log: Option<&Voucher>,
    stored: Option<VoucherRow>,
    lines: Vec<StoredPosting>,
) -> Result<Option<Difference>, StoreError> {
    let Some((_, date, status, blob)) = stored else {
        return Ok(Some(match log {
            Some(voucher) => Difference::Voucher {
                id,
                log: Some(Box::new(voucher.clone())),
                table: Stored::Nothing,
            },
            None => Difference::StrayPostings {
                voucher: id,
                table: lines,
            },
        }));
    };
    let table = ciborium::from_reader::<Voucher, _>(blob.as_slice()).ok();
    let Some(voucher) = log.filter(|v| table.as_ref() == Some(*v)) else {
        return Ok(Some(Difference::Voucher {
            id,
            log: log.cloned().map(Box::new),
            table: table.map_or(Stored::Unreadable, |t| Stored::Row(Box::new(t))),
        }));
    };
    if date != voucher.date.to_string() || status != format!("{:?}", voucher.status) {
        return Ok(Some(Difference::Columns {
            voucher: Box::new(voucher.clone()),
            date,
            status,
        }));
    }
    let mut wanted: Vec<Posting> = Vec::new();
    postings_of(voucher, &mut wanted).map_err(StoreError::Encoding)?;
    let same = wanted.len() == lines.len()
        && wanted.iter().zip(&lines).all(|(want, line)| {
            line.date == want.date.to_string()
                && u64::try_from(line.ledger) == Ok(want.ledger.0)
                && line.paise == want.amount.amount.get()
                && line.side == side_text(want.amount.side)
        });
    Ok((!same).then(|| Difference::Postings {
        voucher: Box::new(voucher.clone()),
        table: lines,
    }))
}
