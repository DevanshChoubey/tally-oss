//! What the invoice screen asks the engine for besides tax: the number the voucher will get (the
//! "SI/0418" of the title) and the party's balance now and after saving (the line under the
//! narration). Both come from the API through the worker; the screen shows the answers and adds
//! nothing to them (rule C4).

use ledgerly_api::{Api, BalanceChange, InvoicedAgainst, LedgerClosing, OpenBill};
use ledgerly_core::{Date, Gstin, LedgerId, Outcome, VoucherId, VoucherTypeId};
use ledgerly_model::{BaseVoucherKind, Voucher};

use crate::worker::{ApiWorker, Poll, Ticket};

/// The worker's answer for the next voucher number.
type NumberReply = Result<Outcome<Option<String>>, String>;

/// What a next number is asked for: the voucher type, the date and, in a company with several
/// GSTINs, the one the voucher belongs to (each has its own numbers, round s110).
pub(crate) type NumberKey = (VoucherTypeId, Date, Option<Gstin>);

/// The worker's answer for the balance change.
type BalanceReply = Result<Outcome<BalanceChange>, String>;

/// The worker's answer for a ledger's balance on a date.
type NowReply = Result<Outcome<LedgerClosing>, String>;

/// A ledger, a date, and the books asked over ([`crate::AppCtx::books_serial`]).
pub(crate) type NowKey = (LedgerId, Date, u64);

/// The worker's answer for a ledger's open bills.
type OpenReply = Result<Outcome<Vec<OpenBill>>, String>;

/// The worker's answer for the invoice a note is against.
type InvoicedReply = Result<Outcome<InvoicedAgainst>, String>;

/// What the invoiced-quantity answer is for: the note's kind, its party and the reference typed.
pub(crate) type InvoicedKey = (BaseVoucherKind, LedgerId, String, Option<Gstin>);

/// The balance line's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BalanceShown {
    /// The engine's balance now and after saving.
    Change(BalanceChange),
    /// The engine cannot give it; the reason is not shown as a figure.
    Missing(String),
}

/// The answers held, and the requests in flight.
#[derive(Default)]
pub(crate) struct Extras {
    /// The books the answers are about ([`crate::AppCtx::books_serial`]).
    books_seen: Option<u64>,
    /// Whether Save can be pressed (UX review F-10).
    pub(crate) gate: crate::screens::save_gate::SaveGate,
    /// What the number answer is for.
    number_for: Option<NumberKey>,
    /// The number the engine will give, when it gives one.
    pub(crate) number: Option<String>,
    number_ticket: Option<(NumberKey, Ticket<NumberReply>)>,
    /// What the balance answer is for.
    balance_for: Option<(LedgerId, Voucher)>,
    /// The balance answer.
    pub(crate) balance: Option<BalanceShown>,
    balance_ticket: Option<((LedgerId, Voucher), Ticket<BalanceReply>)>,
    /// What the balance-on-a-date answer is for (round s54): the ledger, the date and the books
    /// it was asked over ([`crate::AppCtx::books_serial`]).
    now_for: Option<NowKey>,
    /// That ledger's balance on that date, when the engine gave it.
    now: Option<LedgerClosing>,
    now_ticket: Option<(NowKey, Ticket<NowReply>)>,
    /// What the screen last wanted the balance on a date for.
    now_wanted: Option<NowKey>,
    /// What the open-bills answer is for.
    open_for: Option<(LedgerId, Date)>,
    /// The open bills of that ledger on that date, when the engine gave them.
    pub(crate) open: Option<Vec<OpenBill>>,
    open_ticket: Option<((LedgerId, Date), Ticket<OpenReply>)>,
    /// The stored voucher being altered, whose own allocations the open bills leave out.
    pub(crate) altering: Option<VoucherId>,
    /// What the invoiced answer is for.
    invoiced_for: Option<InvoicedKey>,
    /// The invoice the note is against, when the engine found it.
    pub(crate) invoiced: Option<InvoicedAgainst>,
    invoiced_ticket: Option<(InvoicedKey, Ticket<InvoicedReply>)>,
}

/// The bills of `ledger` open on `date`, as the bill-wise details list them: for an alteration,
/// without the stored voucher's own allocations ([`Api::open_bills_without`]).
pub(crate) fn fetch_open_bills(
    api: &Api,
    ledger: LedgerId,
    date: Date,
    altering: Option<VoucherId>,
) -> OpenReply {
    match altering {
        Some(voucher) => api.open_bills_without(ledger, date, voucher),
        None => api.open_bills(ledger, date),
    }
    .map_err(|e| e.to_string())
}

impl Extras {
    /// Runs each frame, first. `true` when the books on screen changed since the last frame (a save
    /// here, by another program or on another computer): answers about the old ones are forgotten,
    /// so the screen asks again, and does the same with its own.
    pub(crate) fn follow_books(&mut self, ctx: &crate::AppCtx) -> bool {
        self.gate.stand().follow(ctx.books_at);
        let seen = self.books_seen.replace(ctx.books_serial);
        if seen.is_none_or(|serial| serial == ctx.books_serial) {
            return false;
        }
        self.balance_for = None;
        self.balance_ticket = None;
        self.open_for = None;
        self.open_ticket = None;
        self.invoiced_for = None;
        self.invoiced_ticket = None;
        true
    }

    /// Forgets the number, so the next frame asks again (after a save the next number is a new one).
    pub(crate) fn forget_number(&mut self) {
        self.number_for = None;
        self.number = None;
    }

    /// The number on screen for `voucher`; `None` while it is still for another type or date.
    pub(crate) fn number_shown(&self, voucher: &Voucher) -> Option<String> {
        self.number_for
            .as_ref()
            .filter(|_| self.number_ticket.is_none())
            .filter(|(type_id, date, gstin)| {
                (*type_id, *date) == (voucher.type_id, voucher.date)
                    && (gstin.is_none() || *gstin == voucher.rare.gst_registration)
            })
            .and(self.number.clone())
    }

    /// Hands in finished answers and asks for the number of a voucher of `want` when the held
    /// answer is for another. Returns whether a request is in flight.
    pub(crate) fn drive_number(&mut self, worker: &ApiWorker, want: Option<NumberKey>) -> bool {
        if let Some((key, mut ticket)) = self.number_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => self.number_ticket = Some((key, ticket)),
                Poll::Ready(reply) => {
                    self.number = match reply {
                        Ok(Outcome::Value(number)) => number,
                        Ok(Outcome::Unsupported(_)) | Err(_) => None,
                    };
                    self.number_for = Some(key);
                }
                Poll::Lost => {
                    self.number = None;
                    self.number_for = Some(key);
                }
            }
        }
        if self.number_ticket.is_none()
            && let Some(key) = want
            && self.number_for.as_ref() != Some(&key)
        {
            let (type_id, date, gstin) = key.clone();
            let ticket = worker.run(move |api: &mut Api| {
                api.next_voucher_number_of(type_id, date, gstin.as_ref())
                    .map_err(|e| e.to_string())
            });
            self.number_ticket = Some((key, ticket));
        }
        self.number_ticket.is_some()
    }

    /// As [`Self::drive_number`] for the balance of `party` once `voucher` (with its ledger lines)
    /// is saved. `None` for `want` clears the line.
    pub(crate) fn drive_balance(
        &mut self,
        worker: &ApiWorker,
        want: Option<(LedgerId, Voucher)>,
    ) -> bool {
        if let Some((key, mut ticket)) = self.balance_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => self.balance_ticket = Some((key, ticket)),
                Poll::Ready(reply) => {
                    self.balance = Some(match reply {
                        Ok(Outcome::Value(change)) => BalanceShown::Change(change),
                        Ok(Outcome::Unsupported(u)) => BalanceShown::Missing(u.reason),
                        Err(e) => BalanceShown::Missing(e),
                    });
                    self.balance_for = Some(key);
                }
                Poll::Lost => {
                    self.balance = Some(BalanceShown::Missing(
                        "the engine stopped before it answered".to_owned(),
                    ));
                    self.balance_for = Some(key);
                }
            }
        }
        let Some(key) = want else {
            self.balance_for = None;
            self.balance = None;
            return self.balance_ticket.is_some();
        };
        if self.balance_ticket.is_none() && self.balance_for.as_ref() != Some(&key) {
            let (party, voucher) = key.clone();
            // An alteration's draft takes the stored voucher's place (round s53: counted twice
            // before, the contra's "after" took both the stored and the typed amount off).
            let altering = self.altering;
            let ticket = worker.run(move |api: &mut Api| {
                match altering {
                    Some(stored) => api.balance_change_without(party, &voucher, stored),
                    None => api.balance_change(party, &voucher),
                }
                .map_err(|e| e.to_string())
            });
            self.balance_ticket = Some((key, ticket));
        }
        self.balance_ticket.is_some()
    }

    /// As [`Self::drive_number`] for `ledger`'s balance on `date` over the books as they are
    /// ([`Api::balance_on`]), for a screen whose voucher does not build yet (round s54). `None` for
    /// `want` forgets the answer and any request in flight, so the next time it is wanted it is
    /// asked again over the books as they are then. Returns whether a request is in flight.
    pub(crate) fn drive_now(&mut self, worker: &ApiWorker, want: Option<NowKey>) -> bool {
        self.now_wanted = want;
        let Some(key) = want else {
            self.now_for = None;
            self.now = None;
            self.now_ticket = None;
            return false;
        };
        if let Some((asked, mut ticket)) = self.now_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => self.now_ticket = Some((asked, ticket)),
                Poll::Ready(reply) => {
                    self.now = match reply {
                        Ok(Outcome::Value(closing)) => Some(closing),
                        Ok(Outcome::Unsupported(_)) | Err(_) => None,
                    };
                    self.now_for = Some(asked);
                }
                Poll::Lost => {
                    self.now = None;
                    self.now_for = Some(asked);
                }
            }
        }
        if self.now_ticket.is_none() && self.now_for != Some(key) {
            let (ledger, date, _) = key;
            let ticket = worker
                .run(move |api: &mut Api| api.balance_on(ledger, date).map_err(|e| e.to_string()));
            self.now_ticket = Some((key, ticket));
        }
        self.now_ticket.is_some()
    }

    /// The balance the engine gave for what the screen last wanted ([`Self::drive_now`]);
    /// `None` while it is for another ledger, date or books, still asked, or not given.
    pub(crate) fn now_shown(&self) -> Option<(LedgerId, Date, LedgerClosing)> {
        let wanted = self.now_wanted?;
        self.now_for
            .filter(|_| self.now_ticket.is_none())
            .filter(|held| *held == wanted)
            .and(self.now)
            .map(|closing| (wanted.0, wanted.1, closing))
    }

    /// As [`Self::drive_number`] for the bills of `ledger` open on `date`. `None` for `want`
    /// forgets the answer. Returns whether a request is in flight.
    pub(crate) fn drive_open_bills(
        &mut self,
        worker: &ApiWorker,
        want: Option<(LedgerId, Date)>,
    ) -> bool {
        if let Some((key, mut ticket)) = self.open_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => self.open_ticket = Some((key, ticket)),
                Poll::Ready(reply) => {
                    self.open = match reply {
                        Ok(Outcome::Value(bills)) => Some(bills),
                        Ok(Outcome::Unsupported(_)) | Err(_) => None,
                    };
                    self.open_for = Some(key);
                }
                Poll::Lost => {
                    self.open = None;
                    self.open_for = Some(key);
                }
            }
        }
        let Some(key) = want else {
            return self.open_ticket.is_some();
        };
        if self.open_ticket.is_none() && self.open_for != Some(key) {
            let (ledger, date) = key;
            let altering = self.altering;
            let ticket =
                worker.run(move |api: &mut Api| fetch_open_bills(api, ledger, date, altering));
            self.open_ticket = Some((key, ticket));
        }
        self.open_ticket.is_some()
    }

    /// As [`Self::drive_number`] for the invoice a note is against. `None` for `want` forgets the
    /// answer. Returns whether a request is in flight.
    pub(crate) fn drive_invoiced(&mut self, worker: &ApiWorker, want: Option<InvoicedKey>) -> bool {
        if let Some((key, mut ticket)) = self.invoiced_ticket.take() {
            match ticket.poll() {
                Poll::Pending | Poll::Taken => self.invoiced_ticket = Some((key, ticket)),
                Poll::Ready(reply) => {
                    self.invoiced = match reply {
                        Ok(Outcome::Value(found)) => Some(found),
                        Ok(Outcome::Unsupported(_)) | Err(_) => None,
                    };
                    self.invoiced_for = Some(key);
                }
                Poll::Lost => {
                    self.invoiced = None;
                    self.invoiced_for = Some(key);
                }
            }
        }
        let Some(key) = want else {
            self.invoiced_for = None;
            self.invoiced = None;
            return self.invoiced_ticket.is_some();
        };
        if self.invoiced_ticket.is_none() && self.invoiced_for.as_ref() != Some(&key) {
            let (kind, party, reference, own) = key.clone();
            let ticket = worker.run(move |api: &mut Api| {
                api.invoiced_against_of(kind, party, &reference, own.as_ref())
                    .map_err(|e| e.to_string())
            });
            self.invoiced_ticket = Some((key, ticket));
        }
        self.invoiced_ticket.is_some()
    }

    /// The invoice found, when the answer held is for exactly `key`.
    pub(crate) fn invoiced_for(&self, key: &InvoicedKey) -> Option<&InvoicedAgainst> {
        match &self.invoiced_for {
            Some(held) if held == key => self.invoiced.as_ref(),
            Some(_) | None => None,
        }
    }

    /// The open bills, when the answer held is for exactly `ledger` on `date`.
    pub(crate) fn open_bills_for(&self, ledger: LedgerId, date: Date) -> Option<&[OpenBill]> {
        match self.open_for {
            Some(key) if key == (ledger, date) => self.open.as_deref(),
            Some(_) | None => None,
        }
    }

    /// Holds `bills` as the answer for `ledger` on `date` (a host or test that already has them).
    pub(crate) fn set_open_bills(&mut self, ledger: LedgerId, date: Date, bills: Vec<OpenBill>) {
        self.open_for = Some((ledger, date));
        self.open = Some(bills);
    }

    /// The balance answer, when it is for exactly `party` and `voucher`.
    pub(crate) fn balance_for(&self, party: LedgerId, voucher: &Voucher) -> Option<&BalanceShown> {
        match &self.balance_for {
            Some((p, v)) if *p == party && v == voucher => self.balance.as_ref(),
            Some(_) | None => None,
        }
    }
}
