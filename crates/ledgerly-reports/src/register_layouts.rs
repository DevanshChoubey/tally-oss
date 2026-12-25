//! The columnar view and the extract of a register (round s111).
//!
//! Source: <https://help.tallysolutions.com/how-to-work-with-sales-register-in-tallyprime/>, read
//! 2026-12-25. Columnar: "generate a columnar Sales Register to analyse sales based on party
//! details and ledger accounts. For example, you can display the party's address, GSTIN, PAN, port
//! code, and other details in separate columns"; Type of Column "All items (automatic columns):
//! Displays each ledger account in a separate column. All items (in one column): Displays all
//! ledger accounts in a single column. Group: Displays ledger accounts belonging to a selected
//! group in one column. Ledger: Displays a specific ledger account, in a separate column." Extract:
//! "a breakdown of the sales vouchers and ledgers used to record them for a selected period. It
//! also groups the details and displays the totals for each group"; Detailed shows "an expanded
//! report". The memorandum and reversing journal registers have both views too
//! (<https://help.tallysolutions.com/memorandum-voucher-register/>, read 2026-12-25).
//!
//! For the columns beside a picked group or ledger,
//! <https://help.tallysolutions.com/docs/te9rel65/Reports/Display_Registers_Ledgers/Display_Columnar_Sales_Register.htm>
//! (read 2026-12-25): "All other accounts can be put in one or more columns".
//!
//! Ours, because the pages are silent:
//! - a voucher's own party is the row's name and its amount is the Amount column, so the party's
//!   ledger gets no column of its own; a group or ledger picked by the user counts it;
//! - a cell is the net of the voucher's lines on the column's ledgers, with its side;
//! - automatic columns come in the order the ledgers first appear on the vouchers;
//! - the extract groups by the group each ledger is directly in, and gives debits and credits
//!   apart, never netted.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{DrCr, GroupId, LedgerId, Outcome, Paise, SignedAmount};
use ledgerly_model::{Books, Voucher};

use crate::layouts::{Columnar, ColumnarDetail, ColumnarPick, RestColumns};
use crate::ledger::{descendants, flow_cell};
use crate::registers::{Entry, amount_cell, header, particulars, status_cell, total_amount};
use crate::{Cell, Detail, DrillKey, Report, ReportError, ReportParams, ReportRow, RowKind};

/// The heading of the one column of every ledger.
const ALL_LEDGERS: &str = "All ledgers";
/// The heading of the one column of the ledgers in no picked column.
const OTHER_LEDGERS: &str = "Other ledgers";
/// What says that the party's ledger has no column.
const PARTY_NOTE: &str = "The party of each voucher is the name of its line and its amount is in \
     Amount; it has no column of its own.";
/// What an extract holds.
const EXTRACT_NOTE: &str = "Each ledger is under its own group. Debits and credits are the sums of \
     the vouchers' lines; cancelled vouchers have none.";

/// The ledgers one column adds up.
enum Holds {
    /// These, the party's own ledger included.
    These(BTreeSet<LedgerId>),
    /// One, except on a voucher whose party it is.
    One(LedgerId),
    /// Every ledger but these and the voucher's party.
    AllBut(BTreeSet<LedgerId>),
}

impl Holds {
    fn takes(&self, ledger: LedgerId, voucher: &Voucher) -> bool {
        match self {
            Holds::These(set) => set.contains(&ledger),
            Holds::One(one) => ledger == *one && voucher.party != Some(ledger),
            Holds::AllBut(set) => !set.contains(&ledger) && voucher.party != Some(ledger),
        }
    }
}

/// A column of ledgers and what it has added up to.
struct LedgerColumn {
    label: String,
    holds: Holds,
    total: Option<Paise>,
}

impl LedgerColumn {
    fn new(label: String, holds: Holds) -> Self {
        LedgerColumn {
            label,
            holds,
            total: None,
        }
    }

    /// The net of the voucher's lines on this column's ledgers, debit positive; `None` when it has
    /// no such line.
    fn net(&self, voucher: &Voucher) -> Result<Option<Paise>, ReportError> {
        let mut net = None;
        for line in &voucher.ledger_lines {
            if self.holds.takes(line.ledger, voucher) {
                let so_far = net.unwrap_or(Paise::ZERO);
                net = Some(so_far.checked_add(line.amount.to_signed()?)?);
            }
        }
        Ok(net)
    }
}

fn net_cell(net: Option<Paise>) -> Result<Cell, ReportError> {
    Ok(match net {
        Some(net) => Cell::Amount(SignedAmount::from_signed(net)?),
        None => Cell::Empty,
    })
}

fn ledger_name(books: &Books, id: LedgerId) -> Result<String, ReportError> {
    let ledger = books.masters.ledgers.get(&id);
    ledger
        .map(|l| l.name.clone())
        .ok_or_else(|| ReportError::NotFound {
            what: format!("ledger {}", id.0),
        })
}

fn group_name(books: &Books, id: GroupId) -> Result<String, ReportError> {
    let group = books.masters.groups.get(&id);
    group
        .map(|g| g.name.clone())
        .ok_or_else(|| ReportError::NotFound {
            what: format!("group {}", id.0),
        })
}

/// The ledger columns `spec` asks for over the vouchers listed.
fn ledger_columns(
    books: &Books,
    entries: &[Entry<'_>],
    spec: &Columnar,
) -> Result<Vec<LedgerColumn>, ReportError> {
    let mut columns = Vec::new();
    let mut picked: BTreeSet<LedgerId> = BTreeSet::new();
    for pick in &spec.picked {
        let (label, ledgers) = match pick {
            ColumnarPick::Group(group) => {
                let under = descendants(books, *group);
                let members = books.masters.ledgers.values();
                (
                    group_name(books, *group)?,
                    members
                        .filter(|l| l.group.is_some_and(|g| under.contains(&g)))
                        .map(|l| l.id)
                        .collect(),
                )
            }
            ColumnarPick::Ledger(ledger) => {
                (ledger_name(books, *ledger)?, BTreeSet::from([*ledger]))
            }
        };
        picked.extend(&ledgers);
        columns.push(LedgerColumn::new(label, Holds::These(ledgers)));
    }
    match spec.rest {
        RestColumns::Hidden => {}
        RestColumns::One => {
            let label = if spec.picked.is_empty() {
                ALL_LEDGERS
            } else {
                OTHER_LEDGERS
            };
            columns.push(LedgerColumn::new(label.to_owned(), Holds::AllBut(picked)));
        }
        RestColumns::Each => {
            for entry in entries {
                for line in &entry.voucher.ledger_lines {
                    if entry.voucher.party != Some(line.ledger) && picked.insert(line.ledger) {
                        let label = ledger_name(books, line.ledger)?;
                        columns.push(LedgerColumn::new(label, Holds::One(line.ledger)));
                    }
                }
            }
        }
    }
    Ok(columns)
}

/// `detail` of `voucher`; empty when it has none.
fn detail_cell(books: &Books, voucher: &Voucher, detail: ColumnarDetail) -> Cell {
    let party = || books.masters.party_of_document(voucher);
    let text = match detail {
        ColumnarDetail::Address => party().map(|p| {
            let mut lines = p.address.lines.clone();
            lines.extend(p.address.pincode.clone());
            lines.retain(|line| !line.trim().is_empty());
            lines.join(", ")
        }),
        ColumnarDetail::Gstin => {
            party().and_then(|p| p.gstin.as_ref().map(|g| g.as_str().to_owned()))
        }
        ColumnarDetail::Pan => party().and_then(|p| p.pan.as_ref().map(|n| n.as_str().to_owned())),
        ColumnarDetail::OrderNumbers => {
            let mut numbers: Vec<&str> = Vec::new();
            for line in &voucher.inventory_lines {
                if let Some(number) = line.refs.order.as_deref()
                    && !numbers.contains(&number)
                {
                    numbers.push(number);
                }
            }
            Some(numbers.join(", "))
        }
        ColumnarDetail::Reference => voucher.reference.as_deref().map(str::to_owned),
        ColumnarDetail::Narration => Some(voucher.narration.to_string()),
    };
    match text {
        Some(text) if !text.trim().is_empty() => Cell::Text(text),
        Some(_) | None => Cell::Empty,
    }
}

/// The register with the ledgers of its vouchers in columns, as `spec` says.
///
/// # Errors
/// [`ReportError::NotFound`] when a picked group or ledger, or a ledger of a voucher, does not
/// exist; [`ReportError::Money`] on overflow.
pub(crate) fn columnar(
    books: &Books,
    params: &ReportParams,
    title: String,
    entries: &[Entry<'_>],
    spec: &Columnar,
) -> Result<Outcome<Report>, ReportError> {
    let mut ledgers = ledger_columns(books, entries, spec)?;
    let mut columns = vec![
        header("Date"),
        header("Voucher type"),
        header("Voucher no."),
    ];
    columns.extend(spec.details.iter().map(|d| header(d.heading())));
    columns.push(header("Amount"));
    columns.extend(ledgers.iter().map(|c| header(&c.label)));
    columns.push(header("Status"));
    let mut rows = Vec::with_capacity(entries.len());
    for entry in entries {
        let voucher = entry.voucher;
        let mut cells = vec![
            Cell::Date(voucher.date),
            Cell::Text(entry.type_name.to_owned()),
            voucher
                .number
                .as_ref()
                .map_or(Cell::Empty, |n| Cell::Text(n.to_string())),
        ];
        let details = spec.details.iter();
        cells.extend(details.map(|d| detail_cell(books, voucher, *d)));
        cells.push(amount_cell(&entry.amount));
        for column in &mut ledgers {
            let net = column.net(voucher)?;
            if let Some(net) = net {
                let so_far = column.total.unwrap_or(Paise::ZERO);
                column.total = Some(so_far.checked_add(net)?);
            }
            cells.push(net_cell(net)?);
        }
        cells.push(status_cell(voucher.status));
        rows.push(ReportRow {
            key: Some(DrillKey::Voucher(voucher.id)),
            label: particulars(books, voucher)?,
            depth: 0,
            kind: RowKind::Voucher,
            cells,
        });
    }
    let mut totals = vec![Cell::Empty; 3_usize.saturating_add(spec.details.len())];
    totals.push(amount_cell(&total_amount(entries)?));
    for column in &ledgers {
        totals.push(net_cell(column.total)?);
    }
    totals.push(Cell::Empty);
    let notes = match spec.rest {
        RestColumns::Each | RestColumns::One => vec![PARTY_NOTE.to_owned()],
        RestColumns::Hidden => Vec::new(),
    };
    Ok(Outcome::Value(Report {
        title,
        params: params.clone(),
        columns,
        rows,
        totals,
        notes,
    }))
}

/// Debits and credits, each summed on its own.
#[derive(Clone, Copy, Default)]
struct Sides {
    debit: Paise,
    credit: Paise,
}

impl Sides {
    fn add(&mut self, other: Sides) -> Result<(), ReportError> {
        self.debit = self.debit.checked_add(other.debit)?;
        self.credit = self.credit.checked_add(other.credit)?;
        Ok(())
    }

    fn cells(self) -> Vec<Cell> {
        vec![
            flow_cell(self.debit, DrCr::Dr),
            flow_cell(self.credit, DrCr::Cr),
        ]
    }
}

/// Where a group comes in the extract: whether it is no group at all, then the group.
type GroupPlace = (bool, Option<GroupId>);

/// The extract of the register: the debits and credits of every ledger its vouchers used, by
/// group; the groups alone when `params.detail` is condensed.
///
/// # Errors
/// As [`columnar`].
pub(crate) fn extract(
    books: &Books,
    params: &ReportParams,
    title: &str,
    entries: &[Entry<'_>],
) -> Result<Report, ReportError> {
    let mut by_ledger: BTreeMap<LedgerId, Sides> = BTreeMap::new();
    for line in entries.iter().flat_map(|e| e.voucher.ledger_lines.iter()) {
        let amount = line.amount.amount;
        let one = match line.amount.side {
            DrCr::Dr => Sides {
                debit: amount,
                ..Sides::default()
            },
            DrCr::Cr => Sides {
                credit: amount,
                ..Sides::default()
            },
        };
        by_ledger.entry(line.ledger).or_default().add(one)?;
    }
    // Groups in the order of the chart of accounts, a ledger in none of them last.
    let mut groups: BTreeMap<GroupPlace, Vec<(String, LedgerId, Sides)>> = BTreeMap::new();
    for (id, sides) in by_ledger {
        let name = ledger_name(books, id)?;
        let group = books.masters.ledgers.get(&id).and_then(|l| l.group);
        let of = groups.entry((group.is_none(), group)).or_default();
        of.push((name, id, sides));
    }
    let mut rows = Vec::new();
    let mut total = Sides::default();
    for ((_, group), mut ledgers) in groups {
        ledgers.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        let mut sum = Sides::default();
        for (_, _, sides) in &ledgers {
            sum.add(*sides)?;
        }
        total.add(sum)?;
        rows.push(ReportRow {
            key: group.map(DrillKey::Group),
            label: match group {
                Some(id) => group_name(books, id)?,
                None => "Primary".to_owned(),
            },
            depth: 0,
            kind: RowKind::Group,
            cells: sum.cells(),
        });
        if params.detail == Detail::Detailed {
            rows.extend(ledgers.into_iter().map(|(name, id, sides)| ReportRow {
                key: Some(DrillKey::Ledger(id)),
                label: name,
                depth: 1,
                kind: RowKind::Ledger,
                cells: sides.cells(),
            }));
        }
    }
    Ok(Report {
        title: format!("{title} Extract"),
        params: params.clone(),
        columns: vec![header("Debit"), header("Credit")],
        rows,
        totals: total.cells(),
        notes: vec![EXTRACT_NOTE.to_owned()],
    })
}
