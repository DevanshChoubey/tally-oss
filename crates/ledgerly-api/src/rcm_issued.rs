//! The serial numbers and dates of the recipient's invoice and the payment voucher of a
//! reverse-charge purchase, remembered as audited settings (round s71).
//!
//! Round s68 builds both documents ([`Api::rcm_self_invoice`], [`Api::rcm_payment_voucher`]) from a
//! serial number and dates given by the caller. This module is where a screen issues them: it
//! checks the number against the ones already issued, remembers what was issued, and shows the
//! same document again.
//!
//! # What is stored
//!
//! Through `change_setting`, as `gstr3b_answers` does (typed value; one this build cannot read is
//! [`ApiError::BadSetting`]):
//!
//! * `rcm.invoice.<purchase id>`: the recipient's invoice of a purchase;
//! * `rcm.payment.<purchase id>.<payment id>`: the payment voucher of one payment of a purchase;
//! * `rcm.serials.<invoice|payment>.<GSTIN>.<first calendar year of the financial year>`: the
//!   serial numbers issued, in the order issued, for that kind of document, registration and
//!   financial year.
//!
//! The first two hold the serial number, the date of issue, the date of receipt (invoice only), the
//! registration and financial year, and the figures the document showed when issued (the value
//! column of its page). They are keyed by the voucher's id, which stays when the voucher's number
//! changes.
//!
//! # The serial number
//!
//! Rule 46(b) and Rule 52(b) of the CGST Rules, 2017 ask for "a consecutive serial number not
//! exceeding sixteen characters, in one or multiple series, containing alphabets or numerals or
//! special characters hyphen or dash and slash symbolised as '-' and '/' respectively, and any
//! combination thereof, unique for a financial year" (CBIC, Part A of the Rules, 24.09.2021
//! compilation, read 2026-12-18 as in round s68). So:
//!
//! * a number already issued for the same kind of document, the same GSTIN and the same financial
//!   year (that of the date of issue, 1 April to 31 March) is refused, whatever the letter case;
//!   another year, another kind of document and another GSTIN are separate;
//! * [`Api::rcm_next_serial`] offers the number after the last one issued in that year only when it
//!   can be worked out: the trailing digits plus one, with the same width, the rest kept as it
//!   was. With none issued, or no trailing digits, it offers nothing and the user types the
//!   number. No prefix is made up. "Consecutive" in the rule is the user's to keep: a typed number
//!   that skips ahead is accepted, as the books cannot tell a deliberate series from a gap.
//!
//! # Once issued
//!
//! The document opens again with the stored number and dates ([`Api::rcm_self_invoice_issued`],
//! [`Api::rcm_payment_voucher_issued`]) and issuing it a second time is refused. The number and
//! dates cannot be changed: the rule wants the number unique for the year and the document is
//! handed to, or kept for, the other party and the return, so a second number for the same supply
//! would be a second document. The app treats a recorded IRN the same way: a second one for the
//! voucher is refused. A wrong document is a matter for the user's adviser, not a silent edit.
//!
//! # A purchase altered after issue
//!
//! As an e-invoice altered after its IRN shows "Voucher Information Mismatch with QR Code" and is
//! not sent again as it stood (`Api::edoc_status`), a document the books no longer give with the
//! figures it showed when issued is not shown under the issued number: the call is `Unsupported`
//! and says the books were altered. The purchase or payment may have changed, or a master the page
//! names (the supplier's or the company's name and address), so the reason does not say which.
//! Nothing is re-numbered or overwritten.
//!
//! # Reads and writes
//!
//! Only [`Api::issue_rcm_self_invoice`] and [`Api::issue_rcm_payment_voucher`] write. The number
//! list is written first and the record second: if the second write fails the number stays held
//! for the same document and issuing it again with the same number is accepted.

use ledgerly_core::{Date, FinancialYear, Month, Outcome, VoucherId};
use ledgerly_gst::rcm_documents::validate_serial;
use ledgerly_model::{BaseVoucherKind, BillRefKind, Books, Voucher};
use ledgerly_print::pdf::{PrintedDocument, ReportPage};
use ledgerly_print::setup::PrintSetup;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::facade::Api;
use crate::rcm_documents::{dmy, payable_for, render};

/// Which of the two documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RcmDocKind {
    /// The recipient's invoice (s.31(3)(f), Rule 46).
    SelfInvoice,
    /// The payment voucher (s.31(3)(g), Rule 52).
    PaymentVoucher,
}

impl RcmDocKind {
    /// The word its settings keys carry.
    const fn word(self) -> &'static str {
        match self {
            Self::SelfInvoice => "invoice",
            Self::PaymentVoucher => "payment",
        }
    }

    /// What the document is called in a refusal.
    const fn what(self) -> &'static str {
        match self {
            Self::SelfInvoice => "the recipient's invoice",
            Self::PaymentVoucher => "the payment voucher",
        }
    }
}

/// What was issued: the number and the dates, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmIssued {
    /// The serial number.
    pub serial: String,
    /// The date of issue (for a payment voucher, the payment's date).
    pub issued_on: Date,
    /// The day the supply was received (the recipient's invoice only).
    pub receipt: Option<Date>,
}

/// How one document stands for a purchase (or one payment of it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmDocStatus {
    /// Why the engine says the document is not due or cannot be made, when it does. `None` when it
    /// is due or already issued.
    pub refusal: Option<String>,
    /// What was issued, when it was.
    pub issued: Option<RcmIssued>,
    /// Why an issued document is not shown any more: the purchase was altered after issue.
    pub altered: Option<String>,
    /// The number after the last one issued in the financial year of the document's date, when
    /// that can be worked out ([`Api::rcm_next_serial`]).
    pub next_serial: Option<String>,
}

/// A payment of the purchase's bill, and how its payment voucher stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmPaymentStatus {
    /// The payment voucher.
    pub payment: VoucherId,
    /// Its number, when it has one.
    pub number: Option<String>,
    /// Its date.
    pub date: Date,
    /// How its payment voucher stands.
    pub status: RcmDocStatus,
}

/// What a screen shows for a reverse-charge purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcmCardStatus {
    /// The recipient's invoice.
    pub self_invoice: RcmDocStatus,
    /// The payments that settle the purchase's bill, oldest first.
    pub payments: Vec<RcmPaymentStatus>,
    /// Why there is no payment voucher to issue, when there is no payment to list: the engine's
    /// reason when the purchase itself cannot have one, else that no payment names its bill.
    pub no_payment: Option<String>,
}

/// What is stored for an issued document.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct IssuedStored {
    serial: String,
    /// `YYYY-MM-DD`.
    issued_on: String,
    /// `YYYY-MM-DD`, for the invoice.
    receipt: Option<String>,
    gstin: String,
    /// The first calendar year of the financial year of `issued_on`.
    year: i32,
    /// The value column of the page, as issued.
    figures: Vec<String>,
}

/// One number held in the list of a kind, registration and year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SerialEntry {
    serial: String,
    purchase: u64,
    payment: Option<u64>,
}

/// One document: its kind, purchase and (for a payment voucher) payment.
#[derive(Debug, Clone, Copy)]
struct Subject {
    kind: RcmDocKind,
    purchase: VoucherId,
    payment: Option<VoucherId>,
}

impl Subject {
    fn record_key(self) -> String {
        match self.payment {
            None => format!("rcm.{}.{}", self.kind.word(), self.purchase.0),
            Some(p) => format!("rcm.{}.{}.{}", self.kind.word(), self.purchase.0, p.0),
        }
    }

    fn entry_is(self, e: &SerialEntry) -> bool {
        e.purchase == self.purchase.0 && e.payment == self.payment.map(|p| p.0)
    }
}

fn index_key(kind: RcmDocKind, gstin: &str, year: i32) -> String {
    format!("rcm.serials.{}.{gstin}.{year}", kind.word())
}

/// The first calendar year of the financial year (1 April to 31 March) of `on`.
fn year_of(on: Date) -> Option<i32> {
    FinancialYear::containing(on).ok().map(|y| y.start.year())
}

fn date_text(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

fn date_from_text(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let month = Month::try_from(m.parse::<u8>().ok()?).ok()?;
    Date::from_calendar_date(y.parse().ok()?, month, d.parse().ok()?).ok()
}

/// The number after `last`: its trailing digits plus one, in the same width, the rest unchanged.
/// `None` when `last` has no trailing digits or the result is not a serial number the rules allow.
fn next_after(last: &str) -> Option<String> {
    let split = last
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(i, _)| i)?;
    let (head, digits) = last.split_at(split);
    let n: u64 = digits.parse().ok()?;
    let next = format!("{head}{:0width$}", n.checked_add(1)?, width = digits.len());
    validate_serial(&next).ok().map(|()| next)
}

fn figures(page: &ReportPage) -> Vec<String> {
    page.rows.iter().filter_map(|r| r.get(1).cloned()).collect()
}

fn bad(key: &str, value: &str) -> ApiError {
    ApiError::BadSetting {
        key: key.to_owned(),
        value: value.to_owned(),
    }
}

/// The only GSTIN the company's documents are issued under, or why there is none.
fn only_gstin(books: &Books) -> Result<String, String> {
    match books.company.registrations.as_slice() {
        [one] => Ok(one.gstin.as_str().to_owned()),
        [] => Err("the company has no GSTIN to number the document under".to_owned()),
        _ => Err(
            "the company has several GSTINs; numbering under each of them is not supported"
                .to_owned(),
        ),
    }
}

/// The payments whose party line settles the bill the purchase opened, oldest first.
fn payments_of_bill<'a>(books: &'a Books, purchase: &Voucher) -> Vec<&'a Voucher> {
    let Some(supplier) = purchase.party else {
        return Vec::new();
    };
    let Some(bill) = purchase
        .ledger_lines
        .iter()
        .filter(|l| l.ledger == supplier)
        .flat_map(|l| l.bills.iter())
        .find(|b| b.kind == BillRefKind::New)
        .map(|b| b.name.clone())
    else {
        return Vec::new();
    };
    let mut found: Vec<&Voucher> = books
        .vouchers
        .values()
        .filter(|v| {
            books
                .masters
                .voucher_types
                .get(&v.type_id)
                .is_some_and(|t| t.base == BaseVoucherKind::Payment)
                && v.ledger_lines
                    .iter()
                    .filter(|l| l.ledger == supplier)
                    .flat_map(|l| l.bills.iter())
                    .any(|b| b.kind == BillRefKind::Against && b.name == bill)
        })
        .collect();
    found.sort_by_key(|v| (v.date, v.id));
    found
}

impl Api {
    /// The number to offer for the next document of `kind` dated `on`: the one after the last
    /// issued for the company's GSTIN in the financial year of `on`. `None` when none was issued
    /// in that year, when the last has no trailing digits, or when the company has no single GSTIN.
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read; [`ApiError::BadSetting`] when the stored
    /// list cannot be read.
    pub fn rcm_next_serial(&self, kind: RcmDocKind, on: Date) -> Result<Option<String>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(_) => return Ok(None),
        };
        let (Ok(gstin), Some(year)) = (only_gstin(books), year_of(on)) else {
            return Ok(None);
        };
        let list: Option<Vec<SerialEntry>> = self.read_answer(&index_key(kind, &gstin, year))?;
        Ok(list
            .and_then(|l| l.last().map(|e| e.serial.clone()))
            .and_then(|last| next_after(&last)))
    }

    /// The stored record of `subject`, with its dates read.
    fn rcm_record(&self, subject: Subject) -> Result<Option<(IssuedStored, RcmIssued)>, ApiError> {
        let key = subject.record_key();
        let Some(stored) = self.read_answer::<IssuedStored>(&key)? else {
            return Ok(None);
        };
        let read = |text: &str| date_from_text(text).ok_or_else(|| bad(&key, text));
        let issued = RcmIssued {
            serial: stored.serial.clone(),
            issued_on: read(&stored.issued_on)?,
            receipt: stored.receipt.as_deref().map(read).transpose()?,
        };
        Ok(Some((stored, issued)))
    }

    /// The page of `subject` for `serial` and the dates.
    fn rcm_page_for(
        &self,
        subject: Subject,
        serial: &str,
        issued_on: Date,
        receipt: Option<Date>,
    ) -> Result<Outcome<ReportPage>, ApiError> {
        match (subject.kind, subject.payment) {
            (RcmDocKind::SelfInvoice, _) => match receipt {
                Some(receipt) => {
                    self.rcm_self_invoice_page(subject.purchase, serial, issued_on, receipt)
                }
                None => Ok(Outcome::unsupported(
                    "the recipient's invoice",
                    "the day the supply was received is needed",
                )),
            },
            (RcmDocKind::PaymentVoucher, Some(payment)) => {
                self.rcm_payment_voucher_page(subject.purchase, payment, serial)
            }
            (RcmDocKind::PaymentVoucher, None) => Ok(Outcome::unsupported(
                "the payment voucher",
                "the payment it is for is needed",
            )),
        }
    }

    /// The date of issue of `subject` as the books give it (the payment's date for a payment
    /// voucher), or `given` for the invoice.
    fn rcm_issue_date(
        &self,
        subject: Subject,
        given: Option<Date>,
    ) -> Result<Option<Date>, ApiError> {
        let Some(payment) = subject.payment else {
            return Ok(given);
        };
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(_) => return Ok(None),
        };
        Ok(books.vouchers.get(&payment).map(|v| v.date))
    }

    /// How one document stands: what was issued and whether the purchase still gives its figures,
    /// else whether the engine would make it now and what number follows.
    fn rcm_doc_status(&self, subject: Subject) -> Result<RcmDocStatus, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => {
                return Ok(RcmDocStatus {
                    refusal: Some(u.reason),
                    issued: None,
                    altered: None,
                    next_serial: None,
                });
            }
        };
        let purchase = books
            .vouchers
            .get(&subject.purchase)
            .ok_or(ApiError::UnknownVoucher {
                id: subject.purchase.0,
            })?;
        if let Some((stored, issued)) = self.rcm_record(subject)? {
            let altered = self.rcm_altered(subject, &stored, &issued)?;
            return Ok(RcmDocStatus {
                refusal: None,
                issued: Some(issued),
                altered,
                next_serial: None,
            });
        }
        let on = self
            .rcm_issue_date(subject, Some(purchase.date))?
            .unwrap_or(purchase.date);
        let probe = self.rcm_page_for(subject, "1", on, Some(purchase.date))?;
        let refusal = match probe {
            Outcome::Value(_) => None,
            Outcome::Unsupported(u) => Some(u.reason),
        };
        let next_serial = if refusal.is_none() {
            self.rcm_next_serial(subject.kind, on)?
        } else {
            None
        };
        Ok(RcmDocStatus {
            refusal,
            issued: None,
            altered: None,
            next_serial,
        })
    }

    /// Why `stored` no longer matches what the books give for `subject`, or `None` when it does.
    fn rcm_altered(
        &self,
        subject: Subject,
        stored: &IssuedStored,
        issued: &RcmIssued,
    ) -> Result<Option<String>, ApiError> {
        let now = self.rcm_page_for(subject, &issued.serial, issued.issued_on, issued.receipt)?;
        Ok(match now {
            Outcome::Value(page) if figures(&page) == stored.figures => None,
            Outcome::Value(_) => Some(format!(
                "the books were altered after {} {} was issued; they no longer give the figures it was issued with",
                subject.kind.what(),
                issued.serial
            )),
            Outcome::Unsupported(u) => Some(format!(
                "the books were altered after {} {} was issued, and the document can no longer be made: {}",
                subject.kind.what(),
                issued.serial,
                u.reason
            )),
        })
    }

    /// What a screen shows for reverse-charge purchase `purchase`: the recipient's invoice and the
    /// payment voucher of each payment of its bill. Nothing is written.
    ///
    /// # Errors
    /// [`ApiError::UnknownVoucher`], [`ApiError::Store`] and [`ApiError::BadSetting`].
    pub fn rcm_card_status(&self, purchase: VoucherId) -> Result<RcmCardStatus, ApiError> {
        let self_invoice = self.rcm_doc_status(Subject {
            kind: RcmDocKind::SelfInvoice,
            purchase,
            payment: None,
        })?;
        let books = match self.cached_books()? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => {
                return Ok(RcmCardStatus {
                    self_invoice,
                    payments: Vec::new(),
                    no_payment: Some(u.reason),
                });
            }
        };
        let v = books
            .vouchers
            .get(&purchase)
            .ok_or(ApiError::UnknownVoucher { id: purchase.0 })?;
        if let Outcome::Unsupported(u) = payable_for(books, v)? {
            return Ok(RcmCardStatus {
                self_invoice,
                payments: Vec::new(),
                no_payment: Some(u.reason),
            });
        }
        let mut payments = Vec::new();
        for pay in payments_of_bill(books, v) {
            let status = self.rcm_doc_status(Subject {
                kind: RcmDocKind::PaymentVoucher,
                purchase,
                payment: Some(pay.id),
            })?;
            payments.push(RcmPaymentStatus {
                payment: pay.id,
                number: pay.number.as_deref().map(str::to_owned),
                date: pay.date,
                status,
            });
        }
        let no_payment = payments.is_empty().then(|| {
            "no payment voucher settles the purchase's bill, so there is no payment to issue a voucher for"
                .to_owned()
        });
        Ok(RcmCardStatus {
            self_invoice,
            payments,
            no_payment,
        })
    }

    /// Issues the recipient's invoice of `purchase`: checks `serial` is not one already issued for
    /// the company's GSTIN in the financial year of `issued_on`, remembers the number and dates,
    /// and returns the document. The module docs give the rules and what is stored.
    ///
    /// `Unsupported` when it was issued already (the number and dates cannot be changed), when the
    /// number is held by another document of that year, and for every reason of
    /// [`Api::rcm_self_invoice`].
    ///
    /// # Errors
    /// As [`Api::rcm_self_invoice`], with [`ApiError::BadSetting`] for a stored value this build
    /// cannot read and [`ApiError::Store`] when the record cannot be committed.
    pub fn issue_rcm_self_invoice(
        &mut self,
        purchase: VoucherId,
        serial: &str,
        issued_on: Date,
        receipt: Date,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        let subject = Subject {
            kind: RcmDocKind::SelfInvoice,
            purchase,
            payment: None,
        };
        self.issue_rcm(subject, serial, issued_on, Some(receipt), setup)
    }

    /// Issues the payment voucher of `payment` for `purchase`, dated as the payment is; as
    /// [`Api::issue_rcm_self_invoice`].
    ///
    /// # Errors
    /// As [`Api::issue_rcm_self_invoice`].
    pub fn issue_rcm_payment_voucher(
        &mut self,
        purchase: VoucherId,
        payment: VoucherId,
        serial: &str,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        let subject = Subject {
            kind: RcmDocKind::PaymentVoucher,
            purchase,
            payment: Some(payment),
        };
        self.issue_rcm(subject, serial, Date::MIN, None, setup)
    }

    fn issue_rcm(
        &mut self,
        subject: Subject,
        serial: &str,
        given_date: Date,
        receipt: Option<Date>,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        let what = subject.kind.what();
        if let Some((_, done)) = self.rcm_record(subject)? {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "it was issued already as {} on {}; the number and dates of an issued document cannot be changed",
                    done.serial,
                    dmy(done.issued_on)
                ),
            ));
        }
        let Some(issued_on) = self.rcm_issue_date(subject, Some(given_date))? else {
            return Ok(Outcome::unsupported(
                what,
                "the payment is not in the books",
            ));
        };
        let page = match self.rcm_page_for(subject, serial, issued_on, receipt)? {
            Outcome::Value(p) => p,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let gstin = match self.cached_books()? {
            Outcome::Value(b) => match only_gstin(b) {
                Ok(g) => g,
                Err(reason) => return Ok(Outcome::unsupported(what, reason)),
            },
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(year) = year_of(issued_on) else {
            return Ok(Outcome::unsupported(
                what,
                "the date is outside the supported calendar",
            ));
        };
        let list_key = index_key(subject.kind, &gstin, year);
        let mut list: Vec<SerialEntry> = self.read_answer(&list_key)?.unwrap_or_default();
        if let Some(held) = list
            .iter()
            .find(|e| e.serial.eq_ignore_ascii_case(serial) && !subject.entry_is(e))
        {
            return Ok(Outcome::unsupported(
                what,
                format!(
                    "the number {} is already issued for another document of this kind in the financial year {year}-{:02} under {gstin} (Rule 46(b) and Rule 52(b) ask for a number unique for a financial year)",
                    held.serial,
                    year.saturating_add(1).rem_euclid(100)
                ),
            ));
        }
        let doc = match render(&page, setup, what)? {
            Outcome::Value(d) => d,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        list.retain(|e| !subject.entry_is(e));
        list.push(SerialEntry {
            serial: serial.to_owned(),
            purchase: subject.purchase.0,
            payment: subject.payment.map(|p| p.0),
        });
        let stored = IssuedStored {
            serial: serial.to_owned(),
            issued_on: date_text(issued_on),
            receipt: receipt.map(date_text),
            gstin,
            year,
            figures: figures(&page),
        };
        self.write_answer(&list_key, Some(&list))?;
        self.write_answer(&subject.record_key(), Some(&stored))?;
        Ok(Outcome::Value(doc))
    }

    /// The recipient's invoice of `purchase` as issued: the stored number and dates, the figures
    /// of the purchase. `Unsupported` when it was not issued, or when the purchase was altered
    /// after it was (the reason says so; the document is not shown under the issued number).
    /// Nothing is written.
    ///
    /// # Errors
    /// As [`Api::rcm_self_invoice`], with [`ApiError::BadSetting`].
    pub fn rcm_self_invoice_issued(
        &self,
        purchase: VoucherId,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.rcm_issued_document(
            Subject {
                kind: RcmDocKind::SelfInvoice,
                purchase,
                payment: None,
            },
            setup,
        )
    }

    /// The payment voucher of `payment` as issued; as [`Api::rcm_self_invoice_issued`].
    ///
    /// # Errors
    /// As [`Api::rcm_self_invoice_issued`].
    pub fn rcm_payment_voucher_issued(
        &self,
        purchase: VoucherId,
        payment: VoucherId,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        self.rcm_issued_document(
            Subject {
                kind: RcmDocKind::PaymentVoucher,
                purchase,
                payment: Some(payment),
            },
            setup,
        )
    }

    fn rcm_issued_document(
        &self,
        subject: Subject,
        setup: &PrintSetup,
    ) -> Result<Outcome<PrintedDocument>, ApiError> {
        let what = subject.kind.what();
        let Some((stored, issued)) = self.rcm_record(subject)? else {
            return Ok(Outcome::unsupported(what, "it has not been issued"));
        };
        if let Some(reason) = self.rcm_altered(subject, &stored, &issued)? {
            return Ok(Outcome::unsupported(what, reason));
        }
        match self.rcm_page_for(subject, &issued.serial, issued.issued_on, issued.receipt)? {
            Outcome::Value(page) => render(&page, setup, what),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The next number is the trailing digits plus one in the same width (the brief of round s71;
    // Rule 46(b) asks only for a consecutive number): "RC/26-27/0009" -> "RC/26-27/0010", and
    // 99 grows to 100 because nothing is left to keep the width.
    #[test]
    fn the_next_number_keeps_the_width() {
        assert_eq!(
            next_after("RC/26-27/0009").as_deref(),
            Some("RC/26-27/0010")
        );
        assert_eq!(next_after("7").as_deref(), Some("8"));
        assert_eq!(next_after("A-99").as_deref(), Some("A-100"));
        assert_eq!(next_after("RC/ABC"), None);
        // 16 characters plus a carry is 17: not a number the rule allows.
        assert_eq!(next_after("9999999999999999"), None);
    }

    #[test]
    fn dates_round_trip_through_their_stored_text() {
        let d = Date::from_calendar_date(2026, Month::October, 5).ok();
        assert_eq!(d.map(date_text).as_deref(), Some("2026-10-05"));
        assert_eq!(date_from_text("2026-10-05"), d);
        assert_eq!(date_from_text("2026-13-05"), None);
        assert_eq!(date_from_text("05-10-2026"), None);
    }
}
