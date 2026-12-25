//! Goods the company moves itself, which may be a supply between two of its registrations
//! (rounds s110 and s111).
//!
//! CGST Act s.25(4): each registration of one person is a distinct person; s.25(5): an
//! establishment in another State is one too, against the registered ones. Schedule I para 2 makes
//! a movement of goods between distinct persons, in the course of business, a supply even without
//! consideration (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25).
//! It is outward supply of the one and inward supply of the other, with a tax invoice.
//!
//! The books record such a movement as a stock journal between godowns, and a godown says which
//! GSTIN its stock is under ([`GodownPlace`]). [`check_stock_journal`] reads the two together:
//!
//! - every godown of one GSTIN: one person, so no supply;
//! - godowns of different GSTINs, or of a GSTIN and a State where the company has none: a supply.
//!   Its value is the open market value, or that of like goods, or the value on the invoice where
//!   the recipient has full credit (Rule 28,
//!   <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read 2026-12-25). A
//!   stock journal holds the cost of the goods and is no invoice, so no tax is worked out from it:
//!   it is refused when it is saved, and one saved earlier holds back its supplier's returns;
//! - a godown that says nothing, and one of a third party: not checked, and named. Goods sent to a
//!   job worker go without tax, but only when they are back, or supplied from there, within one
//!   year, or three for capital goods (s.143(1), (3) and (4)), which a stock journal does not show.
//!
//! A company with one GSTIN whose godowns say nothing is taken as one person throughout.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, GodownId, Gstin, Outcome, Period, StateCode, VoucherId};
use ledgerly_model::{
    BaseVoucherKind, Books, Godown, GodownPlace, JournalSide, Voucher, VoucherStatus,
};

use crate::error::GstError;

/// What a stock journal is for GST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalCheck {
    /// The goods stay with one registration, so nothing is supplied.
    NoSupply,
    /// The books do not tell, for this reason.
    NotChecked(String),
    /// The goods go from one distinct person to another: a supply that needs a tax invoice.
    Supply {
        /// The GSTINs the goods go out of. A State without a GSTIN is not among them.
        suppliers: BTreeSet<Gstin>,
        /// What the journal does and what to enter in its place.
        reason: String,
    },
}

/// The person a godown's stock belongs to on a date.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Person {
    Registered(Gstin),
    Unregistered(StateCode),
}

impl Person {
    fn text(&self) -> String {
        match self {
            Person::Registered(gstin) => format!("GSTIN {gstin}"),
            Person::Unregistered(state) => format!("{}, where it has no GSTIN", state.name()),
        }
    }
}

/// The stock journals of `period` that are more than a movement within one registration, in the
/// order of their ids, each with what it is; none for a company without GST. A cancelled or
/// optional one moves nothing.
///
/// # Errors
/// [`GstError::NotFound`] when a voucher type or godown is not in the masters.
pub fn stock_journals_to_name(
    books: &Books,
    period: Period,
) -> Result<Vec<(VoucherId, JournalCheck)>, GstError> {
    let mut out = Vec::new();
    if !books.company.features.gst || books.company.registrations.is_empty() {
        return Ok(out);
    }
    for v in books.vouchers.values().filter(|v| period.contains(v.date)) {
        match check_stock_journal(v, books)? {
            JournalCheck::NoSupply => {}
            check @ (JournalCheck::NotChecked(_) | JournalCheck::Supply { .. }) => {
                out.push((v.id, check));
            }
        }
    }
    Ok(out)
}

/// Why the return of `gstin` for `period` is held back: a stock journal in it takes goods out of
/// this GSTIN to another distinct person, and that supply, with its tax, is in no return. `None`
/// when there is none.
///
/// # Errors
/// As [`stock_journals_to_name`].
pub fn untaxed_transfers(
    books: &Books,
    gstin: &Gstin,
    period: Period,
) -> Result<Option<String>, GstError> {
    let mut said = Vec::new();
    for (id, check) in stock_journals_to_name(books, period)? {
        match check {
            JournalCheck::Supply { suppliers, reason } if suppliers.contains(gstin) => {
                let name = books.vouchers.get(&id).map_or_else(
                    String::new,
                    ledgerly_model::voucher_registration::voucher_name,
                );
                said.push(format!("{name}: {reason}"));
            }
            JournalCheck::Supply { .. } | JournalCheck::NoSupply | JournalCheck::NotChecked(_) => {}
        }
    }
    Ok((!said.is_empty()).then(|| said.join("; ")))
}

/// The books `gstin` makes its return `what` for `period` from
/// ([`crate::registration::registration_books`]), unless a stock journal holds the return back
/// ([`untaxed_transfers`]).
///
/// # Errors
/// As [`stock_journals_to_name`].
pub(crate) fn books_for_return<'a>(
    books: &'a Books,
    gstin: &Gstin,
    period: Period,
    what: &str,
) -> Result<Outcome<Cow<'a, Books>>, GstError> {
    match untaxed_transfers(books, gstin, period)? {
        Some(why) => Ok(Outcome::unsupported(what, why)),
        None => crate::registration::registration_books(books, gstin),
    }
}

/// What the stock journal `v` is for GST (see the module documentation). Any other voucher, and
/// one that moves nothing, is [`JournalCheck::NoSupply`].
///
/// # Errors
/// As [`stock_journals_to_name`].
pub fn check_stock_journal(v: &Voucher, books: &Books) -> Result<JournalCheck, GstError> {
    let live = match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Cancelled | VoucherStatus::Optional => false,
    };
    let company = &books.company;
    if !live || !company.features.gst || company.registrations.is_empty() {
        return Ok(JournalCheck::NoSupply);
    }
    let kind = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .ok_or_else(|| GstError::NotFound {
            what: format!("voucher type {}", v.type_id.0),
        })?;
    if kind.base != BaseVoucherKind::StockJournal {
        return Ok(JournalCheck::NoSupply);
    }
    let sides = Sides::of(v, books)?;
    let placed = |g: &Godown| match g.gst_place {
        Some(GodownPlace::Unregistered(_) | GodownPlace::ThirdParty) => true,
        Some(GodownPlace::Registration(_)) | None => false,
    };
    let one_person = company.registrations.len() == 1 && !sides.all().any(placed);
    if one_person || sides.is_one_godown() {
        return Ok(JournalCheck::NoSupply);
    }
    if sides.unplaced {
        return Ok(JournalCheck::NotChecked(
            "a line of it has no godown".to_owned(),
        ));
    }
    if sides.out.is_empty() || sides.into.is_empty() {
        return Ok(JournalCheck::NotChecked(
            "its goods go one way only, so it does not show where they came from or went to"
                .to_owned(),
        ));
    }
    let mut unknown = BTreeSet::new();
    let out = persons(&sides.out, books, v.date, &mut unknown);
    let into = persons(&sides.into, books, v.date, &mut unknown);
    if !unknown.is_empty() {
        let why: Vec<String> = unknown.into_iter().collect();
        return Ok(JournalCheck::NotChecked(why.join(", ")));
    }
    Ok(between(&out, &into))
}

/// The godowns on each side of a stock journal.
struct Sides<'a> {
    out: BTreeMap<GodownId, &'a Godown>,
    into: BTreeMap<GodownId, &'a Godown>,
    /// Whether a line names no godown.
    unplaced: bool,
}

impl<'a> Sides<'a> {
    fn of(v: &Voucher, books: &'a Books) -> Result<Self, GstError> {
        let mut sides = Sides {
            out: BTreeMap::new(),
            into: BTreeMap::new(),
            unplaced: false,
        };
        for line in &v.inventory_lines {
            sides.unplaced |= line.godowns.is_empty();
            for a in &line.godowns {
                let godown =
                    books
                        .masters
                        .godowns
                        .get(&a.godown)
                        .ok_or_else(|| GstError::NotFound {
                            what: format!("godown {}", a.godown.0),
                        })?;
                // A line stored without a side may be on either.
                if line.refs.side != Some(JournalSide::Destination) {
                    sides.out.insert(a.godown, godown);
                }
                if line.refs.side != Some(JournalSide::Source) {
                    sides.into.insert(a.godown, godown);
                }
            }
        }
        Ok(sides)
    }

    fn all(&self) -> impl Iterator<Item = &'a Godown> + '_ {
        self.out.values().chain(self.into.values()).copied()
    }

    /// Whether goods go out of one godown and come into the same one: made or counted in place.
    fn is_one_godown(&self) -> bool {
        !self.unplaced && self.out.len() == 1 && self.out.keys().eq(self.into.keys())
    }
}

/// The persons holding the stock of `godowns` on `date`, each with the names of its godowns. Why
/// that cannot be told for one goes into `unknown`.
fn persons<'a>(
    godowns: &BTreeMap<GodownId, &'a Godown>,
    books: &Books,
    date: Date,
    unknown: &mut BTreeSet<String>,
) -> BTreeMap<Person, Vec<&'a str>> {
    let mut out: BTreeMap<Person, Vec<&'a str>> = BTreeMap::new();
    for g in godowns.values() {
        match person(g, books, date) {
            Ok(p) => out.entry(p).or_default().push(&g.name),
            Err(why) => {
                unknown.insert(why);
            }
        }
    }
    out
}

/// The person whose stock `g` holds on `date`, or why the books do not tell.
fn person(g: &Godown, books: &Books, date: Date) -> Result<Person, String> {
    let held = &books.company.registrations;
    match &g.gst_place {
        None => match held.as_slice() {
            [only] => Ok(Person::Registered(only.gstin.clone())),
            [] | [_, _, ..] => Err(format!("{} does not say which GSTIN it is under", g.name)),
        },
        Some(GodownPlace::Registration(gstin)) => match held.iter().find(|r| r.gstin == *gstin) {
            None => Err(format!(
                "{} is under {gstin}, which the company does not hold",
                g.name
            )),
            Some(r) if r.effective_from > date => Err(format!(
                "{} is under {gstin}, which took effect only on {}",
                g.name, r.effective_from
            )),
            Some(r) => Ok(Person::Registered(r.gstin.clone())),
        },
        Some(GodownPlace::Unregistered(state)) => {
            match held.iter().find(|r| r.state == *state) {
                // Goods moved before the State had a GSTIN are still between two States.
                Some(r) if r.effective_from <= date => Err(format!(
                    "{} is recorded as in {} without a GSTIN, and the company has {} there",
                    g.name,
                    state.name(),
                    r.gstin
                )),
                Some(_) | None => Ok(Person::Unregistered(*state)),
            }
        }
        Some(GodownPlace::ThirdParty) => Err(format!(
            "{} is a third party's place, and goods sent for job work go without tax only when \
             they are back, or supplied from there, in time (CGST Act s.143)",
            g.name
        )),
    }
}

/// What a movement out of the persons of `out` into those of `into` is, all of them known.
fn between(out: &BTreeMap<Person, Vec<&str>>, into: &BTreeMap<Person, Vec<&str>>) -> JournalCheck {
    let all: BTreeSet<&Person> = out.keys().chain(into.keys()).collect();
    if all.len() < 2 {
        return JournalCheck::NoSupply;
    }
    let suppliers = out
        .keys()
        .filter(|from| into.keys().any(|to| to != *from))
        .filter_map(|p| match p {
            Person::Registered(gstin) => Some(gstin.clone()),
            Person::Unregistered(_) => None,
        })
        .collect();
    let unregistered = all.iter().find_map(|p| match p {
        Person::Registered(_) => None,
        Person::Unregistered(state) => Some(state.name()),
    });
    let todo = match unregistered {
        Some(state) => format!(
            "The company has no GSTIN in {state}, and an invoice to or from a place of its own \
             without one is not made here; add the GSTIN it has there first"
        ),
        None => "In its place, enter a tax invoice from the one GSTIN to the other; when no goods \
                 went between them, enter a stock journal for each GSTIN"
            .to_owned(),
    };
    JournalCheck::Supply {
        suppliers,
        reason: format!(
            "goods go out of {} and come into {}. The company's places under different GSTINs or \
             in different States are distinct persons, so this is a supply with tax (CGST Act \
             s.25(4) and (5), Schedule I para 2), which a stock journal does not work out. {todo}",
            listed(out),
            listed(into)
        ),
    }
}

/// Each person with its godowns, for a message.
fn listed(persons: &BTreeMap<Person, Vec<&str>>) -> String {
    let each: Vec<String> = persons
        .iter()
        .map(|(p, godowns)| format!("{} ({})", godowns.join(", "), p.text()))
        .collect();
    each.join(" and ")
}
