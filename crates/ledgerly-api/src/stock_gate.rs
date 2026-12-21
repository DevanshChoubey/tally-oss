//! Stock below zero and goods returned at saving (round s110). What a change does to the stock is
//! worked out by [`ledgerly_stock::negative::shortages`] and
//! [`ledgerly_stock::over_return::over_returns`]; this module decides what a change that leaves
//! too little does. Every save goes through it: a voucher posted, altered, inserted, cancelled or
//! deleted, whichever screen or command sends it.
//!
//! # Stock below zero
//!
//! The company chooses ([`Api::set_stock_policy`]): **ask** (the default), **refuse** or
//! **allow**. The default is the vendor's documented behaviour: "When there is insufficient stock
//! during sales entry, a warning message of negative stock with quantity details appears. You can
//! either update the stock first and then record the sale, or you can proceed with the sales
//! entry" (<https://help.tallysolutions.com/f12-configurations-in-txns/>, last updated 2026-12-03,
//! read 2026-12-21); the sales FAQ has the option to switch it off
//! (<https://help.tallysolutions.com/tally-prime/sales-process/faq-sales/>, read 2026-12-21). No
//! page has a setting that refuses the voucher; refusing is this app's own choice for a company
//! that wants it.
//!
//! A company that never chose follows its record ([`ledgerly_model::Company::negative_stock`]),
//! with one difference: `Block` is read as ask. Every company made before this round holds `Block`
//! because the app wrote it there with no way to see or change it, and nothing ever acted on it,
//! so it is not a choice somebody made. Refusing on it would stop a company in the middle of its
//! work.
//!
//! - Under **ask** a screen asks once ([`Api::with_stock_asked`]): nothing is written, the change
//!   comes back as [`ApiError::StockBelowZero`] and the question is kept for the screen
//!   ([`Api::take_stock_question`]). Saved again with that answer it goes in, and the audit record
//!   has the quantities as its reason. Where nobody can be asked (the command line, a program
//!   using the API) it goes in, the audit record has the reason, and the command line prints it.
//! - Under **refuse** nothing is written, and the text says where the choice is changed.
//! - **Imports** bring in books as they were kept and are never held back: the import names what
//!   falls short in its notes, under either choice.
//!
//! # More goods returned than went out
//!
//! This is refused whatever the company chose: it would create stock. An import notes it.

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};

use ledgerly_core::{Date, Decimal, Outcome, VoucherId};
use ledgerly_engine::EngineError;
use ledgerly_model::{Books, NegativeStockPolicy, StockMove};
use ledgerly_stock::negative::{Shortage, negative_episode, shortages};
use ledgerly_stock::over_return::{OverReturn, ReturnedAgainst, over_returns};
use ledgerly_stock::tracking::TrackingSide;
use ledgerly_store::follow::books_after;
use ledgerly_store::{Actor, Event, StoreError};

use crate::command::Command;
use crate::error::ApiError;
use crate::facade::Api;

/// The setting of what a change that takes stock below zero does: `ask`, `refuse` or `allow`.
pub const STOCK_POLICY_KEY: &str = "stock.below_zero";

/// A quantity a change takes below zero, with the names a user knows it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockBelowZero {
    /// The item.
    pub item: String,
    /// The symbol of its unit.
    pub unit: String,
    /// The godown that runs short; `None` when the item does over all its godowns.
    pub godown: Option<String>,
    /// The batch that runs short, when the goods are kept in one.
    pub batch: Option<String>,
    /// The first date on which there is too little.
    pub date: Date,
    /// The quantity there without the change.
    pub before: Decimal,
    /// The quantity there with it (negative).
    pub after: Decimal,
}

/// Why a change was held back for the stock it leaves. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockRefusal {
    /// What falls short.
    pub short: Vec<StockBelowZero>,
    /// `true` when the company refuses it; `false` when it may be saved once confirmed.
    pub refused: bool,
}

impl fmt::Display for StockRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&stock_text(&self.short))?;
        f.write_str(if self.refused {
            " The company does not allow this, so it was not saved. To allow it, change \"When \
             stock would go below zero\" in Company details, or run `ledgerly stock policy`."
        } else {
            " It was not saved."
        })
    }
}

/// How a change that leaves too little stock is answered.
#[derive(Debug, Default)]
enum Consent {
    /// Nobody is there to ask: it goes in and the audit record says so.
    #[default]
    Record,
    /// A screen asks; what the user saw and said yes to, if they did.
    Ask(Option<Vec<StockBelowZero>>),
    /// As `Record`, and this is told.
    Tell(fn(&str)),
}

/// What the save checks keep between calls.
#[derive(Debug, Default)]
pub(crate) struct StockGate {
    consent: Consent,
    question: Option<Vec<StockBelowZero>>,
    notes: Vec<String>,
}

/// What a change does to the stock that a save must answer for.
#[derive(Debug, Default)]
struct Found {
    short: Vec<StockBelowZero>,
    /// One sentence for each item of which more would be returned than went out.
    returned: Vec<String>,
}

fn quantity(q: Decimal, unit: &str) -> String {
    format!("{} {unit}", q.normalize()).trim_end().to_owned()
}

/// What falls short, one sentence each: the item and its place, by how much and when, and what
/// is there without the change.
#[must_use]
pub fn stock_text(short: &[StockBelowZero]) -> String {
    let mut out = String::new();
    for s in short {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&s.item);
        if let Some(godown) = &s.godown {
            let _infallible = write!(out, " in {godown}");
        }
        if let Some(batch) = &s.batch {
            let _infallible = write!(out, ", batch {batch},");
        }
        let _infallible = write!(
            out,
            " would be {} below zero on {}: {} there without this change.",
            quantity(s.after.abs(), &s.unit),
            s.date,
            quantity(s.before, &s.unit)
        );
    }
    out
}

/// The symbol of an item's unit, or nothing when the masters do not hold it.
fn unit_of(books: &Books, item: ledgerly_core::StockItemId) -> String {
    let masters = &books.masters;
    masters
        .stock_items
        .get(&item)
        .and_then(|i| masters.units.get(&i.unit))
        .map_or_default(|u| u.symbol.clone())
}

/// `after` are the books with the change, which hold a batch it creates.
fn named(after: &Books, s: Shortage) -> StockBelowZero {
    let masters = &after.masters;
    let place = s.place;
    StockBelowZero {
        item: item_name(after, s.item),
        unit: unit_of(after, s.item),
        godown: place.map(|(g, _)| {
            masters
                .godowns
                .get(&g)
                .map_or_else(|| format!("godown {}", g.0), |g| g.name.clone())
        }),
        batch: place.and_then(|(_, b)| b).map(|b| {
            masters
                .batches
                .get(&b)
                .map_or_else(|| format!("no. {}", b.0), |b| b.name.clone())
        }),
        date: s.date,
        before: s.before,
        after: s.after,
    }
}

fn item_name(books: &Books, id: ledgerly_core::StockItemId) -> String {
    books
        .masters
        .stock_items
        .get(&id)
        .map_or_else(|| format!("stock item {}", id.0), |i| i.name.clone())
}

/// Why more cannot be returned: what went out and what would be back.
fn return_text(books: &Books, r: &OverReturn) -> String {
    let item = item_name(books, r.item);
    let unit = unit_of(books, r.item);
    let party = books
        .masters
        .ledgers
        .get(&r.party)
        .map_or_else(|| format!("ledger {}", r.party.0), |l| l.name.clone());
    let (moved, returned) = (quantity(r.moved, &unit), quantity(r.returned, &unit));
    match &r.against {
        ReturnedAgainst::Tracking(side, number) => {
            let (note, verb) = match side {
                TrackingSide::Sales => ("delivery note", "delivered to"),
                TrackingSide::Purchase => ("receipt note", "received from"),
            };
            if r.moved.is_zero() {
                format!(
                    "No {note} of {party} up to {} has {item} under tracking number {number}, so \
                     none can be returned against it.",
                    r.date
                )
            } else {
                format!(
                    "{returned} of {item} would be returned under tracking number {number} by {}, \
                     but only {moved} were {verb} {party} under it.",
                    r.date
                )
            }
        }
        ReturnedAgainst::Invoice(side, number) => {
            let what = match side {
                TrackingSide::Sales => "invoice",
                TrackingSide::Purchase => "bill",
            };
            if r.moved.is_zero() {
                format!(
                    "{item} is not on {what} {number} of {party}, so none can be returned against it."
                )
            } else {
                format!(
                    "{returned} of {item} would be returned against {what} {number} of {party}, \
                     but the {what} has only {moved}."
                )
            }
        }
    }
}

fn stock_error(e: ledgerly_stock::StockError) -> ApiError {
    ApiError::Engine(crate::manufacture::stock_invalid("stock", e))
}

/// The vouchers `events` change, and the items on their stock lines before and after.
fn touched(events: &[Event]) -> (BTreeSet<VoucherId>, BTreeSet<ledgerly_core::StockItemId>) {
    let mut ids = BTreeSet::new();
    let mut items = BTreeSet::new();
    for event in events {
        let mut note = |v: &ledgerly_model::Voucher| {
            ids.insert(v.id);
            items.extend(v.inventory_lines.iter().map(|l| l.item));
        };
        if let Event::VoucherAltered { before, after } = event {
            note(before);
            note(after);
        } else if let Event::VoucherPosted(v)
        | Event::VoucherCancelled { before: v }
        | Event::VoucherDeleted { before: v } = event
        {
            note(v);
        }
    }
    (ids, items)
}

/// What `events` do to the stock of `books`. `below` says whether stock below zero is looked for.
fn find(events: &[Event], books: &Books, below: bool) -> Result<Found, ApiError> {
    let after = match books_after(books, events) {
        Ok(Some(after)) => after,
        // Books whose stock cannot be projected show no stock figure until that is put right, and
        // the command's own checks have said why.
        Ok(None) | Err(StoreError::Unsupported { .. }) => return Ok(Found::default()),
        Err(e) => return Err(e.into()),
    };
    let (ids, items) = touched(events);
    let returned = over_returns(books, &after, &ids)
        .map_err(stock_error)?
        .iter()
        .map(|r| return_text(&after, r))
        .collect();
    let short = if below {
        shortages(
            &items,
            &after.masters,
            &books.stock_moves,
            &after.stock_moves,
        )
        .map_err(stock_error)?
        .into_iter()
        .map(|s| named(&after, s))
        .collect()
    } else {
        Vec::new()
    };
    Ok(Found { short, returned })
}

fn too_many_returned(returned: &[String]) -> ApiError {
    ApiError::Engine(EngineError::Invalid {
        field: "goods returned".to_owned(),
        reason: returned.join(" "),
    })
}

impl Api {
    /// What a change that takes stock below zero does in this company: `Warn` asks, `Block`
    /// refuses, `Allow` says nothing. See the module note for a company that never chose.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::Stale`] when the setting or the books cannot be read;
    /// [`ApiError::BadSetting`] when the stored word is not one of the three (it is not guessed).
    pub fn stock_policy(&self) -> Result<NegativeStockPolicy, ApiError> {
        match self.setting(STOCK_POLICY_KEY)?.as_deref() {
            Some("ask") => Ok(NegativeStockPolicy::Warn),
            Some("refuse") => Ok(NegativeStockPolicy::Block),
            Some("allow") => Ok(NegativeStockPolicy::Allow),
            Some(other) => Err(ApiError::BadSetting {
                key: STOCK_POLICY_KEY.to_owned(),
                value: other.to_owned(),
            }),
            None => Ok(match self.cached_books()? {
                Outcome::Value(books) => match books.company.negative_stock {
                    NegativeStockPolicy::Allow => NegativeStockPolicy::Allow,
                    NegativeStockPolicy::Block | NegativeStockPolicy::Warn => {
                        NegativeStockPolicy::Warn
                    }
                },
                Outcome::Unsupported(_) => NegativeStockPolicy::Warn,
            }),
        }
    }

    /// Stores what a change that takes stock below zero does, as an audited setting change.
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] when the user's level may not alter company settings;
    /// [`ApiError::Store`] when the change cannot be written.
    pub fn set_stock_policy(&mut self, policy: NegativeStockPolicy) -> Result<(), ApiError> {
        if self.stock_policy().is_ok_and(|now| now == policy) {
            return Ok(());
        }
        self.change_setting(
            STOCK_POLICY_KEY,
            match policy {
                NegativeStockPolicy::Warn => "ask",
                NegativeStockPolicy::Block => "refuse",
                NegativeStockPolicy::Allow => "allow",
            },
        )
    }

    /// Runs `save` for a screen that can ask the user. `seen` is what the user saw fall short and
    /// said yes to, if they did; the answer holds for those quantities and this call only.
    pub fn with_stock_asked<T>(
        &mut self,
        seen: Option<Vec<StockBelowZero>>,
        save: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = std::mem::replace(&mut self.stock.consent, Consent::Ask(seen));
        let done = save(self);
        self.stock.consent = before;
        done
    }

    /// Says that nobody can answer a question about stock in this session (the command line):
    /// under ask a change goes in, and `tell` is given what falls short.
    pub fn save_stock_unattended(&mut self, tell: fn(&str)) {
        self.stock.consent = Consent::Tell(tell);
    }

    /// The question about stock the last change raised, if it raised one; asked for once.
    pub fn take_stock_question(&mut self) -> Option<Vec<StockBelowZero>> {
        self.stock.question.take()
    }

    /// What the changes of an import left short or returned in excess, since last asked.
    pub(crate) fn take_stock_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.stock.notes)
    }

    /// What `cmd` would take below zero, for a screen that says so before it asks; empty when the
    /// company allows it silently, or when the command would be refused anyway.
    ///
    /// # Errors
    /// [`ApiError::Store`] or [`ApiError::Stale`] when the books cannot be read.
    pub fn stock_left_short(&self, cmd: Command) -> Result<Vec<StockBelowZero>, ApiError> {
        if self.stock_policy()? == NegativeStockPolicy::Allow {
            return Ok(Vec::new());
        }
        match self.plan(cmd) {
            Ok(Outcome::Value(events)) => Ok(self.stock_found(&events)?.1.short),
            Ok(Outcome::Unsupported(_)) | Err(ApiError::Engine(_)) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// The company's choice, and what `events` do to the stock of the books held.
    fn stock_found(&self, events: &[Event]) -> Result<(NegativeStockPolicy, Found), ApiError> {
        let policy = self.stock_policy()?;
        let found = match self.cached_books()? {
            Outcome::Value(books) => find(events, books, policy != NegativeStockPolicy::Allow)?,
            // Books that cannot be replayed take no voucher in the first place.
            Outcome::Unsupported(_) => Found::default(),
        };
        Ok((policy, found))
    }

    /// Holds `events` back when they leave too little stock and nobody said yes, or return more
    /// than went out; otherwise the reason their audit record gives, or `None`.
    pub(crate) fn stock_gate(
        &mut self,
        events: &[Event],
        actor: &Actor,
    ) -> Result<Option<String>, ApiError> {
        self.stock.question = None;
        let (policy, Found { short, returned }) = self.stock_found(events)?;
        if matches!(actor, Actor::Import { .. }) {
            let mut said = returned;
            if !short.is_empty() {
                said.push(stock_text(&short));
            }
            if said.is_empty() {
                return Ok(None);
            }
            let text = said.join(" ");
            self.stock.notes.append(&mut said);
            return Ok(Some(format!("Imported without a question. {text}")));
        }
        if !returned.is_empty() {
            return Err(too_many_returned(&returned));
        }
        if short.is_empty() {
            return Ok(None);
        }
        if policy == NegativeStockPolicy::Block {
            return Err(ApiError::StockBelowZero(StockRefusal {
                short,
                refused: true,
            }));
        }
        let text = stock_text(&short);
        match &self.stock.consent {
            Consent::Record => Ok(Some(format!("Saved without a question. {text}"))),
            Consent::Tell(tell) => {
                tell(&text);
                Ok(Some(format!("Saved without a question. {text}")))
            }
            Consent::Ask(Some(seen)) if *seen == short => {
                Ok(Some(format!("Saved after the stock warning. {text}")))
            }
            Consent::Ask(_) => {
                self.stock.question = Some(short.clone());
                Err(ApiError::StockBelowZero(StockRefusal {
                    short,
                    refused: false,
                }))
            }
        }
    }

    /// Why `events` would be refused for the stock, for the check that runs while a voucher is
    /// typed. A change that is only asked about can be saved, so it is `None`.
    pub(crate) fn stock_refusal(&self, events: &[Event]) -> Result<Option<String>, ApiError> {
        let (policy, found) = self.stock_found(events)?;
        if !found.returned.is_empty() {
            return Ok(Some(too_many_returned(&found.returned).to_string()));
        }
        if found.short.is_empty() || policy != NegativeStockPolicy::Block {
            return Ok(None);
        }
        let refusal = StockRefusal {
            short: found.short,
            refused: true,
        };
        Ok(Some(refusal.to_string()))
    }

    /// The stock warnings of `events`, for a check that saves nothing.
    pub(crate) fn stock_warnings(&self, events: &[Event]) -> Result<Vec<String>, ApiError> {
        let (_, found) = self.stock_found(events)?;
        Ok(if found.short.is_empty() {
            Vec::new()
        } else {
            vec![stock_text(&found.short)]
        })
    }

    /// The items whose stock is below zero on some date, a sentence each: what a pull from the
    /// other program ends with.
    pub(crate) fn stock_standing_notes(&self) -> Result<Vec<String>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(_) => return Ok(Vec::new()),
        };
        if self.stock_policy()? == NegativeStockPolicy::Allow {
            return Ok(Vec::new());
        }
        let mut by_item: std::collections::BTreeMap<_, Vec<StockMove>> =
            std::collections::BTreeMap::new();
        for m in &books.stock_moves {
            by_item.entry(m.item).or_default().push(*m);
        }
        let mut out = Vec::new();
        for (id, moves) in &by_item {
            let Some(item) = books.masters.stock_items.get(id) else {
                continue;
            };
            if let Some(e) = negative_episode(item, moves, Date::MAX).map_err(stock_error)? {
                out.push(format!(
                    "stock of '{}': {} below zero on {}{}",
                    item.name,
                    quantity(e.qty_after.abs(), &unit_of(books, *id)),
                    e.date,
                    e.recovery.map_or_default(|r| format!(", until {}", r.date))
                ));
            }
        }
        Ok(out)
    }
}
