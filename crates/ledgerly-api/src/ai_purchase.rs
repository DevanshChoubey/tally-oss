//! A supplier's bill the assistant read, checked and posted as a typed purchase is (round s112;
//! spec 6.8).
//!
//! The draft becomes the entry the purchase form would send
//! ([`ledgerly_assist::validate::purchase::purchase_entry`]), the engine gives it its lines and tax
//! through the call the form makes ([`Api::invoice_gst_picked`], or
//! [`Api::plain_invoice_with_bills`] in a company without GST), TDS and TCS go through the call
//! every save makes ([`Api::apply_tax_at_source`]), and only then are the figures printed on the
//! bill set beside the engine's. One that differs blocks the draft with both shown.
//!
//! What the bill cannot say is asked, never guessed: the place of supply, which of the company's
//! GSTINs it is made out to, reverse charge with its date of supply, and a tax ledger where several
//! fit.
//!
//! # The bill reference
//!
//! A supplier kept bill by bill gets one New Ref for the bill's value, named by the supplier's
//! invoice number (the purchase form's Bill-wise Details,
//! <https://help.tallysolutions.com/advances-received/>, read 2026-11-25), with the credit period
//! of its master. The supplier's invoice number and date go to the voucher's `reference` and
//! `reference_date`, where the GSTR-2B match reads them.
//!
//! # The same bill twice
//!
//! A purchase from the same supplier (its ledger, or another with its GSTIN) with the same invoice
//! number in the same financial year blocks the draft until the person says it is another bill. The
//! invoice number is compared as the GSTR-2B match compares it: letters and digits only, in one
//! case. "A consecutive serial number ... unique for a financial year" is CGST Rules r.46(b).

use ledgerly_assist::VoucherDraft;
use ledgerly_assist::review::DraftField;
use ledgerly_assist::validate::DraftCheck;
use ledgerly_assist::validate::purchase::{
    EngineFigures, PrintedFigure, PurchaseChoices, by_items, charges_no_tax, compare_printed,
    first_difference, item_notes, printed_head, printed_place, purchase_entry, rate_difference,
};
use ledgerly_core::{
    Date, Decimal, EventSeq, FinancialYear, Gstin, LedgerId, Outcome, Paise, StockItemId, VoucherId,
};
use ledgerly_gst::rcm::{RcmLiability, reverse_charge_for_company};
use ledgerly_model::validate::validate_voucher;
use ledgerly_model::{
    AiActivityKind, AiFeature, BaseVoucherKind, BillRefKind, Books, LineForex, StoredGst,
    TaxLedgerKind, Voucher, VoucherStatus,
};

use crate::ai_drafts::{AI_CONFIDENCE_THRESHOLD_PERMILLE, DraftEdits, still_to_confirm};
use crate::command::CommandResult;
use crate::error::ApiError;
use crate::facade::Api;
use crate::tax_pick::{MissingTaxLedger, TaxLedgerPicks, TaxLedgerQuestion, missing_reason};
use crate::tds::voucher::shown_name;
use crate::voucher_gst::PartyBill;

/// What [`Api::post_from_draft`] calls a bill that is in the books already.
pub const SAME_BILL: &str = "the same bill twice";

/// What a supplier's bill needs from the person beside its ledgers and confirmations. Every value
/// is logged with the accept as the person's edit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BillEdits {
    /// The supplier's ledger, when the reader matched none or the person chose another.
    pub party: Option<LedgerId>,
    /// Which of the company's GSTINs the bill is made out to, in a company with several.
    pub registration: Option<Gstin>,
    /// Whether the purchase is under reverse charge; `None` follows the ledgers of its lines.
    pub reverse_charge: Option<bool>,
    /// The date of supply of a purchase under reverse charge.
    pub supply_date: Option<Date>,
    /// The tax ledgers chosen where several fit a head.
    pub tax_ledgers: TaxLedgerPicks,
    /// The vouchers with the same supplier and invoice number that the person says are other bills.
    pub other_bills: Vec<VoucherId>,
    /// The name of the bill reference, when it is not the supplier's invoice number.
    pub bill_name: Option<String>,
    /// The purchase ledger the bill's item rows post to.
    pub account: Option<LedgerId>,
    /// The stock item of a row, by the row's index in the draft.
    pub items: Vec<(usize, StockItemId)>,
    /// The rows that print no unit and whose quantity the person says is in the item's.
    pub units_checked: Vec<usize>,
    /// Enter the bill's value on ledgers and keep its item rows out of stock.
    pub by_ledger: bool,
}

impl BillEdits {
    /// Adds the values given to the JSON the accept is logged with.
    pub(crate) fn log(&self, map: &mut serde_json::Map<String, serde_json::Value>) {
        use serde_json::Value;
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(value) = value {
                map.insert(key.to_owned(), value);
            }
        };
        put("party", self.party.map(|p| Value::from(p.0)));
        put(
            "registration",
            self.registration
                .as_ref()
                .map(|g| Value::from(g.to_string())),
        );
        put("reverse_charge", self.reverse_charge.map(Value::from));
        put(
            "supply_date",
            self.supply_date.map(|d| Value::from(d.to_string())),
        );
        let picks: Vec<Value> = self
            .tax_ledgers
            .picks()
            .iter()
            .map(|p| {
                serde_json::json!({
                    "head": format!("{:?}", p.kind),
                    "rate": p.rate_percent.map(|r| r.to_string()),
                    "ledger": p.ledger.0,
                })
            })
            .collect();
        put(
            "tax_ledgers",
            (!picks.is_empty()).then_some(Value::Array(picks)),
        );
        let others: Vec<Value> = self.other_bills.iter().map(|v| Value::from(v.0)).collect();
        put(
            "other_bills",
            (!others.is_empty()).then_some(Value::Array(others)),
        );
        put("bill_name", self.bill_name.clone().map(Value::from));
        put("account", self.account.map(|a| Value::from(a.0)));
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|&(row, item)| serde_json::json!({ "row": row, "item": item.0 }))
            .collect();
        put("items", (!items.is_empty()).then_some(Value::Array(items)));
        let units: Vec<Value> = self.units_checked.iter().map(|&n| Value::from(n)).collect();
        put(
            "units_checked",
            (!units.is_empty()).then_some(Value::Array(units)),
        );
        put("by_ledger", self.by_ledger.then_some(Value::from(true)));
    }
}

/// The bill reference the purchase opens on the supplier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedBill {
    /// Its name; empty takes the voucher number when it is saved, as in the purchase form.
    pub name: String,
    /// Its amount: what the supplier is owed, after any TDS.
    pub amount: Paise,
    /// The day it falls due, from the credit period of the supplier's master.
    pub due: Option<Date>,
}

/// A voucher already in the books with the bill's supplier and invoice number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SameBill {
    /// The voucher.
    pub voucher: VoucherId,
    /// Its type and number, as the screens name it.
    pub name: String,
    /// Its date.
    pub date: Date,
}

/// An earlier read of the very same file (its SHA-256).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierRead {
    /// The draft that read stored.
    pub draft: EventSeq,
    /// The file's name then.
    pub label: String,
    /// When it was read.
    pub at: time::OffsetDateTime,
    /// The voucher the draft became; `None` while it waits in the review queue.
    pub voucher: Option<SameBill>,
}

/// Everything the engine says of a bill's draft: the verdict, and what a screen shows beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillCheck {
    /// The voucher the draft becomes, why it is blocked, or what is not supported.
    pub outcome: Outcome<DraftCheck>,
    /// Each printed figure beside the engine's; empty until the engine has worked the bill out.
    pub figures: Vec<PrintedFigure>,
    /// The engine's own figures; `None` until it has worked the bill out.
    pub engine: Option<EngineFigures>,
    /// The bill reference it would open; `None` for a supplier not kept bill by bill.
    pub bill: Option<ProposedBill>,
    /// The TDS and TCS lines it would post, by ledger name.
    pub tax_at_source: Vec<(String, Paise)>,
    /// The heads several tax ledgers fit, with the ledger chosen so far.
    pub tax_questions: Vec<TaxLedgerQuestion>,
    /// The heads no ledger can take.
    pub missing_tax: Vec<MissingTaxLedger>,
    /// What the person should know though it stops nothing, such as a printed HSN that is not the
    /// item's.
    pub notes: Vec<String>,
    /// The vouchers that may be the same bill, those the person said are others included.
    pub same_bill: Vec<SameBill>,
}

impl BillCheck {
    fn new(outcome: Outcome<DraftCheck>) -> Self {
        Self {
            outcome,
            figures: Vec::new(),
            engine: None,
            bill: None,
            tax_at_source: Vec::new(),
            tax_questions: Vec::new(),
            missing_tax: Vec::new(),
            notes: Vec::new(),
            same_bill: Vec::new(),
        }
    }

    fn blocked(field: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::new(block(field, reason))
    }
}

fn block(field: impl Into<String>, reason: impl Into<String>) -> Outcome<DraftCheck> {
    Outcome::Value(DraftCheck::Blocked {
        field: field.into(),
        reason: reason.into(),
    })
}

/// The engine's lines for an entry, from either kind of company.
struct Lines {
    ledger_lines: Vec<ledgerly_model::LedgerLine>,
    stored: Option<StoredGst>,
    forex: Vec<LineForex>,
    figures: EngineFigures,
    /// The GST rate of each line; empty in a company without GST.
    rates: Vec<Decimal>,
}

impl Api {
    /// The latest read of the file with this SHA-256 whose draft still waits or became a voucher
    /// that is in the books. A draft that was rejected, or whose voucher was deleted or cancelled,
    /// is no reason to stop.
    pub(crate) fn earlier_read(&self, input_hash: &str) -> Result<Option<EarlierRead>, ApiError> {
        let entries = self.ai_activity()?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(_) => return Ok(None),
        };
        for entry in entries.iter().rev() {
            let stored = matches!(entry.activity.kind, AiActivityKind::DraftStored { .. })
                && entry.activity.feature == AiFeature::BillReading
                && entry.activity.input_hash == input_hash;
            if !stored {
                continue;
            }
            let decided = entries.iter().find_map(|e| match &e.activity.kind {
                AiActivityKind::DraftAccepted { draft, voucher, .. } if *draft == entry.seq => {
                    Some(*voucher)
                }
                AiActivityKind::DraftRejected { draft, .. } if *draft == entry.seq => Some(None),
                AiActivityKind::DraftAccepted { .. }
                | AiActivityKind::DraftRejected { .. }
                | AiActivityKind::DraftStored { .. }
                | AiActivityKind::Answered { .. }
                | AiActivityKind::ReadFailed { .. }
                | AiActivityKind::CloudConsent { .. }
                | AiActivityKind::NotRun { .. } => None,
            });
            let voucher = match decided {
                None => None,
                Some(became) => {
                    let kept = became
                        .and_then(|id| books.vouchers.get(&id))
                        .filter(|v| v.status != VoucherStatus::Cancelled);
                    let Some(v) = kept else { continue };
                    Some(same_bill(books, v))
                }
            };
            return Ok(Some(EarlierRead {
                draft: entry.seq,
                label: entry.activity.input_label.clone(),
                at: entry.at,
                voucher,
            }));
        }
        Ok(None)
    }

    /// Whether `draft` is a supplier's bill that goes through the purchase form's path: a purchase
    /// in a company with GST, or one with item rows. (A purchase by ledgers in a company without
    /// GST posts its lines as they were read, with the bill reference.)
    pub(crate) fn is_bill_entry(&self, draft: &VoucherDraft) -> Result<bool, ApiError> {
        Ok(match self.cached_books()? {
            Outcome::Value(books) => {
                let rows = !draft.items.is_empty() || draft.item_rows_seen.is_some_and(|n| n > 0);
                draft.kind == BaseVoucherKind::Purchase && (books.company.features.gst || rows)
            }
            Outcome::Unsupported(_) => false,
        })
    }

    /// The engine's check of a bill's draft with the person's `edits`, and what a screen shows
    /// beside it. Nothing is written.
    ///
    /// # Errors
    /// [`ApiError::Gst`] when a master the entry names is missing or the rate pack cannot be read;
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn check_bill(
        &self,
        draft: &VoucherDraft,
        edits: &DraftEdits,
    ) -> Result<BillCheck, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(BillCheck::new(Outcome::Unsupported(u))),
        };
        let edited = match self.with_edits(draft, edits, books) {
            Outcome::Value(draft) => draft,
            Outcome::Unsupported(u) => return Ok(BillCheck::new(Outcome::Unsupported(u))),
        };
        let same_bill = same_bills(books, &edited);
        let check = if self.is_bill_entry(draft)? {
            self.work_out_bill(&edited, edits, books, &same_bill)?
        } else {
            let mut check = BillCheck::new(self.check_as_read(draft, edits)?);
            if let Outcome::Value(DraftCheck::Ok(voucher)) = &check.outcome {
                check.bill = bill_of(voucher);
            }
            check
        };
        Ok(BillCheck { same_bill, ..check })
    }

    /// The rest of the check of a purchase whose lines post as they were read: the bill's own date,
    /// the period lock, the name of its bill reference, and whether it is in the books already.
    pub(crate) fn bill_as_read(
        &self,
        mut voucher: Voucher,
        bill_date: Option<Date>,
        draft: &VoucherDraft,
        edits: &DraftEdits,
        books: &Books,
    ) -> Outcome<DraftCheck> {
        if let Some(reason) = self.locked(voucher.date) {
            return block("date", reason);
        }
        voucher.reference_date = bill_date;
        if let Some(name) = &edits.bill.bill_name {
            for bill in voucher.ledger_lines.iter_mut().flat_map(|l| &mut l.bills) {
                bill.name.clone_from(name);
            }
        }
        let read = VoucherDraft {
            date: bill_date.map(crate::ai_drafts::edited),
            ..draft.clone()
        };
        verdict(voucher, &[], &same_bills(books, &read), edits, books)
    }

    /// Posts `voucher`, which the person finished in the purchase form from draft `id`, and records
    /// in the same commit that the draft became it. The form worked the voucher out as it does any
    /// other; `shown` is the number it shows ([`Api::execute_shown`]).
    ///
    /// A purchase in the books with the same supplier and invoice number is `Unsupported` as
    /// [`SAME_BILL`] and nothing is saved, unless the person said this is `another_bill`.
    ///
    /// # Errors
    /// [`ApiError::UnknownAiDraft`] when the draft was decided elsewhere meanwhile (nothing is
    /// saved, or one bill would post twice); as [`Api::execute_shown`].
    pub fn post_from_draft(
        &mut self,
        id: EventSeq,
        voucher: Voucher,
        shown: Option<&str>,
        another_bill: bool,
    ) -> Result<Outcome<CommandResult>, ApiError> {
        self.catch_up()?;
        let draft = self.ai_draft(id)?;
        if !another_bill && let Outcome::Value(books) = self.cached_books()? {
            let same = Sought {
                number: voucher.reference.as_deref(),
                date: Some(voucher.reference_date.unwrap_or(voucher.date)),
                party: voucher.party,
                gstins: gstins_of(books, voucher.party),
            }
            .among(books);
            if let Some(same) = same.first() {
                return Ok(Outcome::unsupported(
                    SAME_BILL,
                    format!(
                        "{} of {} has the same supplier and invoice number",
                        same.name, same.date
                    ),
                ));
            }
        }
        let edits = serde_json::json!({
            "finished_in": "purchase form",
            "another_bill": another_bill,
        });
        self.post_for_draft(&draft, voucher, shown, Some(edits.to_string()))
    }

    fn work_out_bill(
        &self,
        draft: &VoucherDraft,
        edits: &DraftEdits,
        books: &Books,
        same_bill: &[SameBill],
    ) -> Result<BillCheck, ApiError> {
        if let Some(blocked) = still_to_confirm(draft) {
            return Ok(BillCheck::new(Outcome::Value(blocked)));
        }
        let choices = PurchaseChoices {
            voucher_date: edits.date,
            place_of_supply: edits.place_of_supply.or_else(|| {
                // Printed on the bill counts only once the person confirmed it.
                let confirmed = edits.confirmed.contains(&DraftField::PlaceOfSupply);
                let printed = draft.place_of_supply.as_ref().filter(|_| confirmed)?;
                printed_place(&printed.value)
            }),
            registration: edits.bill.registration.clone(),
            reverse_charge: edits.bill.reverse_charge,
            supply_date: edits.bill.supply_date,
            account: edits.bill.account,
            items: edits.bill.items.clone(),
            units_checked: edits.bill.units_checked.clone(),
            by_ledger: edits.bill.by_ledger,
        };
        let entry = match purchase_entry(draft, books, AI_CONFIDENCE_THRESHOLD_PERMILLE, &choices) {
            Ok(DraftCheck::Ok(entry)) => entry,
            Ok(blocked @ DraftCheck::Blocked { .. }) => {
                return Ok(BillCheck::new(Outcome::Value(blocked)));
            }
            Err(e) => return Ok(BillCheck::new(not_checked(e))),
        };
        if let Some(reason) = self.locked(entry.date) {
            return Ok(BillCheck::blocked("date", reason));
        }
        if let Some(reason) = self.untaxed_notified_supply(draft, &entry, edits, books)? {
            return Ok(BillCheck::blocked("reverse_charge", reason));
        }
        let mut out = BillCheck::new(block("lines", "the engine gave this bill no lines"));
        out.notes = item_notes(
            draft,
            &books.masters,
            AI_CONFIDENCE_THRESHOLD_PERMILLE,
            &choices,
        );
        let picks = match self.tax_ledgers_for(draft, &entry, edits, books, &mut out)? {
            Ok(picks) => picks,
            Err(outcome) => {
                out.outcome = outcome;
                return Ok(out);
            }
        };
        let bills = proposed_reference(&entry, edits, books);
        let lines = match self.lines_of(&entry, &bills, &picks, books)? {
            Outcome::Value(lines) => lines,
            Outcome::Unsupported(u) => {
                out.outcome = Outcome::Unsupported(u);
                return Ok(out);
            }
        };
        out.engine = Some(lines.figures);
        out.figures = match compare_printed(
            draft,
            books,
            AI_CONFIDENCE_THRESHOLD_PERMILLE,
            &lines.figures,
        ) {
            Ok(figures) => figures,
            Err(e) => {
                out.outcome = not_checked(e);
                return Ok(out);
            }
        };
        // A supply under reverse charge prints no rate it charges.
        let rates =
            (by_items(draft, &choices) && !entry.reverse_charge).then(|| lines.rates.clone());
        let voucher = with_lines(entry, lines);
        let voucher = match self.apply_tax_at_source(voucher)? {
            Outcome::Value(voucher) => voucher,
            Outcome::Unsupported(u) => {
                out.outcome = Outcome::Unsupported(u);
                return Ok(out);
            }
        };
        out.bill = bill_of(&voucher);
        out.tax_at_source = tax_at_source_lines(&voucher, books);
        let rates = rates
            .and_then(|rates| rate_difference(draft, AI_CONFIDENCE_THRESHOLD_PERMILLE, &rates));
        out.outcome = match rates {
            Some((field, reason)) => block(field, reason),
            None => verdict(voucher, &out.figures, same_bill, edits, books),
        };
        Ok(out)
    }

    /// Why a voucher dated `date` cannot be saved: the period is locked.
    pub(crate) fn locked(&self, date: Date) -> Option<String> {
        let lock = self.lock_date().filter(|lock| date <= *lock)?;
        Some(format!(
            "the period is locked: {date} is on or before the lock date {lock}; give a later day to enter the purchase on (the bill keeps its own date), or unlock the period"
        ))
    }

    /// Why a bill that charges no tax cannot be posted as it is: its supply is notified for
    /// reverse charge, so the company owes the tax and the bill is right not to charge it. Asked
    /// once: an answer from the person, or a ledger marked for reverse charge, settles it.
    fn untaxed_notified_supply(
        &self,
        draft: &VoucherDraft,
        entry: &Voucher,
        edits: &DraftEdits,
        books: &Books,
    ) -> Result<Option<String>, ApiError> {
        let asked = entry.reverse_charge || edits.bill.reverse_charge.is_some();
        let untaxed = charges_no_tax(draft, books, AI_CONFIDENCE_THRESHOLD_PERMILLE);
        if asked || !books.company.features.gst || !matches!(untaxed, Ok(true)) {
            return Ok(None);
        }
        let day = books.masters.rate_day(entry);
        let rules = match crate::gst::bundled_pack()?.for_time_of_supply(day) {
            Outcome::Value(rules) => rules,
            Outcome::Unsupported(_) => return Ok(None),
        };
        let mut tried = entry.clone();
        tried.rare.supply_date = Some(day);
        // What cannot be told here is not lost: a registered supplier's bill without tax then
        // differs from the engine's figure, and the engine refuses an unregistered one's itself.
        Ok(
            match reverse_charge_for_company(&tried, &books.masters, &rules, &books.company)? {
                Outcome::Value(RcmLiability::Payable(payable)) => Some(format!(
                    "the bill charges no tax, and what it is for is notified for reverse charge ({}): the company owes the tax on it. Mark it reverse charge and give the date of supply, or say that reverse charge does not apply",
                    payable.legal_ref
                )),
                Outcome::Value(RcmLiability::NotApplicable(_)) | Outcome::Unsupported(_) => None,
            },
        )
    }

    /// The tax ledger of each head: the only one that fits, the person's choice, or the one the
    /// reader matched to the bill's tax line. `Err` holds the block when a head has none.
    fn tax_ledgers_for(
        &self,
        draft: &VoucherDraft,
        entry: &Voucher,
        edits: &DraftEdits,
        books: &Books,
        out: &mut BillCheck,
    ) -> Result<Result<TaxLedgerPicks, Outcome<DraftCheck>>, ApiError> {
        if !books.company.features.gst {
            return Ok(Ok(TaxLedgerPicks::default()));
        }
        out.missing_tax = match self.missing_tax_ledgers(entry)? {
            Outcome::Value(missing) => missing,
            Outcome::Unsupported(u) => return Ok(Err(Outcome::Unsupported(u))),
        };
        if !out.missing_tax.is_empty() {
            return Ok(Err(block("tax_ledgers", missing_reason(&out.missing_tax))));
        }
        let mut questions = match self.tax_ledger_questions(entry, &edits.bill.tax_ledgers)? {
            Outcome::Value(questions) => questions,
            Outcome::Unsupported(u) => return Ok(Err(Outcome::Unsupported(u))),
        };
        for question in questions.iter_mut().filter(|q| q.chosen.is_none()) {
            question.chosen = matched_ledger(draft, books, question);
        }
        let open = questions
            .iter()
            .find(|q| q.chosen.is_none())
            .map(|q| q.head.clone());
        let picks = TaxLedgerPicks::from_questions(&questions);
        out.tax_questions = questions;
        Ok(match open {
            Some(head) => Err(block(
                "tax_ledgers",
                format!("{head} has several ledgers: choose the one this purchase posts to"),
            )),
            None => Ok(picks),
        })
    }

    /// The accounting lines the purchase form would get for `entry`.
    fn lines_of(
        &self,
        entry: &Voucher,
        bills: &[PartyBill],
        picks: &TaxLedgerPicks,
        books: &Books,
    ) -> Result<Outcome<Lines>, ApiError> {
        if !books.company.features.gst {
            return Ok(self
                .plain_invoice_with_bills(entry, bills)?
                .map(|plain| Lines {
                    figures: EngineFigures {
                        taxable: plain.invoice_total,
                        cgst: Paise::ZERO,
                        sgst: Paise::ZERO,
                        utgst: Paise::ZERO,
                        igst: Paise::ZERO,
                        cess: Paise::ZERO,
                        round_off: Paise::ZERO,
                        total: plain.invoice_total,
                    },
                    ledger_lines: plain.ledger_lines,
                    stored: None,
                    forex: plain.forex,
                    rates: Vec::new(),
                }));
        }
        Ok(self.invoice_gst_picked(entry, bills, picks)?.map(|gst| {
            let totals = &gst.breakup.totals;
            Lines {
                figures: EngineFigures {
                    taxable: gst.breakup.taxable_total,
                    cgst: totals.cgst,
                    sgst: totals.sgst,
                    utgst: totals.utgst,
                    igst: totals.igst,
                    cess: totals.cess,
                    round_off: gst.breakup.round_off,
                    total: gst.invoice_total,
                },
                ledger_lines: gst.ledger_lines,
                stored: Some(gst.stored),
                forex: gst.forex,
                rates: gst.breakup.lines.iter().map(|l| l.rate_percent).collect(),
            }
        }))
    }
}

/// An error of the check that is not the person's to answer.
fn not_checked(e: ledgerly_assist::AssistError) -> Outcome<DraftCheck> {
    match e {
        ledgerly_assist::AssistError::Unsupported(u) => Outcome::Unsupported(u),
        other => Outcome::unsupported("an engine check of this draft", other.to_string()),
    }
}

/// The last word on the voucher: a printed figure that differs, then a bill that is in the books
/// already, then the store-free checks every saved voucher passes.
fn verdict(
    voucher: Voucher,
    figures: &[PrintedFigure],
    same_bill: &[SameBill],
    edits: &DraftEdits,
    books: &Books,
) -> Outcome<DraftCheck> {
    if let Some((field, reason)) = first_difference(figures) {
        return block(field, reason);
    }
    let unanswered = same_bill
        .iter()
        .find(|s| !edits.bill.other_bills.contains(&s.voucher));
    if let Some(same) = unanswered {
        return block(
            "duplicate",
            format!(
                "{} of {} has the same supplier and invoice number; accept this bill only when it is another one",
                same.name, same.date
            ),
        );
    }
    if let Err(e) = validate_voucher(&voucher, &books.masters, &books.company) {
        return block("lines", e.to_string());
    }
    // A bill with no name takes the voucher's number when it is saved, as on the purchase form.
    let named = bill_of(&voucher).is_none_or(|b| !b.name.trim().is_empty());
    if named && let Err(e) = ledgerly_engine::bills::validate_bill_refs(&voucher, books) {
        return block("bill", e.to_string());
    }
    Outcome::Value(DraftCheck::Ok(voucher))
}

/// The ledger the reader matched to the bill's tax line of this head, when it is one of those that
/// fit.
fn matched_ledger(
    draft: &VoucherDraft,
    books: &Books,
    question: &TaxLedgerQuestion,
) -> Option<LedgerId> {
    draft
        .lines
        .iter()
        .filter(|l| printed_head(l, &books.masters) == Some(question.kind))
        .filter_map(|l| l.ledger)
        .find(|id| question.candidates.iter().any(|c| c.id == *id))
}

/// The New Ref of a supplier kept bill by bill; none for another.
fn proposed_reference(entry: &Voucher, edits: &DraftEdits, books: &Books) -> Vec<PartyBill> {
    let bill_wise = entry
        .party
        .and_then(|id| books.masters.ledgers.get(&id))
        .is_some_and(|l| l.bill_wise.is_some());
    if !bill_wise {
        return Vec::new();
    }
    vec![PartyBill {
        kind: BillRefKind::New,
        name: edits
            .bill
            .bill_name
            .clone()
            .or_else(|| entry.reference.as_deref().map(str::to_owned))
            .unwrap_or_default(),
        amount: None,
        credit_days: None,
        due_date: None,
        forex: None,
    }]
}

/// The entry with the engine's lines on it, as the purchase form puts them.
fn with_lines(mut voucher: Voucher, lines: Lines) -> Voucher {
    voucher.ledger_lines = lines.ledger_lines.into();
    voucher.rare.forex.extend(lines.forex);
    voucher.gst = lines.stored.map(Box::new);
    voucher
}

/// The New Ref on the supplier's line, with the day it falls due.
pub(crate) fn bill_of(voucher: &Voucher) -> Option<ProposedBill> {
    let party = voucher.party?;
    let line = voucher.ledger_lines.iter().find(|l| l.ledger == party)?;
    let bill = line.bills.iter().find(|b| b.kind == BillRefKind::New)?;
    let days = bill.credit_days.map(|d| time::Duration::days(i64::from(d)));
    Some(ProposedBill {
        name: bill.name.clone(),
        amount: bill.amount.amount,
        due: bill
            .due_date
            .or_else(|| days.and_then(|d| voucher.date.checked_add(d))),
    })
}

fn tax_at_source_lines(voucher: &Voucher, books: &Books) -> Vec<(String, Paise)> {
    voucher
        .ledger_lines
        .iter()
        .filter_map(|l| {
            let ledger = books.masters.ledgers.get(&l.ledger)?;
            match ledger.tax.as_ref()?.kind {
                TaxLedgerKind::Tds | TaxLedgerKind::Tcs => {
                    Some((ledger.name.clone(), l.amount.amount))
                }
                TaxLedgerKind::Cgst
                | TaxLedgerKind::Sgst
                | TaxLedgerKind::Utgst
                | TaxLedgerKind::Igst
                | TaxLedgerKind::Cess
                | TaxLedgerKind::Other => None,
            }
        })
        .collect()
}

/// An invoice number as two documents are compared: letters and digits, in one case.
fn number_key(number: &str) -> String {
    number
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// The purchases in the books with the draft's supplier and invoice number, in the financial year
/// of its date.
fn same_bills(books: &Books, draft: &VoucherDraft) -> Vec<SameBill> {
    let mut gstins: Vec<String> = draft
        .supplier_gstin
        .iter()
        .filter(|g| g.is_confident(AI_CONFIDENCE_THRESHOLD_PERMILLE))
        .map(|g| g.value.trim().to_ascii_uppercase())
        .collect();
    gstins.extend(gstins_of(books, draft.party));
    Sought {
        number: draft.invoice_number.as_ref().map(|n| n.value.as_str()),
        date: draft.date.as_ref().map(|d| d.value),
        party: draft.party,
        gstins,
    }
    .among(books)
}

/// The bill looked for among the purchases in the books.
struct Sought<'a> {
    number: Option<&'a str>,
    /// The bill's date; without one it is compared with every year and the person decides.
    date: Option<Date>,
    party: Option<LedgerId>,
    gstins: Vec<String>,
}

impl Sought<'_> {
    fn among(&self, books: &Books) -> Vec<SameBill> {
        let Some(number) = self.number.map(number_key).filter(|n| !n.is_empty()) else {
            return Vec::new();
        };
        let year = |date: Date| FinancialYear::containing(date).ok();
        let sought = self.date.and_then(year);
        books
            .vouchers
            .values()
            .filter(|v| match v.status {
                VoucherStatus::Cancelled => false,
                VoucherStatus::Regular | VoucherStatus::Optional | VoucherStatus::PostDated => true,
            })
            .filter(|v| {
                books
                    .masters
                    .voucher_types
                    .get(&v.type_id)
                    .is_some_and(|t| t.base == BaseVoucherKind::Purchase)
            })
            .filter(|v| {
                v.reference
                    .as_deref()
                    .is_some_and(|r| number_key(r) == number)
            })
            .filter(|v| sought.is_none() || year(v.reference_date.unwrap_or(v.date)) == sought)
            .filter(|v| {
                (v.party.is_some() && v.party == self.party)
                    || gstins_of(books, v.party)
                        .iter()
                        .any(|g| self.gstins.contains(g))
            })
            .map(|v| same_bill(books, v))
            .collect()
    }
}

fn same_bill(books: &Books, v: &Voucher) -> SameBill {
    SameBill {
        voucher: v.id,
        name: shown_name(books, v.id),
        date: v.date,
    }
}

fn gstins_of(books: &Books, party: Option<LedgerId>) -> Vec<String> {
    party
        .and_then(|id| books.masters.ledgers.get(&id))
        .and_then(|l| l.party.as_ref())
        .map_or_else(Vec::new, |p| p.gstins().map(ToString::to_string).collect())
}
