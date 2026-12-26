//! FIFO over every reading of where returned goods came from ([`crate::returns`]).
//!
//! # The line
//!
//! Lay the lots end to end in the order they came in, each as long as its quantity. An issue moves
//! a pointer to the right by its quantity and a customer's return moves it to the left; what is
//! left of the pointer has been issued, what is right of it is in stock. This is what
//! [`crate::fifo`] does: it takes from the first layer, puts back the piece issued last, and lets
//! a receipt cover goods issued before it (the pointer is then already past the lot's start).
//! Pointer below zero: goods came back that the books never issued, and they have no cost.
//!
//! A reading takes returns off some lots before the replay, so those lots are shorter and every
//! later lot starts further to the left. The pointer is the same in every reading. So what is left
//! of a lot, with every rounding on the way, depends on nothing but
//!
//! * what was taken off the lot itself, and
//! * where it starts, which is its place without returns less all that was taken off lots before it.
//!
//! Both are known from **which** returns have been placed so far, not from where each went.
//!
//! # Walking the lots
//!
//! The lots are walked in order with one state for each set of returns placed so far, holding the
//! least and the greatest value, over all ways to reach it, of the stock at the end of the financial
//! year. Two ways with the same set add the same amounts from there on, so the least and the greatest
//! total come from the least and the greatest so far, and nothing in between has to be kept.
//!
//! At a year end [`crate::fifo`] merges the layers into one at their total value. That layer is a lot
//! of the next year whose value differs between ways. A piece issued from a layer worth `v` gives
//! up `round(v x part)`, with `part` at most one: neither that nor what stays falls when `v` rises by
//! a paisa. So every later piece, and the closing value, never falls when `v` rises, and the least
//! and the greatest `v` give the least and the greatest closing value. Both are worked out in full,
//! with every rounding, so each is the value of a true reading and no figure is an estimate.
//!
//! When customers return, in a later year, more than that year has issued so far, pieces issued in
//! an earlier year come back at their own cost. Those in stock at the end of a later year are kept in
//! the state, and ways that differ in them are kept apart.
//!
//! A lot of which nothing is in stock at the end of its year or of any later one adds nothing
//! whatever it cost, so an amount that could not come off it changes nothing either.
//! The same holds of everything a year opened with once a year ends with all of it issued.

use std::collections::{BTreeMap, VecDeque};

use ledgerly_core::{Date, Decimal, FinancialYear, Paise, RoundingRule, round_rupees_to_paise};
use ledgerly_model::{StockItem, StockMove};

use crate::StockError;
use crate::fifo::{Layer, consume, put_back};
use crate::other_methods::returned_goods_rate;
use crate::return_places::{
    Bad, Budget, Choice, Codes, Left, Lot, Places, Spread, Stop, left_of, minus, overflow, plus,
};

/// One financial year of the replay.
struct Year {
    /// The lots that came in, by index, and for each the pointer it met (an index of `track`).
    lots: Vec<(usize, usize)>,
    /// The pointer at the start of the year and after each issue and customer's return.
    track: Vec<Decimal>,
    /// The greatest pointer from each index of `track` on.
    highest: Vec<Decimal>,
    /// The least pointer at the end of any later year; `None` in the last.
    later: Option<Decimal>,
}

impl Year {
    fn start(at: Decimal) -> Self {
        Self {
            lots: Vec::new(),
            track: vec![at],
            highest: Vec::new(),
            later: None,
        }
    }

    fn first(&self) -> Decimal {
        self.track.first().copied().unwrap_or(Decimal::ZERO)
    }

    fn end(&self) -> Decimal {
        self.track.last().copied().unwrap_or(Decimal::ZERO)
    }

    /// Whether goods up to `place` on the line are all issued at the end of this year and of every
    /// later one. Some may come back and leave again within a year: that is in no closing value.
    fn gone(&self, place: Decimal) -> bool {
        self.end() >= place && self.later.is_none_or(|low| low >= place)
    }

    /// As [`Self::gone`], and later goods were issued too.
    fn well_past(&self, place: Decimal) -> bool {
        self.end() > place && self.later.is_none_or(|low| low > place)
    }
}

/// The pointer over the whole history, year by year.
pub(crate) struct Line {
    years: Vec<Year>,
}

pub(crate) fn year_of(date: Date) -> Result<FinancialYear, StockError> {
    FinancialYear::containing(date).map_err(|e| StockError::Invalid {
        field: "moves".to_owned(),
        reason: format!("movement date {date}: {e}"),
    })
}

impl Line {
    /// The line of `moves`, sorted by date, without those `placed` says are taken off a lot
    /// instead. `lots` are [`crate::return_places::lots`] of the same moves; the first year is the one of `begin`,
    /// or of the first movement when that is earlier.
    pub(crate) fn new(
        lots: &[Lot],
        moves: &[StockMove],
        begin: Option<Date>,
        placed: impl Fn(&StockMove) -> bool,
    ) -> Result<Self, StockError> {
        let first = moves.first().map(|m| m.date);
        let mut years = Vec::new();
        let mut at = Decimal::ZERO;
        let mut year = Year::start(at);
        let mut next = lots.iter().take_while(|l| l.rank.is_none()).count();
        year.lots = (0..next).map(|i| (i, 0)).collect();
        let Some(from) = first.into_iter().chain(begin).min() else {
            years.push(year);
            return Ok(Self::finish(years));
        };
        let mut current = year_of(from)?;
        for m in moves {
            if placed(m) || (m.qty_in.0.is_zero() && m.qty_out.0.is_zero()) {
                continue;
            }
            let of = year_of(m.date)?;
            if of > current {
                current = of;
                years.push(std::mem::replace(&mut year, Year::start(at)));
            }
            if !m.qty_out.0.is_zero() {
                at = plus(at, m.qty_out.0)?;
                year.track.push(at);
            } else if m.customer_return {
                at = minus(at, m.qty_in.0)?;
                year.track.push(at);
            } else {
                year.lots.push((next, year.track.len().saturating_sub(1)));
                next = next.saturating_add(1);
            }
        }
        years.push(year);
        Ok(Self::finish(years))
    }

    fn finish(mut years: Vec<Year>) -> Self {
        let mut later: Option<Decimal> = None;
        for year in years.iter_mut().rev() {
            year.later = later;
            let mut highest = year.end();
            year.highest = year
                .track
                .iter()
                .rev()
                .map(|p| {
                    highest = highest.max(*p);
                    highest
                })
                .collect();
            year.highest.reverse();
            later = Some(later.map_or(year.end(), |low| low.min(year.end())));
        }
        Self { years }
    }

    /// The least pointer ever: below zero when customers returned more than was ever issued.
    pub(crate) fn lowest(&self) -> Decimal {
        self.years
            .iter()
            .flat_map(|y| y.track.iter().copied())
            .min()
            .unwrap_or(Decimal::ZERO)
    }

    /// The value of the goods at the end that the books never issued and customers returned.
    fn no_cost(&self, item: &StockItem, as_of: Date) -> Result<Paise, StockError> {
        let end = self.years.last().map_or(Decimal::ZERO, Year::end);
        if end >= Decimal::ZERO {
            return Ok(Paise::ZERO);
        }
        let rupees = returned_goods_rate(item, as_of)?
            .checked_mul(end.abs())
            .ok_or_else(overflow)?;
        Ok(round_rupees_to_paise(rupees, RoundingRule::HalfUpToPaise)?)
    }
}

/// A stretch of the line: the pieces of it that are issued, and those in stock.
struct Stretch {
    start: Decimal,
    end: Decimal,
    issued: Vec<Layer>,
    stock: VecDeque<Layer>,
}

impl Stretch {
    /// A lot, all of it in stock.
    fn lot(start: Decimal, qty: Decimal, value: Paise) -> Result<Self, StockError> {
        Ok(Self {
            start,
            end: plus(start, qty)?,
            issued: Vec::new(),
            stock: VecDeque::from([Layer {
                qty,
                value: Some(value),
            }]),
        })
    }

    /// Follows the pointer over the stretch: every stop inside it splits a piece, with the
    /// rounding of [`crate::fifo`].
    fn follow(&mut self, track: &[Decimal], budget: &mut Budget) -> Result<(), Stop> {
        // A stop costs far less than a way to place returns.
        budget.spend(track.len().div_ceil(16))?;
        let mut at = if self.issued.is_empty() {
            self.start
        } else {
            self.end
        };
        for stop in track {
            let to = (*stop).max(self.start).min(self.end);
            if to > at {
                consume(&mut self.stock, &mut self.issued, minus(to, at)?)?;
            } else if to < at {
                put_back(&mut self.stock, &mut self.issued, minus(at, to)?)?;
            }
            at = to;
        }
        Ok(())
    }

    fn stock_value(&self) -> Result<Paise, StockError> {
        let mut sum = Paise::ZERO;
        for layer in &self.stock {
            sum = sum.checked_add(layer.value.unwrap_or(Paise::ZERO))?;
        }
        Ok(sum)
    }

    /// The issued pieces some of which are in stock at the end of a later year.
    fn needed(self, year: &Year) -> Result<Vec<Layer>, StockError> {
        let Some(low) = year.later else {
            return Ok(Vec::new());
        };
        let mut end = self.start;
        let mut out = Vec::new();
        for piece in self.issued {
            end = plus(end, piece.qty)?;
            if end > low {
                out.push(piece);
            }
        }
        Ok(out)
    }
}

/// The returns placed, and the pieces issued that come back later.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    taken: u64,
    back: Vec<Layer>,
}

/// What is known of all the ways to reach a [`Key`].
#[derive(Clone, Copy)]
struct State {
    /// The quantity taken off the lots so far.
    off: Decimal,
    spread: Spread,
}

type States = BTreeMap<Key, State>;

fn reach(states: &mut States, key: Key, state: State) {
    match states.entry(key) {
        std::collections::btree_map::Entry::Vacant(free) => {
            free.insert(state);
        }
        std::collections::btree_map::Entry::Occupied(mut held) => {
            held.get_mut().spread.join(state.spread);
        }
    }
}

/// How the returns are placed.
enum How<'a> {
    /// In every way.
    Every(&'a Codes, &'a [usize]),
    /// In one: what comes off each lot.
    Plan(&'a [Choice]),
}

struct Walk<'a> {
    places: &'a Places<'a>,
    how: How<'a>,
    budget: &'a mut Budget,
    /// The quantity of all lots before each lot, and of all at the end.
    starts: Vec<Decimal>,
}

impl Walk<'_> {
    fn start_of(&self, lot: usize, off: Decimal) -> Result<Decimal, StockError> {
        minus(self.starts.get(lot).copied().unwrap_or(Decimal::ZERO), off)
    }

    fn choices(&mut self, lot: usize, taken: u64) -> Result<Vec<Choice>, Stop> {
        match &self.how {
            How::Every(codes, _) => codes.choices(self.places, lot, taken, self.budget),
            How::Plan(plan) => {
                self.budget.spend(1)?;
                Ok(vec![plan.get(lot).copied().unwrap_or(Choice::NONE)])
            }
        }
    }

    /// Whether every return that no lot after `lot` can hold is in `taken`.
    fn in_time(&self, lot: usize, taken: u64) -> bool {
        match &self.how {
            How::Every(codes, last) => {
                self.places
                    .offs
                    .iter()
                    .zip(*last)
                    .enumerate()
                    .all(|(kind, (off, last))| {
                        *last > lot || codes.placed(self.places, taken, kind) == off.count
                    })
            }
            How::Plan(_) => true,
        }
    }

    /// Adds the lot at `index`, which met the pointer at `arrived`, to every state.
    fn add_lot(
        &mut self,
        states: States,
        year: &Year,
        (index, arrived): (usize, usize),
    ) -> Result<States, Stop> {
        let Some(lot) = self.places.lots.get(index) else {
            return Ok(states);
        };
        let mut next = States::new();
        for (key, state) in states {
            let start = self.start_of(index, state.off)?;
            for choice in self.choices(index, key.taken)? {
                let taken = key.taken.saturating_add(choice.code);
                if !self.in_time(index, taken) {
                    continue;
                }
                self.budget.spend(key.back.len())?;
                let mut key = Key {
                    taken,
                    back: key.back.clone(),
                };
                let mut reached = State {
                    off: plus(state.off, choice.qty)?,
                    spread: state.spread,
                };
                match left_of(lot, choice)? {
                    Left::NoCost(qty) => {
                        // Nothing of the lot is left to carry a cost, or no value can be given.
                        let end = plus(start, qty)?;
                        let none_left = year.gone(end) && (!qty.is_zero() || year.well_past(start));
                        if !none_left {
                            key.back.clear();
                            reached.spread = Spread {
                                range: None,
                                bad: state.spread.bad.or(Some(Bad {
                                    lot: index,
                                    qty: choice.qty,
                                    value: choice.value,
                                })),
                            };
                        }
                    }
                    Left::Lot(qty, value) => {
                        let (stock, mut back) =
                            self.year_end(year, arrived, Stretch::lot(start, qty, value)?)?;
                        reached.spread = shifted(state.spread, stock)?;
                        if reached.spread.range.is_some() {
                            key.back.append(&mut back);
                        }
                    }
                }
                reach(&mut next, key, reached);
            }
        }
        Ok(next)
    }

    /// The value in stock of a stretch at the end of `year`, and its issued pieces that come back.
    fn year_end(
        &mut self,
        year: &Year,
        arrived: usize,
        mut stretch: Stretch,
    ) -> Result<(Paise, Vec<Layer>), Stop> {
        if stretch.start == stretch.end || year.gone(stretch.end) {
            return Ok((Paise::ZERO, Vec::new()));
        }
        let untouched = stretch.issued.is_empty()
            && year
                .highest
                .get(arrived)
                .is_none_or(|p| *p <= stretch.start);
        if !untouched {
            stretch.follow(year.track.get(arrived..).unwrap_or_default(), self.budget)?;
        }
        Ok((stretch.stock_value()?, stretch.needed(year)?))
    }

    /// Opens `year` with what each state held at the end of the year before: one layer worth the
    /// value then, and the pieces issued that come back. `lots` is how many lots had come in.
    fn open_year(&mut self, states: States, year: &Year, lots: usize) -> Result<States, Stop> {
        let mut next = States::new();
        for (key, state) in states {
            let line_end = self.start_of(lots, state.off)?;
            if year.gone(line_end) {
                // None of it is left at the end of this year or comes back, whatever it cost.
                let key = Key {
                    taken: key.taken,
                    back: Vec::new(),
                };
                let spread = Spread {
                    range: Some((Paise::ZERO, Paise::ZERO)),
                    bad: None,
                };
                reach(&mut next, key, State { spread, ..state });
                continue;
            }
            let Some((low, high)) = state.spread.range else {
                reach(&mut next, key, state);
                continue;
            };
            let start = year.first().max(Decimal::ZERO).min(line_end);
            let mut back_qty = Decimal::ZERO;
            for piece in &key.back {
                back_qty = plus(back_qty, piece.qty)?;
            }
            let (returned, old) = if key.back.is_empty() {
                (Paise::ZERO, Vec::new())
            } else {
                let stretch = Stretch {
                    start: minus(start, back_qty)?,
                    end: start,
                    issued: key.back.clone(),
                    stock: VecDeque::new(),
                };
                self.year_end(year, 0, stretch)?
            };
            let carried = minus(line_end, start)?;
            let mut bad = state.spread.bad;
            for value in [low, high] {
                let (stock, issued) =
                    self.year_end(year, 0, Stretch::lot(start, carried, value)?)?;
                let mut back = old.clone();
                back.extend(issued);
                let total = returned.checked_add(stock)?;
                let spread = Spread {
                    range: Some((total, total)),
                    bad: bad.take(),
                };
                let key = Key {
                    taken: key.taken,
                    back,
                };
                reach(&mut next, key, State { spread, ..state });
            }
        }
        Ok(next)
    }

    fn run(&mut self, line: &Line) -> Result<Option<Spread>, Stop> {
        let begin = State {
            off: Decimal::ZERO,
            spread: Spread {
                range: Some((Paise::ZERO, Paise::ZERO)),
                bad: None,
            },
        };
        let mut states = States::from([(
            Key {
                taken: 0,
                back: Vec::new(),
            },
            begin,
        )]);
        let mut lots = 0_usize;
        for year in &line.years {
            if lots > 0 {
                states = self.open_year(states, year, lots)?;
            }
            for lot in &year.lots {
                states = self.add_lot(states, year, *lot)?;
            }
            lots = lots.saturating_add(year.lots.len());
        }
        let full = match &self.how {
            How::Every(codes, _) => codes.full,
            How::Plan(_) => 0,
        };
        let mut out: Option<Spread> = None;
        for (_, state) in states.into_iter().filter(|(key, _)| key.taken == full) {
            out.get_or_insert_default().join(state.spread);
        }
        Ok(out)
    }
}

fn shifted(spread: Spread, by: Paise) -> Result<Spread, StockError> {
    let range = match spread.range {
        Some((low, high)) => Some((low.checked_add(by)?, high.checked_add(by)?)),
        None => None,
    };
    Ok(Spread { range, ..spread })
}

/// The closing value of `item` over the readings `plan` gives (every one when it is `None`): the
/// least and the greatest. `None` when there is no reading.
pub(crate) fn spread(
    item: &StockItem,
    as_of: Date,
    line: &Line,
    places: &Places<'_>,
    plan: Option<&[Choice]>,
    budget: &mut Budget,
) -> Result<Option<Spread>, Stop> {
    let mut starts = Vec::with_capacity(places.lots.len().saturating_add(1));
    let mut sum = Decimal::ZERO;
    for lot in places.lots {
        starts.push(sum);
        sum = plus(sum, lot.qty)?;
    }
    starts.push(sum);
    let found = if let Some(plan) = plan {
        Walk {
            places,
            how: How::Plan(plan),
            budget,
            starts,
        }
        .run(line)?
    } else {
        let Some(last) = places.last_holders() else {
            return Ok(None);
        };
        let codes = Codes::new(&places.offs).ok_or(Stop::TooMany)?;
        Walk {
            places,
            how: How::Every(&codes, &last),
            budget,
            starts,
        }
        .run(line)?
    };
    let Some(found) = found else {
        return Ok(None);
    };
    Ok(Some(shifted(found, line.no_cost(item, as_of)?)?))
}
