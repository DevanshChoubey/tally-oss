//! The differences a repair found, in words (round s111): each voucher by its type, number and date
//! and each master by its kind and name, with what the event log says and what the table says.

use std::collections::BTreeSet;

use ledgerly_core::{DrCr, LedgerId, Paise};
use ledgerly_model::{Books, MasterSnapshot, Voucher, VoucherStatus};
use ledgerly_store::differences::{Difference, Stored, StoredPosting};
use ledgerly_store::repair::Listed;
use serde::Serialize;
use serde_json::Value;

/// The most lines of a voucher written out; the rest are counted.
const LINES: usize = 6;

/// The most characters of one field of a master written out.
const FIELD: usize = 80;

const NOTHING: &str = "nothing";
const UNREADABLE: &str = "a row that cannot be read";

/// Every difference in words. `books` are the ones the log makes; they name the ledgers and types.
pub(crate) fn listed(books: &Books, differences: &[Difference]) -> Vec<Listed> {
    differences.iter().map(|d| one(books, d)).collect()
}

fn one(books: &Books, difference: &Difference) -> Listed {
    match difference {
        Difference::Master {
            kind,
            id,
            log,
            table,
        } => {
            let held = match table {
                Stored::Row(held) => Some(held.as_ref()),
                Stored::Nothing | Stored::Unreadable => None,
            };
            let name = log.as_deref().or(held).and_then(name_of);
            let (log, table) = sides(log.as_deref(), table, "the master");
            Listed {
                what: match name {
                    Some(name) => format!("{kind} '{name}'"),
                    None => format!("{kind} with id {id}"),
                },
                log,
                table,
            }
        }
        Difference::Voucher { id, log, table } => {
            let held = match table {
                Stored::Row(held) => Some(held.as_ref()),
                Stored::Nothing | Stored::Unreadable => None,
            };
            let what = match log.as_deref().or(held) {
                Some(v) => named(books, v),
                None => format!("voucher with id {id}"),
            };
            let mut said = held.map_or_else(
                || missing(table).to_owned(),
                |held| voucher_words(books, held),
            );
            if let (Some(log), Some(held)) = (log.as_deref(), held) {
                let fields = differing(log, held);
                if !fields.is_empty() {
                    said.push_str("; differs in ");
                    said.push_str(&fields.join(", "));
                }
            }
            Listed {
                what,
                log: log
                    .as_deref()
                    .map_or_else(|| NOTHING.to_owned(), |v| voucher_words(books, v)),
                table: said,
            }
        }
        Difference::Columns {
            voucher,
            date,
            status,
        } => Listed {
            what: format!("{}, its date and status for sorting", named(books, voucher)),
            log: format!("{}, {:?}", voucher.date, voucher.status),
            table: format!("{date}, {status}"),
        },
        Difference::Postings { voucher, table } => Listed {
            what: format!("{}, its postings", named(books, voucher)),
            log: voucher_words(books, voucher),
            table: postings_words(books, table),
        },
        Difference::StrayPostings { voucher, table } => Listed {
            what: format!("postings of a voucher with id {voucher}, which is not in the books"),
            log: NOTHING.to_owned(),
            table: postings_words(books, table),
        },
        Difference::Company { log, table } => {
            let log = log
                .as_deref()
                .and_then(|json| serde_json::from_str::<ledgerly_model::Company>(json).ok());
            let (log, table) = sides(log.as_ref(), table, "the record");
            Listed {
                what: "the company record".to_owned(),
                log,
                table,
            }
        }
    }
}

fn missing<T>(table: &Stored<T>) -> &'static str {
    match table {
        Stored::Nothing => NOTHING,
        Stored::Unreadable | Stored::Row(_) => UNREADABLE,
    }
}

/// A voucher as the lists name it, with its date.
fn named(books: &Books, v: &Voucher) -> String {
    let name = books.masters.voucher_name(v);
    if v.number.is_some() {
        format!("{name} of {}", v.date)
    } else {
        name
    }
}

/// `Regular, 2026-05-01: Rent Dr 100.00, Cash Cr 100.00`.
fn voucher_words(books: &Books, v: &Voucher) -> String {
    let status = match v.status {
        VoucherStatus::Regular => "Regular",
        VoucherStatus::Optional => "Optional",
        VoucherStatus::PostDated => "Post-dated",
        VoucherStatus::Cancelled => "Cancelled",
    };
    let lines = v
        .ledger_lines
        .iter()
        .map(|l| line(books, l.ledger, l.amount.side, l.amount.amount));
    format!("{status}, {}: {}", v.date, some_of(lines.collect()))
}

fn postings_words(books: &Books, rows: &[StoredPosting]) -> String {
    let lines = rows.iter().map(|row| {
        let ledger = u64::try_from(row.ledger).ok().map(LedgerId);
        let amount = Paise::new(row.paise).to_rupees();
        format!(
            "{} {} {amount:.2} on {}",
            ledger.map_or_else(
                || "an unknown ledger".to_owned(),
                |id| ledger_name(books, id)
            ),
            row.side,
            row.date
        )
    });
    some_of(lines.collect())
}

fn line(books: &Books, ledger: LedgerId, side: DrCr, amount: Paise) -> String {
    let side = match side {
        DrCr::Dr => "Dr",
        DrCr::Cr => "Cr",
    };
    format!(
        "{} {side} {:.2}",
        ledger_name(books, ledger),
        amount.to_rupees()
    )
}

fn ledger_name(books: &Books, id: LedgerId) -> String {
    books.masters.ledgers.get(&id).map_or_else(
        || format!("a ledger with id {}", id.0),
        |ledger| ledger.name.clone(),
    )
}

/// The first [`LINES`] of `lines`, and how many more there are.
fn some_of(lines: Vec<String>) -> String {
    if lines.is_empty() {
        return "no lines".to_owned();
    }
    let more = lines.len().saturating_sub(LINES);
    let mut text = lines.into_iter().take(LINES).collect::<Vec<_>>().join(", ");
    if more > 0 {
        text.push_str(&format!(" and {more} more"));
    }
    text
}

/// What the two sides say of a master or the company record: the fields that differ, or that one
/// side has nothing.
fn sides<T: Serialize>(log: Option<&T>, table: &Stored<Box<T>>, whole: &str) -> (String, String) {
    let Stored::Row(held) = table else {
        let log = log.map_or(NOTHING, |_| whole);
        return (log.to_owned(), missing(table).to_owned());
    };
    let Some(log) = log else {
        return (NOTHING.to_owned(), whole.to_owned());
    };
    let (Some(a), Some(b)) = (fields(log), fields(held.as_ref())) else {
        return (whole.to_owned(), "other details".to_owned());
    };
    let names = differing_names(&a, &b);
    let words = |of: &serde_json::Map<String, Value>| {
        let each = names.iter().map(|name| {
            let value = of.get(name).map_or_else(|| "nothing".to_owned(), short);
            format!("{name} {value}")
        });
        some_of(each.collect())
    };
    (words(&a), words(&b))
}

fn short(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() <= FIELD {
        return text;
    }
    let mut cut: String = text.chars().take(FIELD).collect();
    cut.push_str("...");
    cut
}

/// The stored fields of `value`. A master is written as its kind around its fields.
fn fields<T: Serialize>(value: &T) -> Option<serde_json::Map<String, Value>> {
    let Value::Object(mut map) = serde_json::to_value(value).ok()? else {
        return None;
    };
    if map.len() == 1
        && let Some(Value::Object(_)) = map.values().next()
        && let Some((_, Value::Object(inner))) = std::mem::take(&mut map).into_iter().next()
    {
        return Some(inner);
    }
    Some(map)
}

fn differing_names(
    a: &serde_json::Map<String, Value>,
    b: &serde_json::Map<String, Value>,
) -> Vec<String> {
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    names
        .into_iter()
        .filter(|name| a.get(*name) != b.get(*name))
        .cloned()
        .collect()
}

/// The names of the fields in which two vouchers differ, spelled as words.
fn differing(a: &Voucher, b: &Voucher) -> Vec<String> {
    match (fields(a), fields(b)) {
        (Some(a), Some(b)) => differing_names(&a, &b)
            .into_iter()
            .map(|name| name.replace('_', " "))
            .collect(),
        (None, _) | (_, None) => vec!["details that cannot be written out".to_owned()],
    }
}

fn name_of(master: &MasterSnapshot) -> Option<String> {
    let name = fields(master)?;
    ["name", "symbol"]
        .iter()
        .find_map(|key| name.get(*key).and_then(Value::as_str))
        .map(str::to_owned)
}
